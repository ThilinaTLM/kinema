//! Startup check for data this build cannot use, and its deletion once the
//! user confirms. The decisions are in `kinema_core::data_cleanup`; the rules
//! are in `docs/architecture/data.md#incompatible-data`.
//!
//! Both steps run on a background executor before any store opens. Logs carry
//! categories and counts only, never paths.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::Duration,
};

use kinema_core::data_cleanup::{self as policy, CatalogFacts, CleanupPlan, Item, Reason, Target};
use rusqlite::{Connection, ErrorCode, OpenFlags};

use crate::{
    credentials::{ACCOUNTS, PREVIOUS_SERVICE},
    paths::{AppPaths, PathsError},
    settings::{SettingsError, SettingsStore},
};

/// A keyring that does not answer within this time finds nothing, so a hung
/// Secret Service cannot keep the app from starting.
const SECRET_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const CATALOG_FILE: &str = "catalog.sqlite3";

/// Where the check looks.
#[derive(Clone, Debug)]
pub struct Locations {
    pub current: AppPaths,
    /// Release builds: where earlier releases kept their data.
    pub previous: Option<AppPaths>,
    /// Linux release builds: the folders of the C++ app.
    pub legacy: Option<LegacyRoots>,
}

/// The C++ app's locations (Qt `AppDataLocation`, `CacheLocation`, KConfig).
#[derive(Clone, Debug)]
pub struct LegacyRoots {
    /// `$XDG_DATA_HOME/kinema`
    pub data: PathBuf,
    /// `$XDG_CACHE_HOME/kinema`
    pub cache: PathBuf,
    /// `$XDG_CONFIG_HOME`
    pub config_home: PathBuf,
    /// `$XDG_STATE_HOME`
    pub state_home: PathBuf,
}

impl Locations {
    /// Debug builds check only `./data/` and the keyring; the C++ app and
    /// earlier releases never wrote there.
    pub fn resolve() -> Result<Self, PathsError> {
        let current = AppPaths::resolve()?;
        if cfg!(debug_assertions) {
            return Ok(Self {
                current,
                previous: None,
                legacy: None,
            });
        }
        Ok(Self {
            previous: crate::paths::previous_release_paths(),
            legacy: legacy_roots(),
            current,
        })
    }
}

#[cfg(target_os = "linux")]
fn legacy_roots() -> Option<LegacyRoots> {
    let dirs = directories::BaseDirs::new()?;
    Some(LegacyRoots {
        data: dirs.data_dir().join("kinema"),
        cache: dirs.cache_dir().join("kinema"),
        config_home: dirs.config_dir().to_path_buf(),
        state_home: dirs
            .state_dir()
            .map_or_else(|| dirs.home_dir().join(".local/state"), Path::to_path_buf),
    })
}

#[cfg(not(target_os = "linux"))]
fn legacy_roots() -> Option<LegacyRoots> {
    None
}

/// A keyring entry that could not be deleted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SecretDeleteError;

/// Keyring access, replaceable in tests.
pub trait SecretStores: Send + Sync {
    /// Entries under old service names. A missing or failing store finds nothing.
    fn find(&self) -> Vec<Target>;
    /// Deletes one credential target; already gone counts as deleted.
    fn delete(&self, target: &Target) -> Result<(), SecretDeleteError>;
}

/// What the check found. Empty means start normally.
pub fn scan(locations: &Locations, secrets: Arc<dyn SecretStores>) -> CleanupPlan {
    let started = std::time::Instant::now();
    let mut items = Vec::new();
    if let Some(legacy) = &locations.legacy {
        legacy_items(legacy, &mut items);
    }
    if let Some(previous) = &locations.previous {
        previous_items(previous, &locations.current, &mut items);
    }
    catalog_items(&locations.current, &mut items);
    settings_items(&locations.current, &mut items);
    items.extend(
        find_with_timeout(secrets, SECRET_PROBE_TIMEOUT)
            .into_iter()
            .map(|target| Item::new(Reason::OldCredentials, target)),
    );
    let plan = CleanupPlan::new(items);
    tracing::info!(
        items = plan.items().len(),
        groups = plan.groups().len(),
        personal_records = plan.loses_personal_records(),
        duration_ms = started.elapsed().as_millis() as u64,
        "Startup data check finished"
    );
    plan
}

/// The items that could not be deleted. Everything else is gone.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeleteFailure {
    pub failed: Vec<Target>,
}
impl std::fmt::Display for DeleteFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.failed.len() {
            1 => f.write_str("1 item could not be deleted"),
            n => write!(f, "{n} items could not be deleted"),
        }
    }
}
impl std::error::Error for DeleteFailure {}

