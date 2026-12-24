//! Blocking process discovery/spawn. Invoke only from an owned background worker.
mod reveal;
pub use reveal::reveal_file;
use std::{
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
    process::{Child, Command},
};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum PlayerChoice {
    #[default]
    Embedded,
    Mpv,
    Vlc,
    Custom(PathBuf),
}

impl PlayerChoice {
    pub fn is_managed(&self) -> bool {
        matches!(self, Self::Embedded)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerError {
    InvalidUrl,
    EmbeddedRequiresWindow,
    InvalidExecutable,
    NotFound,
    SpawnFailed,
}
impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmbeddedRequiresWindow => "embedded playback requires a managed player window",
            Self::InvalidUrl => "playback requires a loopback HTTP URL",
            Self::InvalidExecutable => "custom player must be an absolute native executable path",
            Self::NotFound => "external player was not found",
            Self::SpawnFailed => "external player could not be started",
        })
    }
}
impl std::error::Error for PlayerError {}

/// External players an explicit "Open in external player" tries, in order
/// ([`kinema_core::external_handoff::handoff_players`]). Pure: no discovery.
pub fn handoff_choices(configured: &PlayerChoice) -> Vec<PlayerChoice> {
    use kinema_core::external_handoff::{ExternalPlayer, PlayerPreference, handoff_players};
    let preference = match configured {
        PlayerChoice::Embedded => PlayerPreference::Embedded,
        PlayerChoice::Mpv => PlayerPreference::Mpv,
        PlayerChoice::Vlc => PlayerPreference::Vlc,
        PlayerChoice::Custom(_) => PlayerPreference::Custom,
    };
    handoff_players(preference)
        .iter()
        .map(|player| match player {
            ExternalPlayer::Mpv => PlayerChoice::Mpv,
            ExternalPlayer::Vlc => PlayerChoice::Vlc,
            ExternalPlayer::Custom => configured.clone(),
        })
        .collect()
}

/// How a failed handoff launch ends: `None` means "this player is not
/// available, try the next one"; anything else stops the handoff.
pub fn handoff_error(error: PlayerError) -> Option<kinema_core::external_handoff::HandoffError> {
    use kinema_core::external_handoff::HandoffError;
    match error {
        PlayerError::NotFound | PlayerError::InvalidExecutable => None,
        PlayerError::InvalidUrl
        | PlayerError::SpawnFailed
        | PlayerError::EmbeddedRequiresWindow => Some(HandoffError::Failed),
    }
}

pub fn validate_choice(choice: &PlayerChoice) -> Result<(), PlayerError> {
    if let PlayerChoice::Custom(path) = choice
        && !acceptable_executable_path(path, cfg!(windows))
    {
        return Err(PlayerError::InvalidExecutable);
    }
    Ok(())
}

/// Path-shape rule shared by custom paths and discovery candidates: absolute,
/// named, no NUL, and a native executable extension on Windows. Pure; no I/O.
fn acceptable_executable_path(path: &Path, windows: bool) -> bool {
    path.is_absolute()
        && path.file_name().is_some()
        && !path.as_os_str().to_string_lossy().contains('\0')
        && native_executable_extension(path, windows)
}

// Pure platform policy so Windows script rejection is tested on every host.
fn native_executable_extension(path: &Path, windows: bool) -> bool {
    !windows
        || path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("exe") || extension.eq_ignore_ascii_case("com")
            })
}

fn arguments(local_url: &str) -> Result<Vec<OsString>, PlayerError> {
    // WHATWG parsing strips some raw controls. Reject these before parsing, plus
    // encoded controls that could be decoded differently by a native player.
    if local_url.bytes().any(|byte| byte.is_ascii_control()) || encoded_control(local_url) {
        return Err(PlayerError::InvalidUrl);
    }
    let url = url::Url::parse(local_url).map_err(|_| PlayerError::InvalidUrl)?;
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        // Do not resolve hostnames, including localhost: DNS must not redirect playback.
        _ => false,
    };
    if url.scheme() != "http"
        || !loopback
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(PlayerError::InvalidUrl);
    }
    Ok(vec![OsString::from("--"), OsString::from(url.as_str())])
}

