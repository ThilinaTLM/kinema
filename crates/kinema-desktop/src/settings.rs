//! Versioned nonsecret settings. All methods doing I/O belong on background workers.
use crate::{
    paths::AppPaths,
    player::{PlayerChoice, validate_choice},
};
use kinema_core::provider::{ProviderId, ProviderPriority};
use kinema_core::sources::{DebridKind, IndexerKind};
use kinema_core::stream_choice::{
    AudioFacet, CodecFacet, FacetSet, RangeFacet, SizeCap, SortOrder,
};
use kinema_core::subtitle_languages::SubtitleLanguages;
use serde::{Deserialize, Serialize};
use std::{fmt, io::Write, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PosterSize {
    Small,
    #[default]
    Medium,
    Large,
}
impl PosterSize {
    /// Preferred poster width in logical pixels; the grid may stretch cards to fit.
    #[allow(
        dead_code,
        reason = "appearance model groundwork; consumed by the v3 grid"
    )]
    pub fn preferred_width(self) -> f32 {
        match self {
            Self::Small => 140.0,
            Self::Medium => 172.0,
            Self::Large => 212.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MotionChoice {
    #[default]
    System,
    Always,
}

/// How the user points at Kinema: it sizes targets, type and page insets
/// (`ui::theme::Density`). Chosen in Settings, because a desktop OS cannot tell
/// a TV from a monitor, and a laptop with a touchscreen has both.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputChoice {
    #[default]
    Mouse,
    Touch,
    Tv,
}

/// Whether the first-run welcome sheets were finished or dismissed.
///
/// Only a fresh install (no settings file) starts `Pending`, and every save
/// writes the state, so a change made before the welcome closes keeps it
/// pending. An existing file without the key predates the welcome and counts
/// as already set up (`Completed`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WelcomeState {
    #[default]
    Pending,
    Completed,
    Skipped,
}
impl WelcomeState {
    /// The wizard opens by itself only until it has been completed or skipped;
    /// afterwards it opens only on request.
    pub fn opens_automatically(self) -> bool {
        self == Self::Pending
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamQuality {
    #[default]
    All,
    Uhd,
    Hd,
    Sd,
    Other,
}
impl StreamQuality {
    /// A missing bucket falls back for this visit, without changing the preference.
    pub fn for_visit(self, present: impl FnOnce(Self) -> bool) -> Self {
        if self == Self::All || present(self) {
            self
        } else {
            Self::All
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamSort {
    /// `kinema_core::stream_choice::suggest` order (the default).
    #[default]
    Suggested,
    Seeders,
    /// Largest first (the key predates "smallest").
    Size,
    Smallest,
    Quality,
}
impl StreamSort {
    pub fn order(self) -> SortOrder {
        match self {
            Self::Suggested => SortOrder::Suggested,
            Self::Seeders => SortOrder::Seeders,
            Self::Size => SortOrder::Largest,
            Self::Smallest => SortOrder::Smallest,
            Self::Quality => SortOrder::Quality,
        }
    }
}
/// Remembered Streams choices. Missing keys take their defaults; facet lists
/// accept any case and duplicates (normalized on load, written canonically on
/// the next save); an unknown value makes the file `Invalid`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StreamPreferences {
    pub quality: StreamQuality,
    pub sort: StreamSort,
    pub account_only: bool,
    /// Dynamic range facet (`dolby-vision`, `hdr`).
    pub range: FacetSet<RangeFacet>,
    /// Video codec facet (`hevc`, `avc`, `av1`).
    pub codec: FacetSet<CodecFacet>,
    /// Audio facet (`atmos`, `surround`).
    pub audio: FacetSet<AudioFacet>,
    /// `any`, `2gib`, `5gib` or `15gib`.
    pub size_cap: SizeCap,
    /// Hide season packs when the list has an episode release.
    pub hide_packs: bool,
}
impl StreamPreferences {
    /// Facets behind the Filters button (not quality, sort or the account
    /// toggle, which have their own controls).
    pub fn advanced_count(&self) -> usize {
        self.range.iter().count()
            + self.codec.iter().count()
            + self.audio.iter().count()
            + usize::from(self.size_cap != SizeCap::Any)
            + usize::from(self.hide_packs)
    }
    /// The same preferences with every advanced facet cleared.
    pub fn without_advanced(self) -> Self {
        Self {
            range: FacetSet::default(),
            codec: FacetSet::default(),
            audio: FacetSet::default(),
            size_cap: SizeCap::Any,
            hide_packs: false,
            ..self
        }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub streams: StreamPreferences,
    pub metadata_priority: ProviderPriority,
    pub indexer: IndexerKind,
    pub debrid: DebridKind,
    pub media_limit_bytes: u64,
    pub player: PlayerChoice,
    pub theme: ThemeChoice,
    pub poster_size: PosterSize,
    pub reduce_motion: MotionChoice,
    pub input: InputChoice,
    /// Preferred subtitle languages, most wanted first.
    pub subtitle_languages: SubtitleLanguages,
    /// Discover uses the Library and watch history; off leaves trending titles.
    pub personal_picks: bool,
    /// First-run welcome progress.
    pub welcome: WelcomeState,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            streams: StreamPreferences::default(),
            metadata_priority: ProviderPriority::default(),
            indexer: IndexerKind::Torrentio,
            debrid: DebridKind::RealDebrid,
            media_limit_bytes: 20 * 1024 * 1024 * 1024,
            player: PlayerChoice::Embedded,
            theme: ThemeChoice::default(),
            poster_size: PosterSize::default(),
            reduce_motion: MotionChoice::default(),
            input: InputChoice::default(),
            subtitle_languages: SubtitleLanguages::default(),
            personal_picks: true,
            welcome: WelcomeState::Pending,
        }
    }
}

impl Settings {
    /// The first active provider in priority order; Cinemeta when none is active.
    pub fn primary_provider(&self, tmdb_active: bool) -> ProviderId {
        self.metadata_priority
            .primary(|id| id != ProviderId::Tmdb || tmdb_active)
            .unwrap_or(ProviderId::Cinemeta)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SettingsError {
    Io,
    DurabilityUncertain,
    Invalid,
    UnsupportedVersion,
    InvalidLimit,
    InvalidPlayer,
}
impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Io => "settings could not be read or saved",
            Self::DurabilityUncertain => {
                "settings were replaced, but crash durability could not be confirmed"
            }
            Self::Invalid => "settings file is invalid; existing file was preserved",
            Self::UnsupportedVersion => "settings version is not supported",
            Self::InvalidLimit => "media limit must be greater than zero",
            Self::InvalidPlayer => "custom player must be an absolute executable path",
        })
    }
}
impl std::error::Error for SettingsError {}

pub struct SettingsStore {
    path: PathBuf,
}
const SETTINGS_FILE: &str = "settings.toml";
impl SettingsStore {
    /// Creates the config directory, but never replaces an existing settings file.
    pub fn open(paths: &AppPaths) -> Result<Self, SettingsError> {
        let _span = tracing::info_span!("settings", operation = "open").entered();
        let started = std::time::Instant::now();
        let result = (|| {
            std::fs::create_dir_all(&paths.config).map_err(|error| {
                tracing::warn!(io_kind = ?error.kind(), "Settings I/O failed");
                SettingsError::Io
            })?;
            Ok(Self::existing(paths))
        })();
        match &result {
            Ok(_) => tracing::debug!(
                duration_ms = started.elapsed().as_millis() as u64,
                "settings operation completed"
            ),
            Err(category) => {
                tracing::warn!(
                    ?category,
                    duration_ms = started.elapsed().as_millis() as u64,
                    "settings operation failed"
                );
            }
        }
        result
    }
    /// The settings file in `config`, without creating anything: the startup
    /// cleanup only reads it.
    pub(crate) fn existing(paths: &AppPaths) -> Self {
        Self {
            path: paths.config.join(SETTINGS_FILE),
        }
    }
    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }
    pub fn load(&self) -> Result<Settings, SettingsError> {
        let _span = tracing::info_span!("settings", operation = "load").entered();
        let started = std::time::Instant::now();
        let result = (|| {
            let text = match std::fs::read_to_string(&self.path) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    tracing::info!(source = "defaults", "Settings loaded");
                    return Ok(Settings::default());
                }
                Err(error) => {
                    tracing::warn!(io_kind = ?error.kind(), "Settings read failed");
                    return Err(SettingsError::Io);
                }
            };
            let document: Document = toml::from_str(&text).map_err(|_| SettingsError::Invalid)?;
            let settings = document.into_settings()?;
            tracing::info!(source = "disk", "Settings loaded");
            Ok(settings)
        })();
        match &result {
            Ok(_) => tracing::debug!(
                duration_ms = started.elapsed().as_millis() as u64,
                "settings operation completed"
            ),
            Err(category) => {
                tracing::warn!(
                    ?category,
                    duration_ms = started.elapsed().as_millis() as u64,
                    "settings operation failed"
                );
            }
        }
        result
    }
    /// A durability error occurs after replacement: the new settings remain visible.
    /// Never reset or roll back the file in response to that error.
    pub fn save(&self, settings: &Settings) -> Result<(), SettingsError> {
        self.save_with_parent_sync(settings, sync_parent)
    }

    fn save_with_parent_sync(
        &self,
        settings: &Settings,
        sync: impl FnOnce(&std::path::Path) -> std::io::Result<()>,
    ) -> Result<(), SettingsError> {
        let _span = tracing::info_span!("settings", operation = "save_with_parent_sync").entered();
        let started = std::time::Instant::now();
        let result = (|| {
            validate(settings)?;
            // Refuse to overwrite unknown/corrupt formats, even on an explicit save.
            self.load()?;
            let text = toml::to_string(&Document::from_settings(settings)?)
                .map_err(|_| SettingsError::Invalid)?;
            let parent = self.path.parent().ok_or(SettingsError::Io)?;
            let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|error| {
                tracing::warn!(io_kind = ?error.kind(), "Settings I/O failed");
                SettingsError::Io
            })?;
            temporary.write_all(text.as_bytes()).map_err(|error| {
                tracing::warn!(io_kind = ?error.kind(), "Settings I/O failed");
                SettingsError::Io
            })?;
            temporary.as_file().sync_all().map_err(|error| {
                tracing::warn!(io_kind = ?error.kind(), "Settings I/O failed");
                SettingsError::Io
            })?;
            temporary.persist(&self.path).map_err(|error| {
                tracing::warn!(io_kind = ?error.error.kind(), "Settings replacement failed");
                SettingsError::Io
            })?;
            sync(parent).map_err(|error| {
                tracing::warn!(io_kind = ?error.kind(), "Settings durability uncertain");
                SettingsError::DurabilityUncertain
            })?;
            tracing::info!("Settings saved");
            Ok(())
        })();
        match &result {
            Ok(_) => tracing::debug!(
                duration_ms = started.elapsed().as_millis() as u64,
                "settings operation completed"
            ),
            Err(category) => {
                tracing::warn!(
                    ?category,
                    duration_ms = started.elapsed().as_millis() as u64,
                    "settings operation failed"
                );
            }
        }
        result
    }
}

