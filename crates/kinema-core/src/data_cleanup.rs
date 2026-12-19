//! Startup check for data that Kinema cannot use: files of the legacy C++ app,
//! data that earlier versions left at older locations, a catalog or settings
//! file this build cannot open, and keyring entries under old service names.
//!
//! Kinema never migrates such data. It lists it and deletes it only after the
//! user confirms. Each item needs positive evidence; an I/O error, a locked
//! database or a refused permission is never a reason to delete anything.
//! Probing the filesystem, SQLite and the keyring happens in the desktop
//! crate; this module holds the types and the pure decisions.
use std::path::{Path, PathBuf};

/// The application ID: desktop file, AppStream, bundle ID and keyring service.
pub const APP_ID: &str = "dev.tlmtech.kinema";

/// `PRAGMA application_id` of every catalog this build writes ("KNMA").
pub const CATALOG_APPLICATION_ID: i32 = 0x4B4E_4D41;

/// Why an item is on the cleanup list, in the order the prompt shows groups.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Reason {
    /// Files of the old C++/Qt Kinema app (Linux only).
    LegacyApp,
    /// Data an earlier version of this app stored at a location it no longer uses.
    EarlierLocation,
    /// A catalog this build cannot open.
    Catalog(CatalogProblem),
    /// A settings file this build cannot read.
    Settings,
    /// Keyring entries under a service name this build no longer uses.
    OldCredentials,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum CatalogProblem {
    /// The file is not an SQLite database.
    NotDatabase,
    /// An SQLite database that another program made.
    Foreign,
    /// A catalog from a newer Kinema version.
    Newer,
}

/// Something to delete.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum Target {
    /// One file.
    File(PathBuf),
    /// A directory that belongs entirely to the app that made it, with its contents.
    Tree(PathBuf),
    /// Removed after the other items only if it is then empty. Never a reason
    /// to prompt and never listed on its own.
    EmptyDirectory(PathBuf),
    /// A catalog and its SQLite sidecar files. It holds personal records.
    Catalog(PathBuf),
    /// A keyring entry (service, account) in the OS secure storage.
    KeyringEntry { service: String, account: String },
    /// Secret Service items that match all these attributes.
    SecretServiceItems(Vec<(String, String)>),
    /// A folder in the user's KWallet network wallet.
    KWalletFolder(String),
}

impl Target {
    /// The path shown to the user, for filesystem targets.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::File(path)
            | Self::Tree(path)
            | Self::EmptyDirectory(path)
            | Self::Catalog(path) => Some(path),
            Self::KeyringEntry { .. } | Self::SecretServiceItems(_) | Self::KWalletFolder(_) => {
                None
            }
        }
    }

    fn is_housekeeping(&self) -> bool {
        matches!(self, Self::EmptyDirectory(_))
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Item {
    pub reason: Reason,
    pub target: Target,
}

impl Item {
    pub fn new(reason: Reason, target: Target) -> Self {
        Self { reason, target }
    }
}

/// The items to delete, in deletion order: grouped by reason, each target
/// once, and empty-directory housekeeping last, deepest first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CleanupPlan {
    items: Vec<Item>,
}

impl CleanupPlan {
    pub fn new(items: impl IntoIterator<Item = Item>) -> Self {
        let mut unique: Vec<Item> = Vec::new();
        for item in items {
            if !unique.iter().any(|seen| seen.target == item.target) {
                unique.push(item);
            }
        }
        if unique.iter().all(|item| item.target.is_housekeeping()) {
            return Self::default();
        }
        unique.sort_by(|a, b| {
            let depth = |item: &Item| item.target.path().map_or(0, |p| p.components().count());
            a.target
                .is_housekeeping()
                .cmp(&b.target.is_housekeeping())
                .then_with(|| {
                    if a.target.is_housekeeping() {
                        depth(b).cmp(&depth(a))
                    } else {
                        a.reason.cmp(&b.reason)
                    }
                })
        });
        Self { items: unique }
    }

    /// Nothing to ask about.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Every item, in deletion order.
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// The items the user sees, grouped by reason in display order.
    pub fn groups(&self) -> Vec<(Reason, Vec<&Target>)> {
        let mut groups: Vec<(Reason, Vec<&Target>)> = Vec::new();
        for item in self.items.iter().filter(|i| !i.target.is_housekeeping()) {
            match groups.last_mut() {
                Some((reason, targets)) if *reason == item.reason => targets.push(&item.target),
                _ => groups.push((item.reason, vec![&item.target])),
            }
        }
        groups
    }