fn encoded_control(value: &str) -> bool {
    value.as_bytes().windows(3).any(|bytes| {
        if bytes[0] != b'%' {
            return false;
        }
        let hex = |byte: u8| (byte as char).to_digit(16);
        match (hex(bytes[1]), hex(bytes[2])) {
            (Some(high), Some(low)) => ((high * 16 + low) as u8).is_ascii_control(),
            _ => false,
        }
    })
}

pub fn launch(choice: &PlayerChoice, local_url: &str) -> Result<Child, PlayerError> {
    let _span = tracing::info_span!(
        "player",
        operation = "launch",
        player = match choice {
            PlayerChoice::Embedded => "embedded",
            PlayerChoice::Mpv => "mpv",
            PlayerChoice::Vlc => "vlc",
            PlayerChoice::Custom(_) => "custom",
        }
    )
    .entered();
    let started = std::time::Instant::now();
    let result = (|| {
        validate_choice(choice)?;
        let args = arguments(local_url)?;
        let executable = discover(choice)?;
        command(&executable, args).spawn().map_err(|error| {
            tracing::warn!(io_kind = ?error.kind(), "Player spawn failed");
            PlayerError::SpawnFailed
        })
    })();
    match &result {
        Ok(_) => tracing::info!(
            duration_ms = started.elapsed().as_millis() as u64,
            "Player launched"
        ),
        Err(category) => {
            tracing::warn!(
                ?category,
                duration_ms = started.elapsed().as_millis() as u64,
                "player operation failed"
            );
        }
    }
    result
}

fn command(executable: &Path, args: Vec<OsString>) -> Command {
    let mut command = Command::new(executable);
    command.args(args);
    command
}

fn discover(choice: &PlayerChoice) -> Result<PathBuf, PlayerError> {
    match choice {
        PlayerChoice::Embedded => Err(PlayerError::EmbeddedRequiresWindow),
        PlayerChoice::Custom(path) if executable(path) => Ok(path.clone()),
        PlayerChoice::Custom(_) => Err(PlayerError::NotFound),
        PlayerChoice::Mpv => discover_external(ExternalPlayer::Mpv)
            .map(|found| found.path)
            .ok_or(PlayerError::NotFound),
        PlayerChoice::Vlc => discover_external(ExternalPlayer::Vlc)
            .map(|found| found.path)
            .ok_or(PlayerError::NotFound),
    }
}

/// A supported external player that Kinema can look up by name.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ExternalPlayer {
    Mpv,
    Vlc,
}
impl ExternalPlayer {
    pub const ALL: [Self; 2] = [Self::Mpv, Self::Vlc];
    pub fn label(self) -> &'static str {
        match self {
            Self::Mpv => "MPV",
            Self::Vlc => "VLC",
        }
    }
    /// The named choice that launches this player through discovery.
    pub fn choice(self) -> PlayerChoice {
        match self {
            Self::Mpv => PlayerChoice::Mpv,
            Self::Vlc => PlayerChoice::Vlc,
        }
    }
    fn filename(self, windows: bool) -> &'static str {
        match (self, windows) {
            (Self::Mpv, false) => "mpv",
            (Self::Mpv, true) => "mpv.exe",
            (Self::Vlc, false) => "vlc",
            (Self::Vlc, true) => "vlc.exe",
        }
    }
}

/// Where a discovered executable came from, in lookup order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoverySource {
    Path,
    Registry,
    StandardLocation,
}
impl DiscoverySource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Path => "PATH",
            Self::Registry => "Windows App Paths",
            Self::StandardLocation => "standard location",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Discovered {
    pub path: PathBuf,
    pub source: DiscoverySource,
}

/// One discovery pass for every supported external player.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PlayerDiscovery {
    pub mpv: Option<Discovered>,
    pub vlc: Option<Discovered>,
}
impl PlayerDiscovery {
    pub fn get(&self, player: ExternalPlayer) -> Option<&Discovered> {
        match player {
            ExternalPlayer::Mpv => self.mpv.as_ref(),
            ExternalPlayer::Vlc => self.vlc.as_ref(),
        }
    }
}

