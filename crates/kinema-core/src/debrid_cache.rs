//! Pure validity-cache policy for debrid results: keys, deadlines, bounds and
//! eviction. Caches are small, in-memory and per process; nothing here touches
//! disk, SQLite or credentials.
//!
//! Every key carries the provider and an opaque [`AccountScope`]. The scope is a
//! local epoch, never a token or a token hash: the owner advances it with
//! [`DebridValidity::reset`] whenever credentials or the active account change,
//! which also drops every entry. Callers insert only successful results; a
//! failure is never cached, so it cannot be mistaken for a successful empty one.
use crate::sources::{DebridKind, InfoHash, MediaIdentity};
use std::time::{Duration, Instant};

/// The most prepared torrents (status and file list) kept at once.
pub const MAX_TORRENTS: usize = 32;
/// The most resolved media URLs kept at once.
pub const MAX_URLS: usize = 64;
/// How long a prepared torrent (job past conversion plus its file list) is reused.
pub const TORRENT_TTL: Duration = Duration::from_secs(5 * 60);
/// Local cap on URL reuse, even when the provider reports a later expiry.
pub const URL_LOCAL_TTL: Duration = Duration::from_secs(15 * 60);
/// Reuse window when the provider reports no expiry. Shorter than the media
/// service's own five-minute link age, so a reused URL is never older than a
/// fresh one could become.
pub const URL_UNKNOWN_EXPIRY_TTL: Duration = Duration::from_secs(4 * 60);
/// Safety margin taken off a provider-reported expiry.
pub const URL_EXPIRY_MARGIN: Duration = Duration::from_secs(60);
/// A URL with less validity left than this is not handed out again.
pub const URL_MIN_REMAINING: Duration = Duration::from_secs(30);

/// An opaque account epoch. It identifies "the credentials in effect since the
/// last reset", never the account or token itself.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AccountScope(u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TorrentKey {
    pub provider: DebridKind,
    pub scope: AccountScope,
    pub torrent: InfoHash,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileKey {
    pub provider: DebridKind,
    pub scope: AccountScope,
    pub identity: MediaIdentity,
}

/// The reuse deadline of a resolved URL: the earlier of the provider expiry
/// minus [`URL_EXPIRY_MARGIN`] and [`URL_LOCAL_TTL`]; [`URL_UNKNOWN_EXPIRY_TTL`]
/// when the expiry is unknown. `None` means "do not cache": the expiry is too
/// close, already past, or cannot be compared because the wall clock is
/// unavailable.
///
/// `now` is the monotonic clock; `now_unix` and `expires_at` are Unix seconds.
pub fn url_deadline(
    now: Instant,
    now_unix: Option<u64>,
    expires_at: Option<u64>,
) -> Option<Instant> {
    let Some(expiry) = expires_at else {
        return now.checked_add(URL_UNKNOWN_EXPIRY_TTL);
    };
    let remaining = expiry.checked_sub(now_unix?)?;
    let usable = Duration::from_secs(remaining).checked_sub(URL_EXPIRY_MARGIN)?;
    if usable < URL_MIN_REMAINING {
        return None;
    }
    now.checked_add(usable.min(URL_LOCAL_TTL))
}

/// The reuse deadline of a prepared torrent.
pub fn torrent_deadline(now: Instant) -> Option<Instant> {
    now.checked_add(TORRENT_TTL)
}

/// The Unix expiry to report for a URL handed out from the cache, so that its
/// consumer renews no later than the cache deadline. Keeps an earlier provider
/// expiry. `None` (wall clock unavailable) means the entry must not be served.
pub fn served_expiry(
    now: Instant,
    now_unix: Option<u64>,
    deadline: Instant,
    provider_expiry: Option<u64>,
) -> Option<u64> {
    let local = now_unix?.checked_add(deadline.checked_duration_since(now)?.as_secs())?;
    Some(provider_expiry.map_or(local, |expiry| expiry.min(local)))
}