/// Deletes every item of the plan, continuing past failures. Housekeeping
/// (empty folders) never fails the run.
pub fn delete(plan: &CleanupPlan, secrets: &dyn SecretStores) -> Result<(), DeleteFailure> {
    let mut failed = Vec::new();
    for item in plan.items() {
        let result = match &item.target {
            Target::File(path) => remove_file(path),
            Target::Tree(path) => remove_tree(path),
            Target::Catalog(path) => policy::catalog_files(path)
                .iter()
                .try_for_each(|file| remove_file(file)),
            Target::EmptyDirectory(path) => {
                let _ = fs::remove_dir(path);
                Ok(())
            }
            credential => secrets
                .delete(credential)
                .map_err(|SecretDeleteError| io::Error::other("credential")),
        };
        if let Err(error) = result {
            tracing::warn!(
                reason = ?item.reason,
                io_kind = ?error.kind(),
                "Startup data cleanup could not delete an item"
            );
            failed.push(item.target.clone());
        }
    }
    tracing::info!(
        items = plan.items().len(),
        failed = failed.len(),
        "Startup data cleanup finished"
    );
    if failed.is_empty() {
        Ok(())
    } else {
        Err(DeleteFailure { failed })
    }
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Removes a directory with its contents, or the link or file at its place.
/// Never follows a symbolic link.
fn remove_tree(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => remove_file(path),
    }
}

fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Names and paths in a directory; an unreadable one has none.
fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    if !is_real_dir(dir) {
        return Vec::new();
    }
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect()
}

fn push_existing(items: &mut Vec<Item>, reason: Reason, target: Target) {
    if target.path().is_some_and(exists) {
        items.push(Item::new(reason, target));
    }
}

fn legacy_items(roots: &LegacyRoots, items: &mut Vec<Item>) {
    let reason = Reason::LegacyApp;
    for file in policy::catalog_files(&roots.data.join("kinema.db")) {
        push_existing(items, reason, Target::File(file));
    }
    let logs = roots.data.join("logs");
    for (name, path) in entries(&logs) {
        if policy::is_legacy_log_name(&name) {
            items.push(Item::new(reason, Target::File(path)));
        }
    }
    push_existing(items, reason, Target::EmptyDirectory(logs));
    // Folders Kinema never creates in the cache it shares with the C++ app.
    for name in ["posters", "app-icons", "torrents", "qmlcache"] {
        push_existing(items, reason, Target::Tree(roots.cache.join(name)));
    }
    for (name, path) in entries(&roots.cache.join("subtitles")) {
        if !crate::subtitle_cache::is_cache_entry(&name) {
            items.push(Item::new(reason, Target::Tree(path)));
        }
    }
    for (_, path) in entries(&roots.cache.join("media")) {
        if is_real_dir(&path)
            && policy::is_legacy_media_entry(
                exists(&path.join("manifest.json")),
                exists(&path.join("payload.bin")) || exists(&path.join("chunks.map")),
            )
        {
            items.push(Item::new(reason, Target::Tree(path)));
        }
    }
    push_existing(
        items,
        reason,
        Target::File(roots.config_home.join("kinemarc")),
    );
    push_existing(
        items,
        reason,
        Target::File(roots.state_home.join("kinemastaterc")),
    );
}

/// Only roots that moved are touched, and inside them only what this app
/// writes; unknown files and folders stay.
fn previous_items(previous: &AppPaths, current: &AppPaths, items: &mut Vec<Item>) {
    let reason = Reason::EarlierLocation;
    let currents = [
        &current.data,
        &current.config,
        &current.cache,
        &current.logs,
    ];
    let moved = |root: &PathBuf| !currents.contains(&root);
    let mut roots = Vec::new();
    if moved(&previous.data) {
        let catalog = previous.data.join(CATALOG_FILE);
        if policy::catalog_files(&catalog).iter().any(|f| exists(f)) {
            items.push(Item::new(reason, Target::Catalog(catalog)));
        }
        roots.push(&previous.data);
    }
    if moved(&previous.config) {
        push_existing(
            items,
            reason,
            Target::File(SettingsStore::existing(previous).path().to_path_buf()),
        );
        roots.push(&previous.config);
    }
    if moved(&previous.cache) {
        for name in ["artwork", "subtitles", "media"] {
            push_existing(items, reason, Target::Tree(previous.cache.join(name)));
        }
        roots.push(&previous.cache);
    }
    if moved(&previous.logs) {
        for (name, path) in entries(&previous.logs) {
            if policy::is_daily_log_name(&name) {
                items.push(Item::new(reason, Target::File(path)));
            }
        }
        roots.push(&previous.logs);
    }
    for root in roots {
        push_existing(items, reason, Target::EmptyDirectory(root.clone()));
        // The old per-app folder above `data`/`config`/`cache` on Windows.
        if let Some(parent) = root.parent()
            && parent.file_name().is_some_and(|name| name == "kinema")
            && !currents.iter().any(|c| c.as_path() == parent)
        {
            push_existing(items, reason, Target::EmptyDirectory(parent.into()));
        }
    }
}

