//! In-memory validity caches in front of a debrid client. The policy (keys,
//! deadlines, bounds, eviction, scopes) lives in `kinema_core::debrid_cache`;
//! this module only applies it around [`DebridApi`]. Nothing is written to disk,
//! and keys and URLs are never logged.
use super::{DebridApi, DebridError, PreparedTorrent, ResolvedMedia, http};
use kinema_core::{
    debrid_cache::{
        AccountScope, DebridValidity, FileKey, TorrentEntry, TorrentKey, job_serves_file,
        served_expiry,
    },
    sources::{DebridKind, InfoHash, MediaIdentity, RemoteFile, TorrentSource},
};
use std::{
    sync::{Arc, Mutex, MutexGuard, atomic::AtomicBool},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Monotonic time plus Unix seconds (`None` if the wall clock is before 1970).
type Clock = Arc<dyn Fn() -> (Instant, Option<u64>) + Send + Sync>;

/// The process's debrid caches. The application owns one and calls
/// [`DebridCaches::reset`] on every credential change and account rotation.
pub(crate) struct DebridCaches {
    state: Mutex<DebridValidity<PreparedTorrent, ResolvedMedia>>,
    clock: Clock,
}
impl Default for DebridCaches {
    fn default() -> Self {
        Self::with_clock(Arc::new(|| {
            let unix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|now| now.as_secs());
            (Instant::now(), unix)
        }))
    }
}
impl DebridCaches {
    pub(crate) fn with_clock(clock: Clock) -> Self {
        Self {
            state: Mutex::new(DebridValidity::default()),
            clock,
        }
    }
    fn lock(&self) -> MutexGuard<'_, DebridValidity<PreparedTorrent, ResolvedMedia>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Drops every entry and starts a new account scope.
    pub(crate) fn reset(&self) {
        self.lock().reset();
        tracing::debug!(category = "debrid_cache_reset", "Debrid caches cleared");
    }
    /// The current account scope. Read it **before** the credential a client
    /// will use: see [`CachedDebrid::new`].
    pub(crate) fn scope(&self) -> AccountScope {
        self.lock().scope()
    }
}