    /// Deleting the plan deletes a catalog, and with it the Library, watch
    /// history and resume progress.
    pub fn loses_personal_records(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.target, Target::Catalog(_)))
    }

    /// Deleting the plan removes saved tokens or sign-ins.
    pub fn removes_credentials(&self) -> bool {
        self.items.iter().any(|item| {
            matches!(
                item.target,
                Target::KeyringEntry { .. }
                    | Target::SecretServiceItems(_)
                    | Target::KWalletFolder(_)
            )
        })
    }
}

/// What a read-only look at a catalog file found.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogFacts {
    /// SQLite refused the file as not a database.
    NotDatabase,
    Database {
        application_id: i32,
        user_version: i64,
        /// Any table, index, view or trigger outside SQLite's own.
        has_objects: bool,
    },
}

/// The problem that makes a catalog unusable, if any. `None` for a catalog
/// this build opens or migrates, and for an empty new file.
pub fn catalog_problem(facts: CatalogFacts, supported_version: i64) -> Option<CatalogProblem> {
    let CatalogFacts::Database {
        application_id,
        user_version,
        has_objects,
    } = facts
    else {
        return Some(CatalogProblem::NotDatabase);
    };
    if application_id != 0 && application_id != CATALOG_APPLICATION_ID {
        return Some(CatalogProblem::Foreign);
    }
    if user_version > supported_version {
        return Some(CatalogProblem::Newer);
    }
    // Kinema always writes a positive version with its first table.
    if user_version < 0 || (user_version == 0 && has_objects) {
        return Some(CatalogProblem::Foreign);
    }
    None
}

/// The catalog path and the sidecar files SQLite may keep next to it.
pub fn catalog_files(catalog: &Path) -> Vec<PathBuf> {
    let mut files = vec![catalog.to_path_buf()];
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut name = catalog.as_os_str().to_owned();
        name.push(suffix);
        files.push(PathBuf::from(name));
    }
    files
}

/// File prefix of this app's daily logs (`kinema.YYYY-MM-DD`).
pub const LOG_PREFIX: &str = "kinema";

/// A daily log file this app writes: `kinema.YYYY-MM-DD`.
pub fn is_daily_log_name(name: &str) -> bool {
    let Some(date) = name
        .strip_prefix(LOG_PREFIX)
        .and_then(|rest| rest.strip_prefix('.'))
    else {
        return false;
    };
    let bytes = date.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        })
}

/// A log file of the C++ app: `kinema.log` and its rotations (`kinema.log.1`, …).
pub fn is_legacy_log_name(name: &str) -> bool {
    name == "kinema.log"
        || name
            .strip_prefix("kinema.log.")
            .is_some_and(|rest| !rest.is_empty())
}