/// Blocking: reads the environment, the Windows registry and file metadata.
/// Never executes a candidate. Run only on a background executor or worker.
pub fn discover_all() -> PlayerDiscovery {
    let discovery = PlayerDiscovery {
        mpv: discover_external(ExternalPlayer::Mpv),
        vlc: discover_external(ExternalPlayer::Vlc),
    };
    // Counts only: discovered paths can contain user names.
    tracing::debug!(
        mpv = discovery.mpv.is_some(),
        vlc = discovery.vlc.is_some(),
        "External player discovery finished"
    );
    discovery
}

/// Blocking lookup shared by launch and Settings, so both see the same result.
pub fn discover_external(player: ExternalPlayer) -> Option<Discovered> {
    let windows = cfg!(windows);
    let mut fallbacks = Vec::new();
    if cfg!(target_os = "macos") {
        let base_dirs = directories::BaseDirs::new();
        fallbacks.extend(macos_candidates(
            player,
            base_dirs.as_ref().map(|dirs| dirs.home_dir()),
        ));
    }
    if windows {
        let roots = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from);
        fallbacks.extend(windows_candidates(player, roots));
    }
    let path_var = std::env::var_os("PATH");
    let candidates = ordered_candidates(
        player,
        path_var.as_deref(),
        registry_candidates(player),
        fallbacks,
        windows,
    );
    first_executable(candidates, executable)
}

// Pure discovery-order policy: absolute PATH entries, then registry App Paths,
// then fixed install locations. Relative entries (including "" and ".", which
// mean the current directory), non-native extensions and duplicates are dropped
// before any filesystem probe.
fn ordered_candidates(
    player: ExternalPlayer,
    path_var: Option<&std::ffi::OsStr>,
    registry: Vec<PathBuf>,
    fallbacks: Vec<PathBuf>,
    windows: bool,
) -> Vec<Discovered> {
    let filename = player.filename(windows);
    let from_path = path_var
        .into_iter()
        .flat_map(std::env::split_paths)
        .filter(|dir| dir.is_absolute())
        .map(|dir| (dir.join(filename), DiscoverySource::Path));
    let from_registry = registry
        .into_iter()
        .map(|path| (path, DiscoverySource::Registry));
    let from_fallbacks = fallbacks
        .into_iter()
        .map(|path| (path, DiscoverySource::StandardLocation));
    let mut ordered: Vec<Discovered> = Vec::new();
    for (path, source) in from_path.chain(from_registry).chain(from_fallbacks) {
        if acceptable_executable_path(&path, windows)
            && !ordered.iter().any(|existing| existing.path == path)
        {
            ordered.push(Discovered { path, source });
        }
    }
    ordered
}

fn first_executable(
    candidates: Vec<Discovered>,
    probe: impl Fn(&Path) -> bool,
) -> Option<Discovered> {
    candidates
        .into_iter()
        .find(|candidate| probe(&candidate.path))
}

// Pure parse of an App Paths default value: optional surrounding quotes, no
// environment expansion (values with `%` are skipped rather than expanded).
// Absolute/extension checks happen in `ordered_candidates`.
#[cfg_attr(not(windows), allow(dead_code))]
fn app_path_value(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(trimmed);
    if unquoted.is_empty() || unquoted.contains(['%', '"', '\0']) {
        return None;
    }
    Some(PathBuf::from(unquoted))
}

/// Windows App Paths (per-user, then machine). Compile-checked only; native
/// Windows behavior is unqualified.
#[cfg(windows)]
fn registry_candidates(player: ExternalPlayer) -> Vec<PathBuf> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ},
    };
    let subkey = format!(
        "Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{}",
        player.filename(true)
    );
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .filter_map(|hive| {
            RegKey::predef(hive)
                .open_subkey_with_flags(&subkey, KEY_READ)
                .ok()
        })
        .filter_map(|key| key.get_value::<String, _>("").ok())
        .filter_map(|raw| app_path_value(&raw))
        .collect()
}

