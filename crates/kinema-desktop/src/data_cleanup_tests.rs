use super::*;
use kinema_core::data_cleanup::{APP_ID, CatalogProblem};
use std::sync::Mutex;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Default)]
struct FakeSecrets {
    found: Vec<Target>,
    refuse: Vec<Target>,
    deleted: Mutex<Vec<Target>>,
}
impl SecretStores for FakeSecrets {
    fn find(&self) -> Vec<Target> {
        self.found.clone()
    }
    fn delete(&self, target: &Target) -> Result<(), crate::data_cleanup::SecretDeleteError> {
        if self.refuse.contains(target) {
            return Err(crate::data_cleanup::SecretDeleteError);
        }
        self.deleted
            .lock()
            .map_err(|_| crate::data_cleanup::SecretDeleteError)?
            .push(target.clone());
        Ok(())
    }
}

fn none() -> Arc<dyn SecretStores> {
    Arc::new(FakeSecrets::default())
}

fn paths(root: &Path) -> AppPaths {
    AppPaths {
        data: root.join("data"),
        config: root.join("config"),
        cache: root.join("cache"),
        logs: root.join("logs"),
    }
}

fn only(current: AppPaths) -> Locations {
    Locations {
        current,
        previous: None,
        legacy: None,
    }
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)
}

fn targets(plan: &CleanupPlan) -> Vec<Target> {
    plan.items().iter().map(|i| i.target.clone()).collect()
}

#[test]
fn a_clean_or_usable_setup_asks_nothing() -> TestResult {
    let root = tempfile::tempdir()?;
    let current = paths(root.path());
    assert!(scan(&only(current.clone()), none()).is_empty());
    fs::create_dir_all(&current.data)?;
    drop(crate::catalog::CatalogService::open(
        &current.data.join("catalog.sqlite3"),
    )?);
    let store = SettingsStore::open(&current)?;
    store.save(&crate::settings::Settings::default())?;
    assert!(scan(&only(current), none()).is_empty());
    Ok(())
}

#[test]
fn unusable_catalogs_are_listed_with_their_problem() -> TestResult {
    let root = tempfile::tempdir()?;
    let current = paths(root.path());
    let catalog = current.data.join("catalog.sqlite3");
    let problem = |plan: &CleanupPlan| plan.items().first().map(|i| i.reason);

    write(&catalog, "this is not a database, just text long enough")?;
    let plan = scan(&only(current.clone()), none());
    assert_eq!(
        problem(&plan),
        Some(Reason::Catalog(CatalogProblem::NotDatabase))
    );
    assert!(plan.loses_personal_records());

    fs::remove_file(&catalog)?;
    let connection = Connection::open(&catalog)?;
    connection.pragma_update(None, "user_version", crate::catalog::SCHEMA_VERSION + 1)?;
    connection.execute_batch("CREATE TABLE titles (id INTEGER)")?;
    let plan = scan(&only(current.clone()), none());
    assert_eq!(problem(&plan), Some(Reason::Catalog(CatalogProblem::Newer)));
    assert_eq!(targets(&plan), [Target::Catalog(catalog.clone())]);

    connection.pragma_update(None, "user_version", 0)?;
    let plan = scan(&only(current), none());
    assert_eq!(
        problem(&plan),
        Some(Reason::Catalog(CatalogProblem::Foreign))
    );
    Ok(())
}

#[test]
fn a_locked_catalog_is_a_failure_to_show_not_a_reason_to_delete() -> TestResult {
    let root = tempfile::tempdir()?;
    let current = paths(root.path());
    let catalog = current.data.join("catalog.sqlite3");
    fs::create_dir_all(&current.data)?;
    let connection = Connection::open(&catalog)?;
    connection.pragma_update(None, "user_version", crate::catalog::SCHEMA_VERSION + 1)?;
    connection.execute_batch("CREATE TABLE titles (id INTEGER); BEGIN EXCLUSIVE;")?;
    assert!(scan(&only(current), none()).is_empty());
    connection.execute_batch("ROLLBACK")?;
    Ok(())
}