/// A client bound to one provider and one account scope. After a reset, its
/// results are no longer cached or served.
pub(crate) struct CachedDebrid {
    inner: Arc<dyn DebridApi>,
    provider: DebridKind,
    scope: AccountScope,
    caches: Arc<DebridCaches>,
}
impl CachedDebrid {
    /// `scope` must be read from `caches` before the credential behind `inner`
    /// was read. Credential writes reset the caches both before and after the
    /// keyring write, so a scope read earlier than the token is never newer
    /// than that token: at worst an old scope holds a new token, and its
    /// results are then dropped rather than served to the new account.
    pub(crate) fn new(
        inner: Arc<dyn DebridApi>,
        provider: DebridKind,
        scope: AccountScope,
        caches: Arc<DebridCaches>,
    ) -> Self {
        Self {
            scope,
            inner,
            provider,
            caches,
        }
    }
    fn torrent_key(&self, torrent: &InfoHash) -> TorrentKey {
        TorrentKey {
            provider: self.provider,
            scope: self.scope,
            torrent: torrent.clone(),
        }
    }
    fn file_key(&self, identity: MediaIdentity) -> FileKey {
        FileKey {
            provider: self.provider,
            scope: self.scope,
            identity,
        }
    }
    fn cached_url(&self, key: &FileKey) -> Option<ResolvedMedia> {
        let (now, unix) = (self.caches.clock)();
        let mut state = self.caches.lock();
        let (resolved, deadline) = state.url(key, now)?;
        let mut served = resolved.clone();
        // The consumer renews by the cache deadline, never later.
        served.expires_at = Some(served_expiry(now, unix, deadline, resolved.expires_at)?);
        Some(served)
    }
    fn store_url(&self, resolved: &ResolvedMedia) {
        let (now, unix) = (self.caches.clock)();
        let key = self.file_key(resolved.identity.clone());
        self.caches
            .lock()
            .insert_url(key, resolved.clone(), now, unix, resolved.expires_at);
    }
    /// Records the file a job is about to select, and returns whether the job
    /// was handed out from the cache but can no longer serve `file_id`.
    fn select_on_job(&self, prepared: &PreparedTorrent, file_id: &str) -> bool {
        let (now, _) = (self.caches.clock)();
        let mut state = self.caches.lock();
        let Some(entry) = state.torrent(&self.torrent_key(&prepared.source.hash), now) else {
            return false;
        };
        if entry.value.job_id != prepared.job_id {
            return false;
        }
        if entry.reused && !job_serves_file(self.provider, entry.selected_file.as_deref(), file_id)
        {
            return true;
        }
        entry.selected_file = Some(file_id.to_owned());
        false
    }
    /// Drops a job the provider no longer serves, with its torrent's URLs.
    /// Returns whether that job had been handed out from the cache.
    fn drop_job(&self, prepared: &PreparedTorrent) -> bool {
        let key = self.torrent_key(&prepared.source.hash);
        let (now, _) = (self.caches.clock)();
        let mut state = self.caches.lock();
        let Some((entry, _)) = state.torrents.get(&key, now, Duration::ZERO) else {
            return false;
        };
        if entry.value.job_id != prepared.job_id {
            return false;
        }
        let reused = entry.reused;
        state.torrents.remove(&key);
        let torrent = &prepared.source.hash;
        state.urls.retain(|key, _| &key.identity.torrent != torrent);
        reused
    }
    /// Prepares the torrent again without the cache and resolves the file with
    /// the same path and size, so a reused job never fails a resolve that a
    /// fresh preparation would serve.
    fn resolve_fresh(
        &self,
        source: &TorrentSource,
        file: &RemoteFile,
        cancel: &AtomicBool,
    ) -> Result<ResolvedMedia, DebridError> {
        tracing::debug!(
            category = "debrid_cache_job_refresh",
            "Reused debrid job replaced"
        );
        let fresh = self.inner.prepare(source, cancel)?;
        let matches: Vec<_> = fresh
            .files
            .iter()
            .filter(|f| f.path == file.path && f.size == file.size)
            .collect();
        let [found] = matches.as_slice() else {
            return Err(DebridError::FileNotFound);
        };
        let file_id = found.id.clone();
        let (now, _) = (self.caches.clock)();
        self.caches.lock().insert_torrent(
            self.torrent_key(&source.hash),
            TorrentEntry {
                value: fresh.clone(),
                selected_file: Some(file_id.clone()),
                reused: false,
            },
            now,
        );
        let result = self.inner.resolve_file(&fresh, &file_id, cancel);
        if result.as_ref().is_err_and(|e| ends_job(*e)) {
            self.drop_job(&fresh);
        }
        result
    }
    fn on_error(&self, error: DebridError) {
        // A rejection seen by a client of an older scope says nothing about
        // the credential now in effect; it must not clear the newer scope.
        if error == DebridError::CredentialRejected
            && self.caches.lock().reset_if_current(self.scope)
        {
            tracing::debug!(category = "debrid_cache_reset", "Debrid caches cleared");
        }
    }
}
/// Errors after which a cached job is no longer trusted. `DebridError` cannot
/// tell a dead job from a failed link: `Failed` covers a Real-Debrid job in an
/// error, dead or virus state and an AllDebrid link that failed to generate.
/// Both drop the job; the next preparation adds the magnet again.
fn ends_job(error: DebridError) -> bool {
    matches!(error, DebridError::FileNotFound | DebridError::Failed)
}
impl DebridApi for CachedDebrid {
    fn prepare(
        &self,
        source: &TorrentSource,
        cancel: &AtomicBool,
    ) -> Result<PreparedTorrent, DebridError> {
        http::check(cancel)?;
        let key = self.torrent_key(&source.hash);
        let (now, _) = (self.caches.clock)();
        if let Some(entry) = self.caches.lock().torrent(&key, now)
            && entry.value.provider == self.provider
            && entry.value.source == *source
        {
            entry.reused = true;
            tracing::debug!(
                category = "debrid_cache_hit",
                kind = "torrent",
                "Debrid cache hit"
            );
            return Ok(entry.value.clone());
        }
        let prepared = self
            .inner
            .prepare(source, cancel)
            .inspect_err(|e| self.on_error(*e))?;
        let (now, _) = (self.caches.clock)();
        self.caches.lock().insert_torrent(
            key,
            TorrentEntry {
                value: prepared.clone(),
                selected_file: None,
                reused: false,
            },
            now,
        );
        Ok(prepared)
    }
    fn resolve_file(
        &self,
        prepared: &PreparedTorrent,
        file_id: &str,
        cancel: &AtomicBool,
    ) -> Result<ResolvedMedia, DebridError> {
        http::check(cancel)?;
        // Unknown files, provider mismatches and zero sizes stay the client's errors.
        let Some(file) = prepared
            .files
            .iter()
            .find(|file| file.id == file_id)
            .filter(|_| prepared.provider == self.provider)
        else {
            return self.inner.resolve_file(prepared, file_id, cancel);
        };
        let key = self.file_key(MediaIdentity {
            torrent: prepared.source.hash.clone(),
            file_path: file.path.clone(),
            size: file.size,
        });
        if let Some(resolved) = self.cached_url(&key) {
            tracing::debug!(
                category = "debrid_cache_hit",
                kind = "url",
                "Debrid cache hit"
            );
            return Ok(resolved);
        }
        let result = if self.select_on_job(prepared, file_id) {
            self.resolve_fresh(&prepared.source, file, cancel)
        } else {
            match self.inner.resolve_file(prepared, file_id, cancel) {
                Err(error) if ends_job(error) && self.drop_job(prepared) => {
                    self.resolve_fresh(&prepared.source, file, cancel)
                }
                result => result,
            }
        };
        match &result {
            Ok(resolved) => self.store_url(resolved),
            Err(error) => {
                if ends_job(*error) {
                    self.drop_job(prepared);
                }
                self.on_error(*error);
            }
        }
        result
    }
    fn check_account(&self, cancel: &AtomicBool) -> Result<super::AccountInfo, DebridError> {
        self.inner.check_account(cancel)
    }
    fn forget_file(&self, identity: &MediaIdentity) {
        let key = self.file_key(identity.clone());
        self.caches.lock().urls.remove(&key);
    }
    fn forget_torrent(&self, torrent: &InfoHash) {
        let key = self.torrent_key(torrent);
        let mut state = self.caches.lock();
        state.torrents.remove(&key);
        state.urls.retain(|key, _| &key.identity.torrent != torrent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::SensitiveUrl;
    use kinema_core::debrid_cache::{URL_LOCAL_TTL, URL_UNKNOWN_EXPIRY_TTL};
    use std::{
        sync::atomic::{AtomicU64, AtomicUsize, Ordering},
        time::Duration,
    };

    /// A scripted provider that counts calls and can fail on demand.
    #[derive(Default)]
    struct Script {
        prepares: AtomicUsize,
        resolves: Mutex<Vec<(String, String)>>,
        jobs: AtomicUsize,
        fail_resolve: Mutex<Option<DebridError>>,
        fail_prepare: Mutex<Option<DebridError>>,
        expires_at: Mutex<Option<u64>>,
        provider: Mutex<Option<DebridKind>>,
        /// Resets these caches while a preparation is in flight.
        reset_during_prepare: Mutex<Option<Arc<DebridCaches>>>,
    }
    struct Fake(Arc<Script>);
    impl DebridApi for Fake {
        fn prepare(
            &self,
            source: &TorrentSource,
            _: &AtomicBool,
        ) -> Result<PreparedTorrent, DebridError> {
            self.0.prepares.fetch_add(1, Ordering::Relaxed);
            if let Some(caches) = self
                .0
                .reset_during_prepare
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            {
                caches.reset();
            }
            if let Some(error) = *self
                .0
                .fail_prepare
                .lock()
                .unwrap_or_else(|e| e.into_inner())
            {
                return Err(error);
            }
            let job = self.0.jobs.fetch_add(1, Ordering::Relaxed);
            Ok(PreparedTorrent {
                provider: self
                    .0
                    .provider
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .unwrap_or(DebridKind::RealDebrid),
                source: source.clone(),
                job_id: format!("job-{job}"),
                files: ["S01E01.mkv", "S01E02.mkv"]
                    .iter()
                    .enumerate()
                    .map(|(index, path)| RemoteFile {
                        id: format!("{}", index + 1 + job * 10),
                        path: (*path).into(),
                        size: 8,
                    })
                    .collect(),
            })
        }
        fn resolve_file(
            &self,
            prepared: &PreparedTorrent,
            file_id: &str,
            _: &AtomicBool,
        ) -> Result<ResolvedMedia, DebridError> {
            self.0
                .resolves
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((prepared.job_id.clone(), file_id.into()));
            if let Some(error) = *self
                .0
                .fail_resolve
                .lock()
                .unwrap_or_else(|e| e.into_inner())
            {
                return Err(error);
            }
            let file = prepared
                .files
                .iter()
                .find(|f| f.id == file_id)
                .ok_or(DebridError::FileNotFound)?;
            let count = self
                .0
                .resolves
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len();
            Ok(ResolvedMedia {
                identity: MediaIdentity {
                    torrent: prepared.source.hash.clone(),
                    file_path: file.path.clone(),
                    size: file.size,
                },
                file_name: file.path.clone(),
                url: SensitiveUrl::new(
                    reqwest::Url::parse(&format!("https://cdn.example/{count}"))
                        .map_err(|_| DebridError::InvalidUrl)?,
                )?,
                expires_at: *self.0.expires_at.lock().unwrap_or_else(|e| e.into_inner()),
            })
        }
        fn check_account(
            &self,
            _: &AtomicBool,
        ) -> Result<crate::providers::AccountInfo, DebridError> {
            Ok(Default::default())
        }
    }
    struct Harness {
        script: Arc<Script>,
        caches: Arc<DebridCaches>,
        elapsed: Arc<AtomicU64>,
    }
    const UNIX: u64 = 1_000_000;
    impl Harness {
        fn new() -> Self {
            let start = Instant::now();
            let elapsed = Arc::new(AtomicU64::new(0));
            let clock = elapsed.clone();
            Self {
                script: Arc::default(),
                caches: Arc::new(DebridCaches::with_clock(Arc::new(move || {
                    let secs = clock.load(Ordering::Relaxed);
                    (start + Duration::from_secs(secs), Some(UNIX + secs))
                }))),
                elapsed,
            }
        }
        fn client(&self) -> CachedDebrid {
            CachedDebrid::new(
                Arc::new(Fake(self.script.clone())),
                self.script
                    .provider
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .unwrap_or(DebridKind::RealDebrid),
                self.caches.scope(),
                self.caches.clone(),
            )
        }
        fn advance(&self, by: Duration) {
            self.elapsed.fetch_add(by.as_secs(), Ordering::Relaxed);
        }
        fn prepares(&self) -> usize {
            self.script.prepares.load(Ordering::Relaxed)
        }
        fn resolves(&self) -> Vec<(String, String)> {
            self.script
                .resolves
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        }
    }
    fn hash(c: char) -> InfoHash {
        let Ok(hash) = InfoHash::new(c.to_string().repeat(40)) else {
            panic!("fixture hashes are valid");
        };
        hash
    }
    fn source() -> TorrentSource {
        TorrentSource {
            hash: hash('a'),
            file_index: None,
            filename: None,
        }
    }
    fn idle() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn repeat_preparation_and_resolution_reuse_successes() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        let first = client.prepare(&source(), &idle())?;
        let again = client.prepare(&source(), &idle())?;
        assert_eq!(first, again);
        assert_eq!(h.prepares(), 1);
        let url = client.resolve_file(&first, "1", &idle())?;
        assert_eq!(url.expires_at, None, "a fresh result is returned unchanged");
        let reused = client.resolve_file(&again, "1", &idle())?;
        assert_eq!(h.resolves().len(), 1);
        assert_eq!(reused.url.as_url(), url.url.as_url());
        assert_eq!(reused.identity, url.identity);
        // The consumer must renew by the local deadline.
        assert_eq!(
            reused.expires_at,
            Some(UNIX + URL_UNKNOWN_EXPIRY_TTL.as_secs())
        );
        Ok(())
    }

    #[test]
    fn expired_entries_are_fetched_again() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        let prepared = client.prepare(&source(), &idle())?;
        client.resolve_file(&prepared, "1", &idle())?;
        h.advance(URL_UNKNOWN_EXPIRY_TTL);
        client.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(h.resolves().len(), 2);
        h.advance(URL_LOCAL_TTL);
        client.prepare(&source(), &idle())?;
        assert_eq!(h.prepares(), 2);
        Ok(())
    }