/// Whether an existing provider job can resolve `file_id`. Real-Debrid binds a
/// job to the files selected on it, so a job that already selected another file
/// cannot serve this one; AllDebrid jobs expose every file.
pub fn job_serves_file(provider: DebridKind, selected: Option<&str>, file_id: &str) -> bool {
    match provider {
        DebridKind::AllDebrid => true,
        DebridKind::RealDebrid => selected.is_none_or(|selected| selected == file_id),
    }
}

/// A bounded map with per-entry deadlines and least-recently-used eviction.
/// Linear scans are deliberate: capacities are a few dozen entries.
#[derive(Debug)]
pub struct ValidityCache<K, V> {
    capacity: usize,
    tick: u64,
    entries: Vec<Entry<K, V>>,
}
#[derive(Debug)]
struct Entry<K, V> {
    key: K,
    value: V,
    deadline: Instant,
    used: u64,
}

impl<K: Eq, V> ValidityCache<K, V> {
    /// A capacity of zero is raised to one.
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            tick: 0,
            entries: Vec::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// The live entry and its deadline. An entry with less than `min_remaining`
    /// left counts as expired and is dropped.
    pub fn get(
        &mut self,
        key: &K,
        now: Instant,
        min_remaining: Duration,
    ) -> Option<(&mut V, Instant)> {
        let index = self.entries.iter().position(|entry| &entry.key == key)?;
        let live = self.entries[index]
            .deadline
            .checked_duration_since(now)
            .is_some_and(|left| left > Duration::ZERO && left >= min_remaining);
        if !live {
            self.entries.swap_remove(index);
            return None;
        }
        self.tick += 1;
        let entry = &mut self.entries[index];
        entry.used = self.tick;
        Some((&mut entry.value, entry.deadline))
    }
    /// Stores or replaces `key`. A deadline that is not after `now` is ignored.
    /// When full, expired entries go first, then the least recently used one.
    pub fn insert(&mut self, key: K, value: V, deadline: Instant, now: Instant) {
        self.entries.retain(|entry| entry.key != key);
        if deadline <= now {
            return;
        }
        if self.entries.len() >= self.capacity {
            self.entries.retain(|entry| entry.deadline > now);
        }
        while self.entries.len() >= self.capacity {
            let Some(oldest) = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(index, _)| index)
            else {
                break;
            };
            self.entries.swap_remove(oldest);
        }
        self.tick += 1;
        self.entries.push(Entry {
            key,
            value,
            deadline,
            used: self.tick,
        });
    }
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let index = self.entries.iter().position(|entry| &entry.key == key)?;
        Some(self.entries.swap_remove(index).value)
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.entries.retain(|entry| keep(&entry.key, &entry.value));
    }
    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

/// A cached prepared torrent and what is known about its provider job.
#[derive(Clone, Debug)]
pub struct TorrentEntry<T> {
    pub value: T,
    /// The file last selected or resolved on this job, if any.
    pub selected_file: Option<String>,
    /// The job was handed out from the cache at least once.
    pub reused: bool,
}

/// The torrent and URL caches of one process, with the current account scope.
/// Inserts under any other scope are dropped, so work that started before a
/// credential change cannot repopulate the caches afterwards.
#[derive(Debug)]
pub struct DebridValidity<T, U> {
    scope: u64,
    pub torrents: ValidityCache<TorrentKey, TorrentEntry<T>>,
    pub urls: ValidityCache<FileKey, U>,
}

impl<T, U> Default for DebridValidity<T, U> {
    fn default() -> Self {
        Self {
            scope: 0,
            torrents: ValidityCache::new(MAX_TORRENTS),
            urls: ValidityCache::new(MAX_URLS),
        }
    }
}