#[cfg(unix)]
fn sync_parent(parent: &std::path::Path) -> std::io::Result<()> {
    std::fs::File::open(parent)?.sync_all()
}

// Opening directories as files is not portable to Windows.
#[cfg(not(unix))]
fn sync_parent(_parent: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

fn validate(settings: &Settings) -> Result<(), SettingsError> {
    if settings.media_limit_bytes == 0 {
        return Err(SettingsError::InvalidLimit);
    }
    validate_choice(&settings.player).map_err(|_| SettingsError::InvalidPlayer)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    streams: StreamPreferences,
    version: u32,
    /// Ordered provider ids; unknown entries are ignored on load.
    #[serde(default)]
    metadata_providers: Option<Vec<String>>,
    /// Legacy single-provider key: accepted and ignored, never written.
    #[serde(default, skip_serializing, rename = "metadata")]
    _legacy_metadata: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    theme: ThemeChoice,
    #[serde(default)]
    poster_size: PosterSize,
    #[serde(default)]
    reduce_motion: MotionChoice,
    /// `mouse`, `touch` or `tv`.
    #[serde(default)]
    input: InputChoice,
    /// ISO 639-1 codes; aliases and case are normalized on load, never rewritten there.
    #[serde(default)]
    subtitle_languages: Option<Vec<String>>,
    /// Missing means on.
    #[serde(default)]
    personal_picks: Option<bool>,
    /// `pending`, `completed` or `skipped`; always written. A missing key means
    /// the file predates the welcome, so it loads as `completed`.
    #[serde(default)]
    welcome: Option<WelcomeState>,
    indexer: String,
    debrid: String,
    media_limit_bytes: u64,
    player: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    player_path: Option<String>,
}
impl Document {
    fn from_settings(settings: &Settings) -> Result<Self, SettingsError> {
        let (player, player_path) = match &settings.player {
            PlayerChoice::Embedded => ("embedded-mpv", None),
            PlayerChoice::Mpv => ("mpv", None),
            PlayerChoice::Vlc => ("vlc", None),
            PlayerChoice::Custom(path) => (
                "custom",
                Some(
                    path.to_str()
                        .ok_or(SettingsError::InvalidPlayer)?
                        .to_owned(),
                ),
            ),
        };
        Ok(Self {
            version: 1,
            streams: settings.streams,
            metadata_providers: Some(
                settings
                    .metadata_priority
                    .order()
                    .iter()
                    .map(|id| id.as_str().to_owned())
                    .collect(),
            ),
            _legacy_metadata: None,
            theme: settings.theme,
            poster_size: settings.poster_size,
            reduce_motion: settings.reduce_motion,
            input: settings.input,
            subtitle_languages: Some(settings.subtitle_languages.to_vec()),
            personal_picks: Some(settings.personal_picks),
            welcome: Some(settings.welcome),
            indexer: match settings.indexer {
                IndexerKind::Torrentio => "torrentio",
                IndexerKind::Peerflix => "peerflix",
            }
            .into(),
            debrid: match settings.debrid {
                DebridKind::RealDebrid => "real-debrid",
                DebridKind::AllDebrid => "all-debrid",
            }
            .into(),
            media_limit_bytes: settings.media_limit_bytes,
            player: player.into(),
            player_path,
        })
    }
    fn into_settings(self) -> Result<Settings, SettingsError> {
        if self.version != 1 {
            return Err(SettingsError::UnsupportedVersion);
        }
        let settings = Settings {
            streams: self.streams,
            metadata_priority: ProviderPriority::new(
                self.metadata_providers
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|name| ProviderId::parse(name)),
            ),
            theme: self.theme,
            poster_size: self.poster_size,
            reduce_motion: self.reduce_motion,
            input: self.input,
            // Missing key means English; unknown codes or an empty list are invalid.
            subtitle_languages: match self.subtitle_languages {
                None => SubtitleLanguages::default(),
                Some(codes) => SubtitleLanguages::new(codes).map_err(|_| SettingsError::Invalid)?,
            },
            personal_picks: self.personal_picks.unwrap_or(true),
            welcome: self.welcome.unwrap_or(WelcomeState::Completed),
            indexer: match self.indexer.as_str() {
                "torrentio" => IndexerKind::Torrentio,
                "peerflix" => IndexerKind::Peerflix,
                _ => return Err(SettingsError::Invalid),
            },
            debrid: match self.debrid.as_str() {
                "real-debrid" => DebridKind::RealDebrid,
                "all-debrid" => DebridKind::AllDebrid,
                _ => return Err(SettingsError::Invalid),
            },
            media_limit_bytes: self.media_limit_bytes,
            player: match (self.player.as_str(), self.player_path) {
                // Promote the current Rust GPU selection; never write the retired key.
                ("embedded-mpv" | "exp-embedded-mpv", None) => PlayerChoice::Embedded,
                ("mpv", None) => PlayerChoice::Mpv,
                ("vlc", None) => PlayerChoice::Vlc,
                ("custom", Some(path)) => PlayerChoice::Custom(path.into()),
                _ => return Err(SettingsError::Invalid),
            },
        };
        validate(&settings)?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paths(root: &std::path::Path) -> AppPaths {
        AppPaths {
            data: root.into(),
            config: root.into(),
            cache: root.into(),
            logs: root.join("logs"),
        }
    }
    #[test]
    fn embedded_is_default_and_explicit_player_choices_round_trip()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(Settings::default().player, PlayerChoice::Embedded);
        assert_eq!(PlayerChoice::default(), PlayerChoice::Embedded);
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        assert_eq!(store.load()?.player, PlayerChoice::Embedded);
        for player in [PlayerChoice::Embedded, PlayerChoice::Mpv, PlayerChoice::Vlc] {
            let settings = Settings {
                player: player.clone(),
                ..Settings::default()
            };
            store.save(&settings)?;
            assert_eq!(store.load()?.player, player);
        }
        let document = Document::from_settings(&Settings::default())?;
        assert_eq!(document.player, "embedded-mpv");
        assert!(document.player_path.is_none());
        Ok(())
    }

    #[test]
    fn current_gpu_selection_is_promoted_without_losing_preferences()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let settings = Settings {
            poster_size: PosterSize::Large,
            theme: ThemeChoice::Light,
            reduce_motion: MotionChoice::Always,
            personal_picks: false,
            media_limit_bytes: 42 * 1024 * 1024 * 1024,
            ..Settings::default()
        };
        let mut document = Document::from_settings(&settings)?;
        document.player = "exp-embedded-mpv".into();
        let text = toml::to_string(&document)?;
        std::fs::write(&store.path, &text)?;
        let loaded = store.load()?;
        assert_eq!(loaded.player, PlayerChoice::Embedded);
        assert_eq!(
            toml::to_string(&Document::from_settings(&loaded)?)?,
            toml::to_string(&Document::from_settings(&settings)?)?
        );
        assert_eq!(std::fs::read_to_string(&store.path)?, text);
        store.save(&loaded)?;
        let saved: Document = toml::from_str(&std::fs::read_to_string(&store.path)?)?;
        assert_eq!(saved.player, "embedded-mpv");
        assert_eq!(
            toml::to_string(&Document::from_settings(&store.load()?)?)?,
            toml::to_string(&Document::from_settings(&settings)?)?
        );
        Ok(())
    }

    #[test]
    fn obsolete_cpu_key_is_rejected_without_rewriting_settings()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let mut document = Document::from_settings(&Settings::default())?;
        document.player = "embedded".into();
        let text = toml::to_string(&document)?;
        std::fs::write(&store.path, &text)?;
        assert!(matches!(store.load(), Err(SettingsError::Invalid)));
        assert!(matches!(
            store.save(&Settings::default()),
            Err(SettingsError::Invalid)
        ));
        assert_eq!(std::fs::read_to_string(&store.path)?, text);
        Ok(())
    }

    #[test]
    fn appearance_defaults_and_widths() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        for settings in [Settings::default(), store.load()?] {
            assert_eq!(settings.theme, ThemeChoice::Dark);
            assert_eq!(settings.poster_size, PosterSize::Medium);
            assert_eq!(settings.reduce_motion, MotionChoice::System);
        }
        assert_eq!(PosterSize::Small.preferred_width(), 140.0);
        assert_eq!(PosterSize::Medium.preferred_width(), 172.0);
        assert_eq!(PosterSize::Large.preferred_width(), 212.0);
        Ok(())
    }

    #[test]
    fn appearance_choices_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        for theme in [ThemeChoice::Dark, ThemeChoice::Light, ThemeChoice::System] {
            for poster_size in [PosterSize::Small, PosterSize::Medium, PosterSize::Large] {
                for reduce_motion in [MotionChoice::System, MotionChoice::Always] {
                    let settings = Settings {
                        theme,
                        poster_size,
                        reduce_motion,
                        ..Settings::default()
                    };
                    store.save(&settings)?;
                    let loaded = store.load()?;
                    assert_eq!(loaded.theme, theme);
                    assert_eq!(loaded.poster_size, poster_size);
                    assert_eq!(loaded.reduce_motion, reduce_motion);
                    let document: toml::Value =
                        toml::from_str(&std::fs::read_to_string(&store.path)?)?;
                    assert_eq!(document["version"].as_integer(), Some(1));
                    assert_eq!(
                        document["theme"].as_str(),
                        Some(match theme {
                            ThemeChoice::Dark => "dark",
                            ThemeChoice::Light => "light",
                            ThemeChoice::System => "system",
                        })
                    );
                    assert_eq!(
                        document["poster_size"].as_str(),
                        Some(match poster_size {
                            PosterSize::Small => "small",
                            PosterSize::Medium => "medium",
                            PosterSize::Large => "large",
                        })
                    );
                    assert_eq!(
                        document["reduce_motion"].as_str(),
                        Some(match reduce_motion {
                            MotionChoice::System => "system",
                            MotionChoice::Always => "always",
                        })
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn input_choice_defaults_to_mouse_and_roundtrips() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        // A file from before the choice existed keeps the desktop metrics.
        let old = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1234\nplayer = \"mpv\"\n";
        std::fs::write(&store.path, old)?;
        assert_eq!(store.load()?.input, InputChoice::Mouse);
        for (input, name) in [
            (InputChoice::Mouse, "mouse"),
            (InputChoice::Touch, "touch"),
            (InputChoice::Tv, "tv"),
        ] {
            store.save(&Settings {
                input,
                ..Settings::default()
            })?;
            assert_eq!(store.load()?.input, input);
            let document: toml::Value = toml::from_str(&std::fs::read_to_string(&store.path)?)?;
            assert_eq!(document["input"].as_str(), Some(name));
        }
        Ok(())
    }

    #[test]
    fn missing_appearance_fields_default_independently() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let old = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1234\nplayer = \"mpv\"\n";
        for (extra, theme, poster_size, reduce_motion) in [
            (
                "",
                ThemeChoice::Dark,
                PosterSize::Medium,
                MotionChoice::System,
            ),
            (
                "theme = \"light\"\n",
                ThemeChoice::Light,
                PosterSize::Medium,
                MotionChoice::System,
            ),
            (
                "poster_size = \"large\"\n",
                ThemeChoice::Dark,
                PosterSize::Large,
                MotionChoice::System,
            ),
            (
                "reduce_motion = \"always\"\n",
                ThemeChoice::Dark,
                PosterSize::Medium,
                MotionChoice::Always,
            ),
        ] {
            std::fs::write(&store.path, format!("{old}{extra}"))?;
            let settings = store.load()?;
            assert_eq!(settings.theme, theme);
            assert_eq!(settings.poster_size, poster_size);
            assert_eq!(settings.reduce_motion, reduce_motion);
        }
        Ok(())
    }

    #[test]
    fn welcome_is_pending_only_on_a_fresh_install() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        // No file yet: a fresh install.
        assert_eq!(store.load()?.welcome, WelcomeState::Pending);
        assert!(store.load()?.welcome.opens_automatically());
        // A change saved before the welcome closes keeps it pending.
        store.save(&Settings {
            media_limit_bytes: 7 * 1024 * 1024 * 1024,
            ..Settings::default()
        })?;
        assert!(std::fs::read_to_string(&store.path)?.contains("welcome = \"pending\""));
        assert!(store.load()?.welcome.opens_automatically());
        Ok(())
    }

    #[test]
    fn existing_file_without_welcome_counts_as_set_up() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let old = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1234\nplayer = \"mpv\"\n";
        std::fs::write(&store.path, old)?;
        let loaded = store.load()?;
        assert_eq!(loaded.welcome, WelcomeState::Completed);
        assert!(!loaded.welcome.opens_automatically());
        // Loading never rewrites the file; the next save records the state.
        assert_eq!(std::fs::read_to_string(&store.path)?, old);
        store.save(&loaded)?;
        assert!(std::fs::read_to_string(&store.path)?.contains("welcome = \"completed\""));
        assert_eq!(store.load()?.media_limit_bytes, 1234);
        Ok(())
    }

    #[test]
    fn welcome_state_roundtrips() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        for state in [
            WelcomeState::Pending,
            WelcomeState::Completed,
            WelcomeState::Skipped,
        ] {
            let settings = Settings {
                welcome: state,
                ..Settings::default()
            };
            store.save(&settings)?;
            let loaded = store.load()?;
            assert_eq!(loaded.welcome, state);
            assert_eq!(
                loaded.welcome.opens_automatically(),
                state == WelcomeState::Pending
            );
            // Unrelated values survive.
            assert_eq!(
                loaded.media_limit_bytes,
                Settings::default().media_limit_bytes
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_welcome_values_preserve_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let old = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1234\nplayer = \"mpv\"\n";
        for value in ["\"Pending\"", "\"Completed\"", "\"done\"", "true", "1"] {
            let invalid = format!("{old}welcome = {value}\n");
            std::fs::write(&store.path, &invalid)?;
            assert!(matches!(store.load(), Err(SettingsError::Invalid)));
            assert_eq!(std::fs::read_to_string(&store.path)?, invalid);
        }
        Ok(())
    }

    #[test]
    fn invalid_appearance_values_preserve_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let old = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1234\nplayer = \"mpv\"\n";
        for field in ["theme", "poster_size", "reduce_motion", "input"] {
            for value in ["\"unknown\"", "\"Dark\"", "42", "true"] {
                let invalid = format!("{old}{field} = {value}\n");
                std::fs::write(&store.path, &invalid)?;
                assert!(matches!(store.load(), Err(SettingsError::Invalid)));
                assert_eq!(
                    store.save(&Settings::default()),
                    Err(SettingsError::Invalid)
                );
                assert_eq!(std::fs::read_to_string(&store.path)?, invalid);
            }
        }
        Ok(())
    }

    #[test]
    fn subtitle_languages_default_roundtrip_and_normalize() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        assert_eq!(store.load()?.subtitle_languages.codes(), ["en"]);
        let base = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1\nplayer = \"mpv\"\n";
        // Missing key: English.
        std::fs::write(&store.path, base)?;
        assert_eq!(store.load()?.subtitle_languages.codes(), ["en"]);
        // Aliases, case and duplicates normalize on load without rewriting the file.
        let aliased = format!("{base}subtitle_languages = [\"FRE\", \"en\", \"fr\", \"eng\"]\n");
        std::fs::write(&store.path, &aliased)?;
        assert_eq!(store.load()?.subtitle_languages.codes(), ["fr", "en"]);
        assert_eq!(std::fs::read_to_string(&store.path)?, aliased);
        // Save writes the canonical list, and order survives a round trip.
        let settings = Settings {
            subtitle_languages: SubtitleLanguages::new(["es", "pt", "en"])?,
            ..Settings::default()
        };
        store.save(&settings)?;
        let text = std::fs::read_to_string(&store.path)?;
        assert!(text.contains("subtitle_languages = [\"es\", \"pt\", \"en\"]"));
        assert_eq!(
            store.load()?.subtitle_languages,
            settings.subtitle_languages
        );
        Ok(())
    }

    #[test]
    fn invalid_subtitle_languages_preserve_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let base = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1\nplayer = \"mpv\"\n";
        for value in ["[]", "[\"xx\"]", "[\"en\", \"\"]", "\"en\"", "[1]", "true"] {
            let invalid = format!("{base}subtitle_languages = {value}\n");
            std::fs::write(&store.path, &invalid)?;
            assert!(
                matches!(store.load(), Err(SettingsError::Invalid)),
                "{value}"
            );
            assert_eq!(
                store.save(&Settings::default()),
                Err(SettingsError::Invalid)
            );
            assert_eq!(std::fs::read_to_string(&store.path)?, invalid);
        }
        Ok(())
    }

    #[test]
    fn old_v1_defaults_priority_and_legacy_metadata_key_is_ignored()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let old = "version = 1\nindexer = \"peerflix\"\ndebrid = \"all-debrid\"\nmedia_limit_bytes = 1234\nplayer = \"vlc\"\n";
        std::fs::write(&store.path, old)?;
        let settings = store.load()?;
        assert_eq!(settings.metadata_priority, ProviderPriority::default());
        assert_eq!(
            settings.metadata_priority.order(),
            &[ProviderId::Cinemeta, ProviderId::Tmdb]
        );
        assert_eq!(settings.indexer, IndexerKind::Peerflix);
        assert_eq!(settings.player, PlayerChoice::Vlc);
        std::fs::write(&store.path, format!("{old}metadata = \"tmdb\"\n"))?;
        let legacy = store.load()?;
        assert_eq!(legacy.metadata_priority, ProviderPriority::default());
        store.save(&legacy)?;
        assert!(!std::fs::read_to_string(&store.path)?.contains("metadata ="));
        let invalid = format!("{old}tmdb_bearer = \"not-allowed\"\n");
        std::fs::write(&store.path, &invalid)?;
        assert!(store.load().is_err());
        assert!(store.save(&Settings::default()).is_err());
        assert_eq!(std::fs::read_to_string(&store.path)?, invalid);
        Ok(())
    }

    #[test]
    fn provider_priority_roundtrips_and_normalizes() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        let settings = Settings {
            metadata_priority: ProviderPriority::new([ProviderId::Tmdb, ProviderId::Cinemeta]),
            ..Settings::default()
        };
        store.save(&settings)?;
        let text = std::fs::read_to_string(&store.path)?;
        assert!(text.contains("metadata_providers = [\"tmdb\", \"cinemeta\"]"));
        assert!(!text.contains("token"));
        assert_eq!(store.load()?.metadata_priority, settings.metadata_priority);

        let base = "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1\nplayer = \"mpv\"\n";
        for (list, expected) in [
            (
                "[\"tmdb\", \"bogus\", \"tmdb\"]",
                [ProviderId::Tmdb, ProviderId::Cinemeta],
            ),
            ("[]", [ProviderId::Cinemeta, ProviderId::Tmdb]),
            ("[\"bogus\"]", [ProviderId::Cinemeta, ProviderId::Tmdb]),
        ] {
            std::fs::write(&store.path, format!("{base}metadata_providers = {list}\n"))?;
            assert_eq!(store.load()?.metadata_priority.order(), &expected);
        }
        Ok(())
    }

    #[test]
    fn primary_provider_skips_inactive_and_falls_back() {
        let mut settings = Settings::default();
        assert_eq!(settings.primary_provider(true), ProviderId::Cinemeta);
        assert_eq!(settings.primary_provider(false), ProviderId::Cinemeta);
        settings.metadata_priority = ProviderPriority::new([ProviderId::Tmdb]);
        assert_eq!(settings.primary_provider(true), ProviderId::Tmdb);
        assert_eq!(settings.primary_provider(false), ProviderId::Cinemeta);
    }

    #[test]
    fn defaults_and_unicode_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        assert_eq!(store.load()?.media_limit_bytes, 20 * 1024 * 1024 * 1024);
        let settings = Settings {
            player: PlayerChoice::Custom(dir.path().join("播放器 spaces.exe")),
            ..Settings::default()
        };
        store.save(&settings)?;
        assert_eq!(store.load()?.player, settings.player);
        let text = std::fs::read_to_string(&store.path)?;
        assert!(!text.contains("token"));
        Ok(())
    }
    #[test]
    fn invalid_settings_never_reset_and_failed_save_preserves_file()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        store.save(&Settings::default())?;
        let original = std::fs::read(&store.path)?;
        let invalid = Settings {
            media_limit_bytes: 0,
            ..Settings::default()
        };
        assert_eq!(store.save(&invalid), Err(SettingsError::InvalidLimit));
        assert_eq!(std::fs::read(&store.path)?, original);
        std::fs::write(&store.path, "broken = [")?;
        assert!(store.load().is_err());
        assert!(store.save(&Settings::default()).is_err());
        assert_eq!(std::fs::read_to_string(&store.path)?, "broken = [");
        Ok(())
    }
    #[test]
    fn parent_sync_failure_reports_replacement_without_reset()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        store.save(&Settings::default())?;
        let changed = Settings {
            media_limit_bytes: 1234,
            ..Settings::default()
        };
        let result = store.save_with_parent_sync(&changed, |parent| {
            assert_eq!(parent, dir.path());
            // Replacement must have completed before synchronizing its directory.
            assert_eq!(
                store.load().map(|settings| settings.media_limit_bytes),
                Ok(1234)
            );
            Err(std::io::Error::other("injected directory sync failure"))
        });
        assert_eq!(result, Err(SettingsError::DurabilityUncertain));
        assert_eq!(store.load()?.media_limit_bytes, 1234);
        // Retrying a save is explicit; the failure never creates a default config.
        store.save(&changed)?;
        assert_eq!(store.load()?.media_limit_bytes, 1234);
        Ok(())
    }

    #[test]
    fn failed_validation_does_not_sync_or_replace() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&paths(dir.path()))?;
        std::fs::write(&store.path, "broken = [")?;
        let synchronized = std::cell::Cell::new(false);
        let result = store.save_with_parent_sync(&Settings::default(), |_| {
            synchronized.set(true);
            Ok(())
        });
        assert_eq!(result, Err(SettingsError::Invalid));
        assert!(!synchronized.get());
        assert_eq!(std::fs::read_to_string(&store.path)?, "broken = [");
        Ok(())
    }

    #[test]
    fn missing_parent_fails_without_partial_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore {
            path: dir.path().join("missing/settings.toml"),
        };
        assert_eq!(store.save(&Settings::default()), Err(SettingsError::Io));
        assert!(!store.path.exists());
        Ok(())
    }
}