#[cfg(not(windows))]
fn registry_candidates(_player: ExternalPlayer) -> Vec<PathBuf> {
    Vec::new()
}

// Pure fallback policies: no environment reads or filesystem probes. PATH is
// searched first by discover; never turn relative roots into launch candidates.
fn macos_candidates(player: ExternalPlayer, home: Option<&Path>) -> Vec<PathBuf> {
    let (bundle, filename) = match player {
        ExternalPlayer::Mpv => ("mpv.app/Contents/MacOS/mpv", "mpv"),
        ExternalPlayer::Vlc => ("VLC.app/Contents/MacOS/VLC", "vlc"),
    };
    let mut candidates = vec![Path::new("/Applications").join(bundle)];
    if let Some(home) = home.filter(|home| home.is_absolute()) {
        candidates.push(home.join("Applications").join(bundle));
    }
    candidates.extend(
        ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]
            .into_iter()
            .map(|root| Path::new(root).join(filename)),
    );
    candidates
}

fn windows_candidates(
    player: ExternalPlayer,
    roots: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let (subdirectory, filename) = match player {
        ExternalPlayer::Mpv => ("mpv", "mpv.exe"),
        ExternalPlayer::Vlc => ("VideoLAN/VLC", "vlc.exe"),
    };
    roots
        .into_iter()
        .filter(|root| root.is_absolute())
        .map(|root| root.join(subdirectory).join(filename))
        .collect()
}

fn executable(path: &Path) -> bool {
    let metadata = match path.metadata() {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::debug!(io_kind = ?error.kind(), "Player candidate unavailable");
            return false;
        }
    };
    #[cfg(unix)]
    let has_execute_bit = {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    };
    // Other systems have no execute bit.
    #[cfg(not(unix))]
    let has_execute_bit = true;
    metadata.is_file() && has_execute_bit
}

#[cfg(test)]
mod tests {
    use super::*;
    // macOS paths use Unix absolute-path semantics; also exercise them on Linux.
    #[cfg(unix)]
    #[test]
    fn macos_fallbacks_include_system_user_bundles_and_package_managers() {
        let home = Path::new("/Users/播放器 with spaces");
        for (choice, bundle, filename) in [
            (ExternalPlayer::Mpv, "mpv.app/Contents/MacOS/mpv", "mpv"),
            (ExternalPlayer::Vlc, "VLC.app/Contents/MacOS/VLC", "vlc"),
        ] {
            assert_eq!(
                macos_candidates(choice, Some(home)),
                vec![
                    Path::new("/Applications").join(bundle),
                    home.join("Applications").join(bundle),
                    Path::new("/opt/homebrew/bin").join(filename),
                    Path::new("/usr/local/bin").join(filename),
                    Path::new("/opt/local/bin").join(filename),
                ],
            );
            let without_home = macos_candidates(choice, None);
            assert_eq!(without_home.len(), 4);
            assert!(without_home.iter().all(|path| path.is_absolute()));
            for relative in ["", ".", "relative home/播放器"] {
                assert_eq!(
                    macos_candidates(choice, Some(Path::new(relative))),
                    without_home,
                );
            }
        }
    }

    #[test]
    fn windows_fallbacks_reject_relative_roots_and_preserve_root_order() {
        // Use host-native absolute roots so the pure policy runs on Linux too.
        let first = std::env::temp_dir().join("Program Files 播放器");
        let second = std::env::temp_dir().join("Local App Data");
        for (choice, suffix) in [
            (ExternalPlayer::Mpv, "mpv/mpv.exe"),
            (ExternalPlayer::Vlc, "VideoLAN/VLC/vlc.exe"),
        ] {
            assert_eq!(
                windows_candidates(
                    choice,
                    [
                        PathBuf::new(),
                        PathBuf::from("relative root"),
                        first.clone(),
                        PathBuf::from("."),
                        second.clone(),
                    ],
                ),
                vec![first.join(suffix), second.join(suffix)],
            );
        }
    }