#[test]
fn unreadable_settings_are_listed_alone_and_the_catalog_stays() -> TestResult {
    let root = tempfile::tempdir()?;
    let current = paths(root.path());
    fs::create_dir_all(&current.data)?;
    drop(crate::catalog::CatalogService::open(
        &current.data.join("catalog.sqlite3"),
    )?);
    let settings = current.config.join("settings.toml");
    for text in ["not = [toml", "version = 99\n"] {
        write(&settings, text)?;
        let plan = scan(&only(current.clone()), none());
        assert_eq!(targets(&plan), [Target::File(settings.clone())]);
        assert_eq!(plan.items()[0].reason, Reason::Settings);
        assert!(!plan.loses_personal_records());
    }
    delete(
        &scan(&only(current.clone()), none()),
        &FakeSecrets::default(),
    )?;
    assert!(!settings.exists());
    assert!(current.data.join("catalog.sqlite3").exists());
    Ok(())
}

fn legacy(root: &Path) -> LegacyRoots {
    LegacyRoots {
        data: root.join("share/kinema"),
        cache: root.join("cache/kinema"),
        config_home: root.join("config"),
        state_home: root.join("state"),
    }
}

#[test]
fn legacy_app_files_are_found_and_deleted_without_touching_kinema_data() -> TestResult {
    let root = tempfile::tempdir()?;
    let roots = legacy(root.path());
    // Release builds on Linux share these folders with the C++ app.
    let current = AppPaths {
        data: roots.data.clone(),
        config: roots.config_home.join("kinema"),
        cache: roots.cache.clone(),
        logs: roots.state_home.join("kinema/logs"),
    };
    let legacy_files = [
        roots.data.join("kinema.db"),
        roots.data.join("kinema.db-wal"),
        roots.data.join("logs/kinema.log"),
        roots.data.join("logs/kinema.log.1"),
        roots.cache.join("posters/a.jpg"),
        roots.cache.join("torrents/x/y"),
        roots.cache.join("subtitles/Movie.en.srt"),
        roots.cache.join("media/asset-1/payload.bin"),
        roots.config_home.join("kinemarc"),
        roots.state_home.join("kinemastaterc"),
    ];
    let owned_subtitle = roots
        .cache
        .join("subtitles")
        .join(crate::subtitle_cache::file_name(
            1,
            kinema_core::subtitles::SubtitleFormat::Srt,
        ));
    let kept = [
        roots.data.join("logs/notes.txt"),
        roots.data.join("mpv/mpv.conf"),
        roots.cache.join("artwork/a"),
        owned_subtitle,
        roots.cache.join("media/0123/manifest.json"),
        roots.cache.join("media/0123/payload.bin"),
    ];
    for path in legacy_files.iter().chain(&kept) {
        write(path, "x")?;
    }
    fs::create_dir_all(&current.data)?;
    drop(crate::catalog::CatalogService::open(
        &current.data.join("catalog.sqlite3"),
    )?);
    let locations = Locations {
        current: current.clone(),
        previous: None,
        legacy: Some(roots.clone()),
    };
    let plan = scan(&locations, none());
    assert_eq!(plan.groups().len(), 1);
    assert_eq!(plan.groups()[0].0, Reason::LegacyApp);
    assert!(!plan.loses_personal_records());
    delete(&plan, &FakeSecrets::default())?;
    for path in &legacy_files {
        assert!(!path.exists(), "{path:?} should be gone");
    }
    for path in &kept {
        assert!(path.exists(), "{path:?} should stay");
    }
    // A folder that still holds other files stays.
    assert!(roots.data.join("logs").exists());
    assert!(current.data.join("catalog.sqlite3").exists());
    assert!(scan(&locations, none()).is_empty());
    Ok(())
}

#[test]
fn moved_locations_lose_only_what_this_app_wrote() -> TestResult {
    let root = tempfile::tempdir()?;
    // Windows-like: every root moved, each under an old `kinema` folder.
    let previous = AppPaths {
        data: root.path().join("local/kinema/data"),
        config: root.path().join("roaming/kinema/config"),
        cache: root.path().join("local/kinema/cache"),
        logs: root.path().join("local/kinema/cache/logs"),
    };
    let current = paths(&root.path().join("local/TLMTech/Kinema"));
    write(&previous.data.join("catalog.sqlite3"), "")?;
    write(&previous.data.join("catalog.sqlite3-wal"), "")?;
    write(&previous.config.join("settings.toml"), "")?;
    write(&previous.cache.join("artwork/a"), "")?;
    write(&previous.cache.join("media/.lock"), "")?;
    write(&previous.logs.join("kinema.2026-11-01"), "")?;
    let stranger = previous.cache.join("logs/notes.txt");
    write(&stranger, "")?;
    let locations = Locations {
        current,
        previous: Some(previous.clone()),
        legacy: None,
    };
    let plan = scan(&locations, none());
    assert_eq!(plan.groups().len(), 1);
    assert_eq!(plan.groups()[0].0, Reason::EarlierLocation);
    assert!(plan.loses_personal_records());
    delete(&plan, &FakeSecrets::default())?;
    assert!(stranger.exists());
    assert!(!previous.data.exists());
    assert!(!previous.config.exists());
    assert!(!root.path().join("roaming/kinema").exists());
    assert!(!previous.cache.join("artwork").exists());
    assert!(!previous.logs.join("kinema.2026-11-01").exists());
    // `local/kinema` still holds the stranger's folder.
    assert!(root.path().join("local/kinema/cache/logs").exists());
    assert!(scan(&locations, none()).is_empty());
    Ok(())
}