impl<T, U> DebridValidity<T, U> {
    pub fn scope(&self) -> AccountScope {
        AccountScope(self.scope)
    }
    /// Drops every entry and starts a new account scope. Call it when any
    /// credential is saved or deleted, and when the active account changes.
    pub fn reset(&mut self) -> AccountScope {
        self.torrents.clear();
        self.urls.clear();
        self.scope = self.scope.wrapping_add(1);
        self.scope()
    }
    /// Resets only if `scope` is still current, so a late signal from work
    /// that began under an older scope cannot clear a newer one.
    pub fn reset_if_current(&mut self, scope: AccountScope) -> bool {
        if scope != self.scope() {
            return false;
        }
        self.reset();
        true
    }
    pub fn insert_torrent(&mut self, key: TorrentKey, entry: TorrentEntry<T>, now: Instant) {
        if key.scope != self.scope() {
            return;
        }
        if let Some(deadline) = torrent_deadline(now) {
            self.torrents.insert(key, entry, deadline, now);
        }
    }
    /// Caches a URL until [`url_deadline`]; one that may not be cached is dropped.
    pub fn insert_url(
        &mut self,
        key: FileKey,
        value: U,
        now: Instant,
        now_unix: Option<u64>,
        expires_at: Option<u64>,
    ) {
        if key.scope != self.scope() {
            return;
        }
        match url_deadline(now, now_unix, expires_at) {
            Some(deadline) => self.urls.insert(key, value, deadline, now),
            None => {
                self.urls.remove(&key);
            }
        }
    }
    /// A live URL with at least [`URL_MIN_REMAINING`] left, and its deadline.
    pub fn url(&mut self, key: &FileKey, now: Instant) -> Option<(&mut U, Instant)> {
        if key.scope != self.scope() {
            return None;
        }
        self.urls.get(key, now, URL_MIN_REMAINING)
    }
    /// A live prepared torrent. Callers mark it `reused` when they hand it out.
    pub fn torrent(&mut self, key: &TorrentKey, now: Instant) -> Option<&mut TorrentEntry<T>> {
        if key.scope != self.scope() {
            return None;
        }
        self.torrents
            .get(key, now, Duration::ZERO)
            .map(|(entry, _)| entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(c: char) -> InfoHash {
        let Ok(hash) = InfoHash::new(c.to_string().repeat(40)) else {
            panic!("fixture hashes are valid");
        };
        hash
    }
    fn identity(torrent: char, path: &str) -> MediaIdentity {
        MediaIdentity {
            torrent: hash(torrent),
            file_path: path.into(),
            size: 8,
        }
    }
    fn file_key(scope: AccountScope, path: &str) -> FileKey {
        FileKey {
            provider: DebridKind::RealDebrid,
            scope,
            identity: identity('a', path),
        }
    }
    fn torrent_key(scope: AccountScope, torrent: char) -> TorrentKey {
        TorrentKey {
            provider: DebridKind::RealDebrid,
            scope,
            torrent: hash(torrent),
        }
    }
    fn entry(value: u8) -> TorrentEntry<u8> {
        TorrentEntry {
            value,
            selected_file: None,
            reused: false,
        }
    }
    const MIN: Duration = Duration::from_secs(60);

    #[test]
    fn unknown_expiry_uses_the_conservative_ttl() {
        let now = Instant::now();
        assert_eq!(
            url_deadline(now, Some(1_000), None),
            Some(now + URL_UNKNOWN_EXPIRY_TTL)
        );
        // No wall clock is needed when there is no expiry to compare.
        assert_eq!(
            url_deadline(now, None, None),
            Some(now + URL_UNKNOWN_EXPIRY_TTL)
        );
    }

    #[test]
    fn known_expiry_uses_the_earlier_of_margin_and_local_cap() {
        let now = Instant::now();
        // Ten minutes left: expiry minus the margin is earlier than the local cap.
        assert_eq!(
            url_deadline(now, Some(1_000), Some(1_600)),
            Some(now + Duration::from_secs(540))
        );
        // A day left: the local cap wins.
        assert_eq!(
            url_deadline(now, Some(1_000), Some(1_000 + 86_400)),
            Some(now + URL_LOCAL_TTL)
        );
    }

    #[test]
    fn near_past_or_incomparable_expiry_is_not_cached() {
        let now = Instant::now();
        assert_eq!(url_deadline(now, Some(1_000), Some(900)), None);
        assert_eq!(url_deadline(now, Some(1_000), Some(1_000)), None);
        // Inside the margin, and just short of the minimum remaining time.
        assert_eq!(url_deadline(now, Some(1_000), Some(1_059)), None);
        assert_eq!(url_deadline(now, Some(1_000), Some(1_089)), None);
        assert_eq!(
            url_deadline(now, Some(1_000), Some(1_090)),
            Some(now + URL_MIN_REMAINING)
        );
        assert_eq!(url_deadline(now, None, Some(5_000)), None);
    }

    #[test]
    fn served_expiry_never_outlives_the_cache_or_the_provider() {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(100);
        assert_eq!(served_expiry(now, Some(1_000), deadline, None), Some(1_100));
        assert_eq!(
            served_expiry(now, Some(1_000), deadline, Some(1_050)),
            Some(1_050)
        );
        assert_eq!(
            served_expiry(now, Some(1_000), deadline, Some(9_000)),
            Some(1_100)
        );
        assert_eq!(served_expiry(now, None, deadline, None), None);
        assert_eq!(
            served_expiry(deadline + MIN, Some(1_000), deadline, None),
            None
        );
    }

    #[test]
    fn real_debrid_jobs_serve_only_their_selected_file() {
        assert!(job_serves_file(DebridKind::RealDebrid, None, "1"));
        assert!(job_serves_file(DebridKind::RealDebrid, Some("1"), "1"));
        assert!(!job_serves_file(DebridKind::RealDebrid, Some("1"), "2"));
        assert!(job_serves_file(DebridKind::AllDebrid, Some("1"), "2"));
    }

    #[test]
    fn entries_expire_on_the_injected_clock() {
        let start = Instant::now();
        let mut cache = ValidityCache::new(4);
        cache.insert(1, "one", start + MIN, start);
        assert_eq!(
            cache
                .get(&1, start + MIN / 2, Duration::ZERO)
                .map(|(v, _)| *v),
            Some("one")
        );
        // Not enough time left for the caller's minimum: dropped.
        assert!(cache.get(&1, start + MIN / 2, MIN).is_none());
        assert!(cache.is_empty());
        cache.insert(2, "two", start + MIN, start);
        assert!(cache.get(&2, start + MIN, Duration::ZERO).is_none());
        assert!(cache.is_empty());
        // A deadline that has already passed is never stored.
        cache.insert(3, "three", start, start);
        assert!(cache.is_empty());
    }

    #[test]
    fn bound_evicts_expired_first_then_least_recently_used() {
        let start = Instant::now();
        let mut cache = ValidityCache::new(2);
        cache.insert(1, 1, start + MIN, start);
        cache.insert(2, 2, start + MIN, start);
        // Touch 1, so 2 is the least recently used.
        assert!(cache.get(&1, start, Duration::ZERO).is_some());
        cache.insert(3, 3, start + MIN, start);
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&2, start, Duration::ZERO).is_none());
        assert!(cache.get(&1, start, Duration::ZERO).is_some());
        // An expired entry is evicted before a live one, even a less recent one.
        let mut cache = ValidityCache::new(2);
        cache.insert(1, 1, start + MIN * 3, start);
        cache.insert(2, 2, start + MIN, start);
        cache.insert(3, 3, start + MIN * 3, start + MIN * 2);
        assert!(cache.get(&1, start + MIN * 2, Duration::ZERO).is_some());
        assert!(cache.get(&3, start + MIN * 2, Duration::ZERO).is_some());
        // Replacing a key never grows the cache.
        cache.insert(3, 30, start + MIN * 3, start + MIN * 2);
        assert_eq!(cache.len(), 2);
        assert_eq!(ValidityCache::<u8, u8>::new(0).capacity, 1);
    }