    #[test]
    fn named_players_map_to_their_choices() {
        assert_eq!(ExternalPlayer::Mpv.choice(), PlayerChoice::Mpv);
        assert_eq!(ExternalPlayer::Vlc.choice(), PlayerChoice::Vlc);
        assert_eq!(ExternalPlayer::Mpv.filename(true), "mpv.exe");
        assert_eq!(ExternalPlayer::Vlc.filename(false), "vlc");
    }

    fn sources(candidates: &[Discovered]) -> Vec<(PathBuf, DiscoverySource)> {
        candidates
            .iter()
            .map(|candidate| (candidate.path.clone(), candidate.source))
            .collect()
    }

    #[test]
    fn discovery_order_is_path_then_registry_then_standard_locations() {
        let root = std::env::temp_dir().join("kinema discovery 播放器");
        let (first, second) = (root.join("bin one"), root.join("bin two"));
        let path_var = std::env::join_paths([
            PathBuf::new(),
            PathBuf::from("."),
            PathBuf::from("relative/bin"),
            first.clone(),
            second.clone(),
        ])
        .ok();
        let registry = root.join("registry").join("mpv");
        let fallback = root.join("fallback").join("mpv");
        let ordered = ordered_candidates(
            ExternalPlayer::Mpv,
            path_var.as_deref(),
            vec![PathBuf::from("relative/mpv"), registry.clone()],
            vec![fallback.clone(), PathBuf::from("mpv")],
            false,
        );
        assert_eq!(
            sources(&ordered),
            vec![
                (first.join("mpv"), DiscoverySource::Path),
                (second.join("mpv"), DiscoverySource::Path),
                (registry, DiscoverySource::Registry),
                (fallback, DiscoverySource::StandardLocation),
            ],
        );
        assert!(ordered.iter().all(|candidate| candidate.path.is_absolute()));
    }

    #[test]
    fn discovery_drops_duplicates_scripts_and_missing_path() {
        let root = std::env::temp_dir().join("kinema windows discovery");
        let path_var = std::env::join_paths([root.join("bin")]).ok();
        let ordered = ordered_candidates(
            ExternalPlayer::Vlc,
            path_var.as_deref(),
            vec![
                root.join("bin").join("vlc.exe"),
                root.join("scripts").join("vlc.bat"),
                root.join("VLC").join("vlc.exe"),
            ],
            vec![root.join("VLC").join("vlc.exe")],
            true,
        );
        assert_eq!(
            sources(&ordered),
            vec![
                (root.join("bin").join("vlc.exe"), DiscoverySource::Path),
                (root.join("VLC").join("vlc.exe"), DiscoverySource::Registry),
            ],
        );
        assert!(
            ordered_candidates(ExternalPlayer::Mpv, None, Vec::new(), Vec::new(), false).is_empty()
        );
    }

    #[test]
    fn first_executable_probes_in_order_and_reports_not_found() {
        let root = std::env::temp_dir();
        let candidates = vec![
            Discovered {
                path: root.join("a"),
                source: DiscoverySource::Path,
            },
            Discovered {
                path: root.join("b"),
                source: DiscoverySource::StandardLocation,
            },
        ];
        let found = first_executable(candidates.clone(), |path| path.ends_with("b"));
        assert_eq!(found, Some(candidates[1].clone()));
        assert_eq!(first_executable(candidates, |_| false), None);
    }

