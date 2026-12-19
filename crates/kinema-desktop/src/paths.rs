//! Path resolution only; callers perform filesystem work on background workers.
use std::{fmt, path::PathBuf};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppPaths {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    pub logs: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PathsError;
impl fmt::Display for PathsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("could not resolve application directories")
    }
}
impl std::error::Error for PathsError {}

/// Folder name on Linux (XDG), and of every release before the 1B layout.
const LINUX_NAME: &str = "kinema";

impl AppPaths {
    /// Debug builds keep everything in `./data/`; release builds use each OS's
    /// own convention, keyed to the app ID (see `docs/architecture/data.md`).
    pub fn resolve() -> Result<Self, PathsError> {
        if cfg!(debug_assertions) {
            let root = std::env::current_dir()
                .map_err(|_| PathsError)?
                .join("data");
            Ok(Self::development(root))
        } else {
            let dirs = directories::BaseDirs::new().ok_or(PathsError)?;
            Ok(Self::native(&dirs))
        }
    }

    /// Downloaded subtitle files (`cache/subtitles`), resolved like `cache/artwork`.
    pub fn subtitle_cache(&self) -> PathBuf {
        self.cache.join("subtitles")
    }

    fn development(root: PathBuf) -> Self {
        Self {
            data: root.clone(),
            config: root.clone(),
            cache: root.clone(),
            logs: root.join("logs"),
        }
    }

    #[cfg(target_os = "windows")]
    fn native(dirs: &directories::BaseDirs) -> Self {
        // Local, not Roaming: settings hold machine-specific player paths and limits.
        let root = dirs.data_local_dir().join("TLMTech").join("Kinema");
        Self {
            data: root.join("data"),
            config: root.join("config"),
            cache: root.join("cache"),
            logs: root.join("logs"),
        }
    }

    #[cfg(target_os = "macos")]
    fn native(dirs: &directories::BaseDirs) -> Self {
        let support = dirs.data_dir().join(kinema_core::data_cleanup::APP_ID);
        Self {
            data: support.clone(),
            config: support,
            cache: dirs.cache_dir().join(kinema_core::data_cleanup::APP_ID),
            logs: dirs.home_dir().join("Library").join("Logs").join("Kinema"),
        }
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    fn native(dirs: &directories::BaseDirs) -> Self {
        // XDG_STATE_HOME is the spec's place for logs; it is always set on Linux.
        let state = dirs
            .state_dir()
            .map_or_else(|| dirs.home_dir().join(".local/state"), PathBuf::from);
        Self {
            data: dirs.data_local_dir().join(LINUX_NAME),
            config: dirs.config_dir().join(LINUX_NAME),
            cache: dirs.cache_dir().join(LINUX_NAME),
            logs: state.join(LINUX_NAME).join("logs"),
        }
    }
}

/// Where release builds before the 1B layout kept their data
/// (`ProjectDirs::from("", "", "kinema")`). Only the startup cleanup reads it.
pub(crate) fn previous_release_paths() -> Option<AppPaths> {
    let dirs = directories::ProjectDirs::from("", "", LINUX_NAME)?;
    let cache = dirs.cache_dir().to_path_buf();
    Some(AppPaths {
        data: dirs.data_local_dir().into(),
        config: dirs.config_dir().into(),
        logs: cache.join("logs"),
        cache,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn development_keeps_all_ordinary_data_together() {
        let root = PathBuf::from("工作 directory").join("data");
        let paths = AppPaths::development(root.clone());
        assert_eq!(paths.data, root);
        assert_eq!(paths.config, paths.data);
        assert_eq!(paths.cache, paths.data);
        assert_eq!(paths.logs, root.join("logs"));
        assert_eq!(paths.subtitle_cache(), root.join("subtitles"));
    }

    #[test]
    fn native_layout_is_keyed_to_the_app_id() -> Result<(), PathsError> {
        let dirs = directories::BaseDirs::new().ok_or(PathsError)?;
        let paths = AppPaths::native(&dirs);
        if cfg!(target_os = "windows") {
            let root = dirs.data_local_dir().join("TLMTech").join("Kinema");
            assert_eq!(paths.config, root.join("config"));
            assert_eq!(paths.logs, root.join("logs"));
        } else if cfg!(target_os = "macos") {
            assert!(
                paths
                    .data
                    .ends_with("Application Support/dev.tlmtech.kinema")
            );
            assert!(paths.cache.ends_with("Caches/dev.tlmtech.kinema"));
            assert!(paths.logs.ends_with("Library/Logs/Kinema"));
        } else {
            assert_eq!(paths.config, dirs.config_dir().join("kinema"));
            assert!(paths.logs.ends_with("kinema/logs"));
            assert_ne!(paths.logs.parent(), Some(paths.cache.as_path()));
        }
        // No location may hold another, so cleaning one never reaches the others.
        for (a, b) in [(&paths.cache, &paths.data), (&paths.cache, &paths.config)] {
            assert!(!a.starts_with(b) && !b.starts_with(a));
        }
        Ok(())
    }
}