fn catalog_items(current: &AppPaths, items: &mut Vec<Item>) {
    let path = current.data.join(CATALOG_FILE);
    if !exists(&path) {
        return;
    }
    let problem = catalog_facts(&path)
        .and_then(|facts| policy::catalog_problem(facts, crate::catalog::SCHEMA_VERSION));
    if let Some(problem) = problem {
        items.push(Item::new(Reason::Catalog(problem), Target::Catalog(path)));
    }
}

/// A read-only look. Busy, locked, unreadable or damaged files give `None`:
/// they are failures to show, never reasons to delete.
fn catalog_facts(path: &Path) -> Option<CatalogFacts> {
    let unknown = |error: rusqlite::Error| {
        if error.sqlite_error_code() == Some(ErrorCode::NotADatabase) {
            Some(CatalogFacts::NotDatabase)
        } else {
            tracing::warn!(
                code = ?error.sqlite_error_code(),
                "Startup data check could not read the catalog"
            );
            None
        }
    };
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = match Connection::open_with_flags(path, flags) {
        Ok(connection) => connection,
        Err(error) => return unknown(error),
    };
    let read = || -> rusqlite::Result<CatalogFacts> {
        connection.busy_timeout(Duration::from_millis(500))?;
        let application_id = connection.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let user_version = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let objects: i64 = connection.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
            [],
            |row| row.get(0),
        )?;
        Ok(CatalogFacts::Database {
            application_id,
            user_version,
            has_objects: objects != 0,
        })
    };
    read().map_or_else(unknown, Some)
}

fn settings_items(current: &AppPaths, items: &mut Vec<Item>) {
    let store = SettingsStore::existing(current);
    if !exists(store.path()) {
        return;
    }
    match store.load() {
        Ok(_) | Err(SettingsError::Io | SettingsError::DurabilityUncertain) => {}
        Err(
            SettingsError::Invalid
            | SettingsError::UnsupportedVersion
            | SettingsError::InvalidLimit
            | SettingsError::InvalidPlayer,
        ) => items.push(Item::new(
            Reason::Settings,
            Target::File(store.path().to_path_buf()),
        )),
    }
}

fn find_with_timeout(secrets: Arc<dyn SecretStores>, timeout: Duration) -> Vec<Target> {
    let (sender, receiver) = mpsc::channel();
    // A hung keyring keeps only this thread; it ends when the call returns.
    let spawned = std::thread::Builder::new()
        .name("kinema-keyring-check".into())
        .spawn(move || {
            let _ = sender.send(secrets.find());
        });
    if spawned.is_err() {
        return Vec::new();
    }
    receiver.recv_timeout(timeout).unwrap_or_else(|_| {
        tracing::warn!(
            category = "keyring_timeout",
            "Startup data check skipped the keyring"
        );
        Vec::new()
    })
}

/// The OS secure storage, plus the C++ app's KWallet and libsecret entries on Linux.
pub struct OsSecrets;

impl SecretStores for OsSecrets {
    fn find(&self) -> Vec<Target> {
        let mut found = Vec::new();
        for account in ACCOUNTS {
            let present = keyring::Entry::new(PREVIOUS_SERVICE, account)
                .and_then(|entry| entry.inner.get_attributes());
            match present {
                Ok(_) | Err(keyring::Error::Ambiguous(_)) => found.push(Target::KeyringEntry {
                    service: PREVIOUS_SERVICE.into(),
                    account: account.into(),
                }),
                Err(keyring::Error::NoEntry) => {}
                Err(_) => tracing::debug!(
                    category = "keyring_probe",
                    "Startup data check could not read the keyring"
                ),
            }
        }
        #[cfg(target_os = "linux")]
        found.extend(legacy_secrets::find());
        found
    }

    fn delete(&self, target: &Target) -> Result<(), SecretDeleteError> {
        match target {
            Target::KeyringEntry { service, account } => {
                let entry = keyring::Entry::new(service, account).map_err(|_| SecretDeleteError)?;
                match entry.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                    Err(keyring::Error::Ambiguous(entries)) => entries
                        .iter()
                        .try_for_each(|entry| entry.delete_credential())
                        .map_err(|_| SecretDeleteError),
                    Err(_) => Err(SecretDeleteError),
                }
            }
            #[cfg(target_os = "linux")]
            Target::SecretServiceItems(attributes) => legacy_secrets::delete_items(attributes),
            #[cfg(target_os = "linux")]
            Target::KWalletFolder(folder) => legacy_secrets::delete_kwallet_folder(folder),
            _ => Err(SecretDeleteError),
        }
    }
}