    #[test]
    fn credential_change_drops_entries_and_rejects_stale_scopes() {
        let now = Instant::now();
        let mut caches = DebridValidity::<u8, &str>::default();
        let old = caches.scope();
        caches.insert_url(file_key(old, "a.mkv"), "url", now, Some(1_000), None);
        caches.insert_torrent(torrent_key(old, 'a'), entry(1), now);
        assert!(caches.url(&file_key(old, "a.mkv"), now).is_some());
        assert!(caches.torrent(&torrent_key(old, 'a'), now).is_some());

        let new = caches.reset();
        assert_ne!(old, new);
        assert!(caches.urls.is_empty() && caches.torrents.is_empty());
        // Work that started under the old scope cannot repopulate or read the caches.
        caches.insert_url(file_key(old, "a.mkv"), "late", now, Some(1_000), None);
        caches.insert_torrent(torrent_key(old, 'a'), entry(2), now);
        assert!(caches.urls.is_empty() && caches.torrents.is_empty());
        assert!(caches.url(&file_key(old, "a.mkv"), now).is_none());
        caches.insert_url(file_key(new, "a.mkv"), "fresh", now, Some(1_000), None);
        assert_eq!(
            caches.url(&file_key(new, "a.mkv"), now).map(|(v, _)| *v),
            Some("fresh")
        );
        assert!(caches.url(&file_key(old, "a.mkv"), now).is_none());
    }