    #[test]
    fn provider_expiry_limits_reuse() -> Result<(), DebridError> {
        let h = Harness::new();
        *h.script
            .expires_at
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(UNIX + 200);
        let client = h.client();
        let prepared = client.prepare(&source(), &idle())?;
        client.resolve_file(&prepared, "1", &idle())?;
        let reused = client.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(reused.expires_at, Some(UNIX + 140));
        h.advance(Duration::from_secs(115));
        client.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(
            h.resolves().len(),
            2,
            "less than the minimum left: fetched again"
        );
        // Too close to expiry to cache at all.
        *h.script
            .expires_at
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(UNIX + 150);
        client.resolve_file(&prepared, "2", &idle())?;
        client.resolve_file(&prepared, "2", &idle())?;
        assert_eq!(h.resolves().len(), 4);
        Ok(())
    }

    #[test]
    fn failures_are_never_cached() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        *h.script
            .fail_prepare
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(DebridError::Transport);
        assert_eq!(
            client.prepare(&source(), &idle()),
            Err(DebridError::Transport)
        );
        *h.script
            .fail_prepare
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        let prepared = client.prepare(&source(), &idle())?;
        assert_eq!(h.prepares(), 2);
        *h.script
            .fail_resolve
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(DebridError::RateLimited);
        assert!(matches!(
            client.resolve_file(&prepared, "1", &idle()),
            Err(DebridError::RateLimited)
        ));
        *h.script
            .fail_resolve
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        client.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(h.resolves().len(), 2);
        // A transient failure keeps the job; only `FileNotFound` or `Failed`
        // drop it (see `ends_job`).
        assert_eq!(h.prepares(), 2);
        Ok(())
    }

    #[test]
    fn credential_reset_and_rejection_clear_everything() -> Result<(), DebridError> {
        let h = Harness::new();
        let stale = h.client();
        let prepared = stale.prepare(&source(), &idle())?;
        stale.resolve_file(&prepared, "1", &idle())?;
        h.caches.reset();
        // A client from before the reset neither serves nor repopulates entries.
        stale.resolve_file(&prepared, "1", &idle())?;
        stale.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(h.resolves().len(), 3);
        let fresh = h.client();
        fresh.prepare(&source(), &idle())?;
        assert_eq!(h.prepares(), 2);
        fresh.prepare(&source(), &idle())?;
        assert_eq!(h.prepares(), 2);
        *h.script
            .fail_prepare
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(DebridError::CredentialRejected);
        let other = TorrentSource {
            hash: hash('b'),
            ..source()
        };
        assert!(fresh.prepare(&other, &idle()).is_err());
        assert!(h.caches.lock().torrents.is_empty());
        Ok(())
    }

    #[test]
    fn stale_scope_results_landing_after_reset_stay_invisible() -> Result<(), DebridError> {
        let h = Harness::new();
        let stale = h.client();
        // The credential changes while this preparation waits on the provider.
        *h.script
            .reset_during_prepare
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(h.caches.clone());
        let prepared = stale.prepare(&source(), &idle())?;
        assert!(h.caches.lock().torrents.is_empty(), "late insert dropped");
        let fresh = h.client();
        fresh.prepare(&source(), &idle())?;
        assert_eq!(h.prepares(), 2, "the new scope prepares again");
        // A resolve by the stale client is not visible to the new scope either.
        stale.resolve_file(&prepared, "1", &idle())?;
        assert!(h.caches.lock().urls.is_empty());
        fresh.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(h.resolves().len(), 2);
        Ok(())
    }

    #[test]
    fn stale_scope_rejection_does_not_clear_the_new_scope() -> Result<(), DebridError> {
        let h = Harness::new();
        let stale = h.client();
        h.caches.reset();
        let fresh = h.client();
        fresh.prepare(&source(), &idle())?;
        *h.script
            .fail_prepare
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(DebridError::CredentialRejected);
        let other = TorrentSource {
            hash: hash('b'),
            ..source()
        };
        assert_eq!(
            stale.prepare(&other, &idle()),
            Err(DebridError::CredentialRejected)
        );
        assert_eq!(h.caches.lock().torrents.len(), 1);
        assert_eq!(h.caches.scope(), fresh.scope);
        Ok(())
    }

    #[test]
    fn canceled_requests_never_serve_cached_results() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        let prepared = client.prepare(&source(), &idle())?;
        client.resolve_file(&prepared, "1", &idle())?;
        let canceled = AtomicBool::new(true);
        assert!(matches!(
            client.prepare(&source(), &canceled),
            Err(DebridError::Canceled)
        ));
        assert!(matches!(
            client.resolve_file(&prepared, "1", &canceled),
            Err(DebridError::Canceled)
        ));
        Ok(())
    }

    #[test]
    fn reused_real_debrid_job_is_replaced_for_another_file() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        let first = client.prepare(&source(), &idle())?;
        client.resolve_file(&first, "1", &idle())?;
        // A later preparation reuses the job, which already selected file 1.
        let reused = client.prepare(&source(), &idle())?;
        let second = client.resolve_file(&reused, "2", &idle())?;
        assert_eq!(second.identity.file_path, "S01E02.mkv");
        assert_eq!(h.prepares(), 2);
        assert_eq!(
            h.resolves(),
            [("job-0".into(), "1".into()), ("job-1".into(), "12".into())]
        );
        Ok(())
    }

    #[test]
    fn unreused_jobs_and_alldebrid_keep_todays_resolution() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        let prepared = client.prepare(&source(), &idle())?;
        client.resolve_file(&prepared, "1", &idle())?;
        client.resolve_file(&prepared, "2", &idle())?;
        assert_eq!(h.prepares(), 1);

        let h = Harness::new();
        *h.script.provider.lock().unwrap_or_else(|e| e.into_inner()) = Some(DebridKind::AllDebrid);
        let client = h.client();
        let first = client.prepare(&source(), &idle())?;
        client.resolve_file(&first, "1", &idle())?;
        let reused = client.prepare(&source(), &idle())?;
        client.resolve_file(&reused, "2", &idle())?;
        assert_eq!(h.prepares(), 1);
        Ok(())
    }

    #[test]
    fn dead_reused_job_is_prepared_again_once() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        client.prepare(&source(), &idle())?;
        let stale = client.prepare(&source(), &idle())?;
        // The user removed the torrent from the account since it was cached.
        *h.script
            .fail_resolve
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(DebridError::FileNotFound);
        assert_eq!(
            client.resolve_file(&stale, "1", &idle()).map(|_| ()),
            Err(DebridError::FileNotFound)
        );
        assert_eq!(h.prepares(), 2, "one fresh preparation, no loop");
        assert!(h.caches.lock().torrents.is_empty());
        // A job that was never reused fails exactly as before.
        let h = Harness::new();
        let client = h.client();
        let prepared = client.prepare(&source(), &idle())?;
        *h.script
            .fail_resolve
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(DebridError::Failed);
        assert!(client.resolve_file(&prepared, "1", &idle()).is_err());
        assert_eq!(h.prepares(), 1);
        assert!(h.caches.lock().torrents.is_empty());
        Ok(())
    }

    #[test]
    fn forgetting_forces_renewal_to_fetch() -> Result<(), DebridError> {
        let h = Harness::new();
        let client = h.client();
        let prepared = client.prepare(&source(), &idle())?;
        let url = client.resolve_file(&prepared, "1", &idle())?;
        client.forget_file(&url.identity);
        client.resolve_file(&prepared, "1", &idle())?;
        assert_eq!(h.resolves().len(), 2);
        client.forget_torrent(&prepared.source.hash);
        client.prepare(&source(), &idle())?;
        client.resolve_file(&prepared, "1", &idle())?;
        assert_eq!((h.prepares(), h.resolves().len()), (2, 3));
        Ok(())
    }
}