/// The C++ app stored tokens with QtKeychain under the app ID: a KWallet
/// folder on Plasma, otherwise libsecret items with QtKeychain's schema.
/// Neither is visible to keyring-rs. Services that are not running are never
/// started.
#[cfg(target_os = "linux")]
mod legacy_secrets {
    use std::collections::HashMap;

    use super::SecretDeleteError;
    use kinema_core::data_cleanup::{APP_ID, Target};
    use zbus::blocking::{Connection, Proxy, fdo::DBusProxy};
    use zbus::zvariant::OwnedObjectPath;

    const KWALLET: [(&str, &str); 2] = [
        ("org.kde.kwalletd6", "/modules/kwalletd6"),
        ("org.kde.kwalletd5", "/modules/kwalletd5"),
    ];
    const SECRETS: &str = "org.freedesktop.secrets";
    /// The name KWallet shows in its access prompt.
    const KWALLET_CLIENT: &str = "Kinema";

    fn qt_items() -> Vec<(String, String)> {
        vec![
            ("xdg:schema".into(), "org.qt.keychain".into()),
            ("server".into(), APP_ID.into()),
        ]
    }

    fn running(connection: &Connection, name: &str) -> bool {
        let Ok(bus) = DBusProxy::new(connection) else {
            return false;
        };
        zbus::names::BusName::try_from(name)
            .ok()
            .and_then(|name| bus.name_has_owner(name).ok())
            .unwrap_or(false)
    }

    fn kwallet(connection: &Connection) -> Option<Proxy<'static>> {
        let (name, path) = KWALLET
            .into_iter()
            .find(|(name, _)| running(connection, name))?;
        Proxy::new(connection, name, path, "org.kde.KWallet").ok()
    }

    pub(super) fn find() -> Vec<Target> {
        let Ok(connection) = Connection::session() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        // Reads the folder list without opening the wallet, so no prompt.
        let folder = kwallet(&connection).and_then(|proxy| {
            let wallet: String = proxy.call("networkWallet", &()).ok()?;
            proxy
                .call::<_, _, bool>("folderDoesNotExist", &(wallet.as_str(), APP_ID))
                .ok()
        });
        if folder == Some(false) {
            found.push(Target::KWalletFolder(APP_ID.into()));
        }
        // SearchItems lists locked items too, without unlocking them.
        if running(&connection, SECRETS) {
            let attributes = qt_items();
            let spec: HashMap<&str, &str> = attributes
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let matches = Proxy::new(
                &connection,
                SECRETS,
                "/org/freedesktop/secrets",
                "org.freedesktop.Secret.Service",
            )
            .and_then(|proxy| {
                proxy.call::<_, _, (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>)>(
                    "SearchItems",
                    &spec,
                )
            });
            if matches.is_ok_and(|(unlocked, locked)| !unlocked.is_empty() || !locked.is_empty()) {
                found.push(Target::SecretServiceItems(attributes));
            }
        }
        found
    }

    /// May ask to unlock the keyring; the user is in the cleanup dialog.
    pub(super) fn delete_items(attributes: &[(String, String)]) -> Result<(), SecretDeleteError> {
        if keyring::Entry::store_status().is_err() {
            return Err(SecretDeleteError);
        }
        let spec: HashMap<&str, &str> = attributes
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        keyring_core::Entry::search(&spec)
            .map_err(|_| SecretDeleteError)?
            .iter()
            .try_for_each(|entry| match entry.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
                Err(_) => Err(SecretDeleteError),
            })
    }

    /// May show KWallet's password prompt; the user is in the cleanup dialog.
    pub(super) fn delete_kwallet_folder(folder: &str) -> Result<(), SecretDeleteError> {
        let connection = Connection::session().map_err(|_| SecretDeleteError)?;
        // KWallet stopped since the check: nothing left that Kinema can reach.
        let Some(proxy) = kwallet(&connection) else {
            return Ok(());
        };
        let wallet: String = proxy
            .call("networkWallet", &())
            .map_err(|_| SecretDeleteError)?;
        let handle: i32 = proxy
            .call("open", &(wallet.as_str(), 0_i64, KWALLET_CLIENT))
            .map_err(|_| SecretDeleteError)?;
        if handle < 0 {
            return Err(SecretDeleteError);
        }
        let removed = proxy.call::<_, _, bool>("removeFolder", &(handle, folder, KWALLET_CLIENT));
        let _ = proxy.call::<_, _, i32>("close", &(handle, false, KWALLET_CLIENT));
        let gone = proxy
            .call::<_, _, bool>("folderDoesNotExist", &(wallet.as_str(), folder))
            .unwrap_or(false);
        if removed.unwrap_or(false) || gone {
            Ok(())
        } else {
            Err(SecretDeleteError)
        }
    }
}

#[cfg(test)]
#[path = "data_cleanup_tests.rs"]
mod tests;