    #[test]
    fn stale_scope_cannot_reset_a_newer_one() {
        let now = Instant::now();
        let mut caches = DebridValidity::<u8, &str>::default();
        let old = caches.scope();
        let new = caches.reset();
        caches.insert_url(file_key(new, "a.mkv"), "url", now, None, None);
        assert!(!caches.reset_if_current(old));
        assert_eq!(caches.scope(), new);
        assert!(caches.url(&file_key(new, "a.mkv"), now).is_some());
        assert!(caches.reset_if_current(new));
        assert!(caches.urls.is_empty());
        assert_ne!(caches.scope(), new);
    }

    #[test]
    fn keys_separate_provider_and_file_identity() {
        let now = Instant::now();
        let mut caches = DebridValidity::<u8, &str>::default();
        let scope = caches.scope();
        caches.insert_url(file_key(scope, "a.mkv"), "a", now, None, None);
        assert!(caches.url(&file_key(scope, "b.mkv"), now).is_none());
        let other_provider = FileKey {
            provider: DebridKind::AllDebrid,
            ..file_key(scope, "a.mkv")
        };
        assert!(caches.url(&other_provider, now).is_none());
        let mut resized = file_key(scope, "a.mkv");
        resized.identity.size = 9;
        assert!(caches.url(&resized, now).is_none());
        assert!(caches.torrent(&torrent_key(scope, 'b'), now).is_none());
    }

    #[test]
    fn uncacheable_url_replaces_nothing_stale() {
        let now = Instant::now();
        let mut caches = DebridValidity::<u8, &str>::default();
        let key = file_key(caches.scope(), "a.mkv");
        caches.insert_url(key.clone(), "old", now, Some(1_000), None);
        // A newer result that expires too soon must not leave the older URL behind.
        caches.insert_url(key.clone(), "new", now, Some(1_000), Some(1_010));
        assert!(caches.url(&key, now).is_none());
        // Unknown-expiry URLs stop being served before their TTL runs out.
        caches.insert_url(key.clone(), "url", now, None, None);
        let late = now + URL_UNKNOWN_EXPIRY_TTL - URL_MIN_REMAINING + Duration::from_secs(1);
        assert!(caches.url(&key, late).is_none());
    }
}