#[cfg(test)]
mod logging_tests {
    use super::*;
    use crate::providers::test_logging::{capture, excludes};

    #[test]
    fn settings_diagnostics_exclude_values_and_malformed_input()
    -> Result<(), Box<dyn std::error::Error>> {
        if !crate::providers::test_logging::isolated(
            module_path!(),
            "settings_diagnostics_exclude_values_and_malformed_input",
        ) {
            return Ok(());
        }

        let root = tempfile::tempdir()?;
        let paths = AppPaths {
            data: root.path().into(),
            config: root.path().into(),
            cache: root.path().into(),
            logs: root.path().join("logs"),
        };
        let store = SettingsStore::open(&paths)?;
        let settings = Settings {
            player: PlayerChoice::Custom(root.path().join("player-path-secret.exe")),
            ..Settings::default()
        };
        let (result, output) = capture(|| {
            store.save(&settings)?;
            std::fs::write(&store.path, "token = 'bearer-secret'\nurl = 'https://cdn.invalid/path?signature=query-secret'\ninvalid toml")
                .map_err(|_| SettingsError::Io)?;
            assert!(matches!(store.load(), Err(SettingsError::Invalid)));
            Ok::<_, SettingsError>(())
        });
        result?;
        assert!(output.contains("Settings saved"));
        assert!(output.contains("settings operation failed"));
        excludes(
            &output,
            &[
                "player-path-secret",
                "bearer-secret",
                "query-secret",
                "signature=",
                "invalid toml",
            ],
        );
        Ok(())
    }
}