#[test]
fn unmoved_roots_are_never_touched() -> TestResult {
    let root = tempfile::tempdir()?;
    // Linux: only the logs moved, from the cache to XDG_STATE_HOME.
    let current = AppPaths {
        data: root.path().join("share/kinema"),
        config: root.path().join("config/kinema"),
        cache: root.path().join("cache/kinema"),
        logs: root.path().join("state/kinema/logs"),
    };
    let previous = AppPaths {
        logs: current.cache.join("logs"),
        ..current.clone()
    };
    write(&current.cache.join("artwork/a"), "")?;
    write(&previous.logs.join("kinema.2026-11-01"), "")?;
    let locations = Locations {
        current: current.clone(),
        previous: Some(previous.clone()),
        legacy: None,
    };
    let plan = scan(&locations, none());
    assert_eq!(
        targets(&plan),
        [
            Target::File(previous.logs.join("kinema.2026-11-01")),
            Target::EmptyDirectory(previous.logs.clone()),
        ]
    );
    delete(&plan, &FakeSecrets::default())?;
    assert!(!previous.logs.exists());
    assert!(current.cache.join("artwork/a").exists());
    assert!(current.cache.exists());
    Ok(())
}

#[test]
fn credentials_are_listed_and_a_failed_delete_reports_only_what_remains() -> TestResult {
    let root = tempfile::tempdir()?;
    let old = Target::KeyringEntry {
        service: "kinema".into(),
        account: "tmdb".into(),
    };
    let wallet = Target::KWalletFolder(APP_ID.into());
    let secrets = Arc::new(FakeSecrets {
        found: vec![old.clone(), wallet.clone()],
        refuse: vec![wallet.clone()],
        ..FakeSecrets::default()
    });
    let plan = scan(&only(paths(root.path())), secrets.clone());
    assert!(plan.removes_credentials());
    assert_eq!(plan.groups()[0].0, Reason::OldCredentials);
    let failure = delete(&plan, secrets.as_ref());
    assert_eq!(
        failure,
        Err(DeleteFailure {
            failed: vec![wallet]
        })
    );
    assert_eq!(*secrets.deleted.lock().map_err(|_| "poisoned")?, [old]);
    Ok(())
}

#[test]
fn a_hung_keyring_finds_nothing() {
    struct Hung;
    impl SecretStores for Hung {
        fn find(&self) -> Vec<Target> {
            std::thread::sleep(Duration::from_secs(2));
            vec![Target::KWalletFolder(APP_ID.into())]
        }
        fn delete(&self, _: &Target) -> Result<(), crate::data_cleanup::SecretDeleteError> {
            Err(crate::data_cleanup::SecretDeleteError)
        }
    }
    assert!(find_with_timeout(Arc::new(Hung), Duration::from_millis(20)).is_empty());
}

#[cfg(unix)]
#[test]
fn trees_never_follow_symbolic_links() -> TestResult {
    let root = tempfile::tempdir()?;
    let outside = root.path().join("outside/keep");
    write(&outside, "")?;
    let link = root.path().join("cache/kinema/posters");
    fs::create_dir_all(root.path().join("cache/kinema"))?;
    std::os::unix::fs::symlink(root.path().join("outside"), &link)?;
    remove_tree(&link)?;
    assert!(!link.exists());
    assert!(outside.exists());
    Ok(())
}

#[test]
fn old_keyring_accounts_cover_every_account_this_app_stores() {
    for account in ["real-debrid", "all-debrid", "tmdb", "opensubtitles-api-key"] {
        assert!(ACCOUNTS.contains(&account));
    }
    assert_eq!(PREVIOUS_SERVICE, "kinema");
    assert_eq!(crate::credentials::SERVICE, APP_ID);
}