    #[cfg(unix)]
    #[test]
    fn discovery_never_accepts_directories_or_non_executable_files()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir()?;
        let (dir_entry, plain, good) = (
            root.path().join("dir"),
            root.path().join("plain"),
            root.path().join("good"),
        );
        std::fs::create_dir_all(dir_entry.join("mpv"))?;
        std::fs::create_dir_all(&plain)?;
        std::fs::write(plain.join("mpv"), b"not executable")?;
        std::fs::set_permissions(plain.join("mpv"), std::fs::Permissions::from_mode(0o644))?;
        std::fs::create_dir_all(&good)?;
        std::fs::write(good.join("mpv"), b"never executed by discovery")?;
        std::fs::set_permissions(good.join("mpv"), std::fs::Permissions::from_mode(0o755))?;
        let path_var = std::env::join_paths([&dir_entry, &plain, &good])?;
        let found = first_executable(
            ordered_candidates(
                ExternalPlayer::Mpv,
                Some(&path_var),
                Vec::new(),
                Vec::new(),
                false,
            ),
            executable,
        );
        assert_eq!(
            found,
            Some(Discovered {
                path: good.join("mpv"),
                source: DiscoverySource::Path,
            })
        );
        Ok(())
    }

    #[test]
    fn app_path_values_strip_quotes_and_never_expand() {
        let path = std::env::temp_dir().join("VideoLAN").join("vlc.exe");
        let display = path.display().to_string();
        assert_eq!(app_path_value(&display), Some(path.clone()));
        assert_eq!(app_path_value(&format!("  \"{display}\" ")), Some(path));
        for raw in [
            "",
            "  ",
            "\"\"",
            "%ProgramFiles%\\VLC\\vlc.exe",
            "a\"b",
            "a\0b",
        ] {
            assert_eq!(app_path_value(raw), None, "{raw:?}");
        }
        // A relative registry value parses but never becomes a candidate.
        let relative = app_path_value("vlc.exe");
        let ordered = ordered_candidates(
            ExternalPlayer::Vlc,
            None,
            relative.into_iter().collect(),
            Vec::new(),
            true,
        );
        assert!(ordered.is_empty());
    }

    #[test]
    fn only_numeric_loopback_http_and_distinct_arguments() {
        let url = "http://127.0.0.1:3210/media/a%20b?token=opaque";
        assert_eq!(arguments(url), Ok(vec!["--".into(), url.into()]));
        assert!(arguments("http://[::1]:3210/media").is_ok());
        for url in [
            "https://127.0.0.1/x",
            "http://localhost/x",
            "http://example.com/x",
            "http://127.0.0.1@evil.com/x",
            "http://user@127.0.0.1/x",
            "file:///tmp/x",
            "--config=x",
        ] {
            assert_eq!(arguments(url), Err(PlayerError::InvalidUrl));
        }
    }
    #[test]
    fn windows_native_extensions_exclude_implicit_shells() {
        for name in ["播放器 with spaces.exe", "player.EXE", "player.CoM"] {
            assert!(native_executable_extension(Path::new(name), true));
        }
        for name in [
            "player",
            "player.bat",
            "player.CMD",
            "player.ps1",
            "player.vbs",
            "player.js",
            "player.py",
            "player.sh",
            "player.exe.bat",
            "player.exe.",
            "player.exe:stream",
        ] {
            assert!(
                !native_executable_extension(Path::new(name), true),
                "{name}"
            );
        }
        assert!(native_executable_extension(
            Path::new("unix shebang wrapper"),
            false
        ));
    }

    #[test]
    fn handoff_tries_the_configured_external_player_or_mpv_then_vlc() {
        let custom = PlayerChoice::Custom(std::env::temp_dir().join("播放器 with spaces"));
        assert_eq!(
            handoff_choices(&PlayerChoice::Embedded),
            vec![PlayerChoice::Mpv, PlayerChoice::Vlc]
        );
        assert_eq!(handoff_choices(&PlayerChoice::Mpv), vec![PlayerChoice::Mpv]);
        assert_eq!(handoff_choices(&PlayerChoice::Vlc), vec![PlayerChoice::Vlc]);
        assert_eq!(handoff_choices(&custom), vec![custom.clone()]);
        assert!(handoff_choices(&custom).iter().all(|c| !c.is_managed()));
    }

    #[test]
    fn missing_players_fall_through_and_other_launch_errors_stop() {
        use kinema_core::external_handoff::HandoffError;
        assert_eq!(handoff_error(PlayerError::NotFound), None);
        assert_eq!(handoff_error(PlayerError::InvalidExecutable), None);
        for error in [
            PlayerError::SpawnFailed,
            PlayerError::InvalidUrl,
            PlayerError::EmbeddedRequiresWindow,
        ] {
            assert_eq!(handoff_error(error), Some(HandoffError::Failed));
        }
    }

    #[test]
    fn embedded_cannot_be_launched_as_an_external_process() {
        let choice = PlayerChoice::Embedded;
        assert!(choice.is_managed());
        assert_eq!(
            launch(&choice, "http://127.0.0.1:1234/media/fixture").err(),
            Some(PlayerError::EmbeddedRequiresWindow),
        );
        assert!(!PlayerChoice::Mpv.is_managed());
        assert!(!PlayerChoice::Vlc.is_managed());
    }

    #[test]
    fn canonical_url_and_control_rejection() -> Result<(), PlayerError> {
        assert_eq!(
            arguments("HTTP://127.0.0.1:80/a/../media/a%20b")?,
            vec![
                OsString::from("--"),
                OsString::from("http://127.0.0.1/media/a%20b")
            ]
        );
        for url in [
            "http://127.0.0.1/me\ndia",
            "http://127.0.0.1/me\tdia",
            "\rhttp://127.0.0.1/media",
            "http://127.0.0.1/media\0",
            "http://127.0.0.1/media\u{7f}",
            "http://127.0.0.1/media/%0a",
            "http://127.0.0.1/media/%09",
            "http://127.0.0.1/media/%00",
            "http://127.0.0.1/media?x=%0D",
            "http://127.0.0.1/media/%7F",
            "http://%65xample.com/media",
            "http://%75ser@127.0.0.1/media",
            "http://127.0.0.1%2f%40example.com/media",
        ] {
            assert_eq!(arguments(url), Err(PlayerError::InvalidUrl), "{url:?}");
        }
        Ok(())
    }

    #[test]
    fn native_command_keeps_executable_and_arguments_separate() -> Result<(), PlayerError> {
        let path = std::env::temp_dir().join("播放器 with spaces");
        let url = "http://127.0.0.1:3000/media/opaque";
        let command = command(&path, arguments(url)?);
        assert_eq!(command.get_program(), path.as_os_str());
        assert_eq!(
            command.get_args().collect::<Vec<_>>(),
            vec![std::ffi::OsStr::new("--"), std::ffi::OsStr::new(url)]
        );
        Ok(())
    }

    #[test]
    fn custom_path_policy_preserves_unicode() {
        for relative in ["relative player", "", ".", "./mpv", "../bin/mpv"] {
            assert_eq!(
                validate_choice(&PlayerChoice::Custom(relative.into())),
                Err(PlayerError::InvalidExecutable),
                "{relative:?}"
            );
        }
        let path = std::env::temp_dir().join("播放器 with spaces.exe");
        assert!(validate_choice(&PlayerChoice::Custom(path.clone())).is_ok());
        assert_eq!(
            PlayerChoice::Custom(path.clone()),
            PlayerChoice::Custom(path)
        );
    }
}

#[cfg(test)]
mod logging_tests {
    use super::*;
    use crate::providers::test_logging::{capture, excludes};

    #[test]
    fn launch_diagnostics_exclude_tokens_magnets_and_custom_paths()
    -> Result<(), Box<dyn std::error::Error>> {
        if !crate::providers::test_logging::isolated(
            module_path!(),
            "launch_diagnostics_exclude_tokens_magnets_and_custom_paths",
        ) {
            return Ok(());
        }

        let root = tempfile::tempdir()?;
        let choice = PlayerChoice::Custom(root.path().join("missing-player-secret.exe"));
        let (_, output) = capture(|| {
            assert!(matches!(
                launch(&choice, "magnet:?xt=urn:btih:magnet-secret"),
                Err(PlayerError::InvalidUrl)
            ));
            assert!(matches!(
                launch(
                    &choice,
                    "http://127.0.0.1:3210/media/lease-secret?token=query-secret"
                ),
                Err(PlayerError::NotFound)
            ));
        });
        assert!(output.contains("player operation failed"));
        excludes(
            &output,
            &[
                "missing-player-secret",
                "magnet:",
                "magnet-secret",
                "lease-secret",
                "query-secret",
                "token=",
            ],
        );
        Ok(())
    }
}