#[cfg(test)]
mod stream_preference_tests {
    use super::*;
    #[test]
    fn stream_preferences_round_trip_and_visit_fallback() -> Result<(), Box<dyn std::error::Error>>
    {
        let settings = Settings {
            indexer: IndexerKind::Peerflix,
            streams: StreamPreferences {
                quality: StreamQuality::Hd,
                sort: StreamSort::Size,
                account_only: true,
                range: FacetSet::default().with(RangeFacet::DolbyVision),
                codec: FacetSet::default()
                    .with(CodecFacet::Hevc)
                    .with(CodecFacet::Av1),
                audio: FacetSet::default().with(AudioFacet::Atmos),
                size_cap: SizeCap::Gib15,
                hide_packs: true,
            },
            ..Settings::default()
        };
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&AppPaths {
            data: dir.path().into(),
            config: dir.path().into(),
            cache: dir.path().into(),
            logs: dir.path().join("logs"),
        })?;
        store.save(&settings)?;
        assert_eq!(store.load()?.streams, settings.streams);
        let text = toml::to_string(&Document::from_settings(&settings)?)?;
        let loaded = toml::from_str::<Document>(&text)?.into_settings()?;
        assert_eq!(loaded.indexer, IndexerKind::Peerflix);
        assert_eq!(loaded.streams, settings.streams);
        assert_eq!(
            loaded.streams.quality.for_visit(|_| false),
            StreamQuality::All
        );
        assert_eq!(loaded.streams.quality, StreamQuality::Hd);
        assert_eq!(
            loaded.streams.quality.for_visit(|_| true),
            StreamQuality::Hd
        );
        Ok(())
    }

    fn load_streams(text: &str) -> Result<StreamPreferences, SettingsError> {
        let document = format!(
            "version = 1\nindexer = \"torrentio\"\ndebrid = \"real-debrid\"\nmedia_limit_bytes = 1073741824\nplayer = \"embedded-mpv\"\n{text}"
        );
        toml::from_str::<Document>(&document)
            .map_err(|_| SettingsError::Invalid)?
            .into_settings()
            .map(|s| s.streams)
    }

    #[test]
    fn missing_stream_keys_take_defaults() -> Result<(), SettingsError> {
        assert_eq!(load_streams("")?, StreamPreferences::default());
        assert_eq!(StreamPreferences::default().sort, StreamSort::Suggested);
        // A file written before the facets existed keeps its choices.
        let old =
            load_streams("[streams]\nquality = \"hd\"\nsort = \"seeders\"\naccount_only = true\n")?;
        assert_eq!(old.sort, StreamSort::Seeders);
        assert_eq!(old.quality, StreamQuality::Hd);
        assert!(old.range.is_empty() && old.codec.is_empty() && old.audio.is_empty());
        assert_eq!(old.size_cap, SizeCap::Any);
        assert!(!old.hide_packs);
        Ok(())
    }

    #[test]
    fn facet_lists_normalize_on_load_and_unknown_values_are_invalid() -> Result<(), SettingsError> {
        let loaded = load_streams(
            "[streams]\ncodec = [\"HEVC\", \"hevc\", \" av1 \"]\nrange = [\"Dolby-Vision\"]\naudio = []\nsize_cap = \"5gib\"\nsort = \"smallest\"\n",
        )?;
        assert_eq!(
            loaded.codec,
            FacetSet::default()
                .with(CodecFacet::Hevc)
                .with(CodecFacet::Av1)
        );
        assert!(loaded.range.contains(RangeFacet::DolbyVision));
        assert_eq!(loaded.size_cap, SizeCap::Gib5);
        assert_eq!(loaded.sort.order(), SortOrder::Smallest);
        assert_eq!(loaded.advanced_count(), 4);
        assert_eq!(loaded.without_advanced().advanced_count(), 0);
        for bad in [
            "[streams]\ncodec = [\"h266\"]\n",
            "[streams]\nrange = [\"sdr\"]\n",
            "[streams]\nsize_cap = \"9gib\"\n",
            "[streams]\nsort = \"newest\"\n",
            "[streams]\nlanguages = [\"en\"]\n",
        ] {
            assert_eq!(load_streams(bad), Err(SettingsError::Invalid), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn invalid_stream_facets_preserve_the_file() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = SettingsStore::open(&AppPaths {
            data: dir.path().into(),
            config: dir.path().into(),
            cache: dir.path().into(),
            logs: dir.path().join("logs"),
        })?;
        store.save(&Settings::default())?;
        let text = std::fs::read_to_string(&store.path)?;
        let bad = text.replace("codec = []", "codec = [\"h266\"]");
        assert_ne!(bad, text);
        std::fs::write(&store.path, &bad)?;
        assert!(matches!(store.load(), Err(SettingsError::Invalid)));
        assert!(store.save(&Settings::default()).is_err());
        assert_eq!(std::fs::read_to_string(&store.path)?, bad);
        Ok(())
    }
}