/// What the C++ app left in a cache folder that Kinema shares with it.
/// Kinema's media entries always have a `manifest.json`; the C++ app wrote
/// `payload.bin` and `chunks.map` instead.
pub fn is_legacy_media_entry(has_manifest: bool, has_legacy_payload: bool) -> bool {
    has_legacy_payload && !has_manifest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> Target {
        Target::File(PathBuf::from(path))
    }

    #[test]
    fn plan_groups_by_reason_once_per_target_with_housekeeping_last() {
        let plan = CleanupPlan::new([
            Item::new(Reason::OldCredentials, Target::KWalletFolder(APP_ID.into())),
            Item::new(
                Reason::LegacyApp,
                Target::EmptyDirectory("/s/kinema".into()),
            ),
            Item::new(
                Reason::LegacyApp,
                Target::EmptyDirectory("/s/kinema/logs".into()),
            ),
            Item::new(Reason::LegacyApp, file("/s/kinema/kinema.db")),
            Item::new(Reason::Settings, file("/c/settings.toml")),
            Item::new(Reason::LegacyApp, file("/s/kinema/kinema.db")),
            Item::new(Reason::LegacyApp, Target::Tree("/c/posters".into())),
        ]);
        let reasons: Vec<_> = plan.groups().iter().map(|(r, t)| (*r, t.len())).collect();
        assert_eq!(
            reasons,
            [
                (Reason::LegacyApp, 2),
                (Reason::Settings, 1),
                (Reason::OldCredentials, 1)
            ]
        );
        let last: Vec<_> = plan.items()[4..].iter().map(|i| i.target.clone()).collect();
        assert_eq!(
            last,
            [
                Target::EmptyDirectory("/s/kinema/logs".into()),
                Target::EmptyDirectory("/s/kinema".into())
            ]
        );
        assert!(plan.removes_credentials());
        assert!(!plan.loses_personal_records());
    }

    #[test]
    fn housekeeping_alone_is_nothing_to_ask_about() {
        let plan = CleanupPlan::new([Item::new(
            Reason::EarlierLocation,
            Target::EmptyDirectory("/old".into()),
        )]);
        assert!(plan.is_empty());
        assert!(plan.groups().is_empty());
        assert!(CleanupPlan::new([]).is_empty());
    }

    #[test]
    fn a_catalog_on_the_list_loses_personal_records() {
        let plan = CleanupPlan::new([Item::new(
            Reason::Catalog(CatalogProblem::Newer),
            Target::Catalog("/d/catalog.sqlite3".into()),
        )]);
        assert!(plan.loses_personal_records());
        assert!(!plan.removes_credentials());
    }

    #[test]
    fn usable_catalogs_and_new_files_have_no_problem() {
        let db = |application_id, user_version, has_objects| CatalogFacts::Database {
            application_id,
            user_version,
            has_objects,
        };
        // Empty new file, current and older versions with or without the marker.
        assert_eq!(catalog_problem(db(0, 0, false), 9), None);
        assert_eq!(catalog_problem(db(0, 1, true), 9), None);
        assert_eq!(
            catalog_problem(db(CATALOG_APPLICATION_ID, 9, true), 9),
            None
        );
    }

    #[test]
    fn foreign_newer_and_non_databases_are_problems() {
        let db = |application_id, user_version, has_objects| CatalogFacts::Database {
            application_id,
            user_version,
            has_objects,
        };
        assert_eq!(
            catalog_problem(CatalogFacts::NotDatabase, 9),
            Some(CatalogProblem::NotDatabase)
        );
        assert_eq!(
            catalog_problem(db(7, 9, true), 9),
            Some(CatalogProblem::Foreign)
        );
        assert_eq!(
            catalog_problem(db(0, 0, true), 9),
            Some(CatalogProblem::Foreign)
        );
        assert_eq!(
            catalog_problem(db(0, -1, true), 9),
            Some(CatalogProblem::Foreign)
        );
        assert_eq!(
            catalog_problem(db(0, 10, true), 9),
            Some(CatalogProblem::Newer)
        );
        // A foreign marker wins over a version that looks like ours.
        assert_eq!(
            catalog_problem(db(1, 10, true), 9),
            Some(CatalogProblem::Foreign)
        );
    }

    #[test]
    fn catalog_files_include_every_sqlite_sidecar() {
        let files = catalog_files(Path::new("/d/catalog.sqlite3"));
        let names: Vec<_> = files.iter().map(|p| p.display().to_string()).collect();
        assert_eq!(
            names,
            [
                "/d/catalog.sqlite3",
                "/d/catalog.sqlite3-wal",
                "/d/catalog.sqlite3-shm",
                "/d/catalog.sqlite3-journal"
            ]
        );
    }

    #[test]
    fn log_names_tell_the_two_apps_apart() {
        assert!(is_daily_log_name("kinema.2026-10-26"));
        assert!(!is_daily_log_name("kinema.2026-10-2"));
        assert!(!is_daily_log_name("kinema.log"));
        assert!(!is_daily_log_name("other.2026-10-26"));
        assert!(is_legacy_log_name("kinema.log"));
        assert!(is_legacy_log_name("kinema.log.1"));
        assert!(!is_legacy_log_name("kinema.log."));
        assert!(!is_legacy_log_name("kinema.2026-10-26"));
        assert!(!is_legacy_log_name("notes.log"));
    }

    #[test]
    fn only_manifestless_legacy_payloads_are_legacy_media() {
        assert!(is_legacy_media_entry(false, true));
        assert!(!is_legacy_media_entry(true, true));
        assert!(!is_legacy_media_entry(true, false));
        assert!(!is_legacy_media_entry(false, false));
    }
}
