//! Portable personal-record export: a versioned JSON document of collections,
//! watched state and progress checkpoints.
//!
//! Every record is keyed by **external identifiers** (IMDb/TMDB) and, for
//! episodes, by the series identity plus season and episode numbers. Local row
//! IDs never appear. The document carries no credentials, URLs, file paths,
//! release names or provider file identities. Times are UTC Unix milliseconds.
use crate::MediaKind;
use crate::catalog_normalized::ExternalIdentifier;
use crate::library::WatchState;
use serde::{Deserialize, Serialize};

/// Value of the document's `format` field.
pub const EXPORT_FORMAT: &str = "kinema-library";
/// The only document version this build writes and reads.
pub const EXPORT_VERSION: u32 = 3;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryExport {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    /// The user's own collections, also when they are empty. Built-in ones
    /// always exist.
    pub collections: Vec<ExportCollection>,
    pub items: Vec<ExportItem>,
    /// Personal records left out because their title has no valid external ID.
    pub skipped: SkippedCounts,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkippedCounts {
    pub titles: u64,
    pub episodes: u64,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportKind {
    Movie,
    Series,
}
impl From<MediaKind> for ExportKind {
    fn from(kind: MediaKind) -> Self {
        match kind {
            MediaKind::Movie => Self::Movie,
            MediaKind::Series => Self::Series,
        }
    }
}

/// At least one is present in a valid document.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportIds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imdb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tmdb: Option<String>,
}
impl ExportIds {
    fn is_valid(&self) -> bool {
        let valid = |namespace: &str, value: &Option<String>| {
            value.as_ref().is_none_or(|id| {
                ExternalIdentifier {
                    namespace: namespace.into(),
                    external_id: id.clone(),
                }
                .valid()
            })
        };
        (self.imdb.is_some() || self.tmdb.is_some())
            && valid("imdb", &self.imdb)
            && valid("tmdb", &self.tmdb)
    }
    /// Ordering key: IMDb text, then TMDB numerically.
    fn sort_key(&self) -> (Option<&str>, Option<u64>) {
        (
            self.imdb.as_deref(),
            self.tmdb.as_deref().and_then(|id| id.parse().ok()),
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportCollection {
    pub name: String,
    pub created_at: i64,
}

/// A collection by built-in key or by name, which is unique ignoring case.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportCollectionRef {
    Watchlist,
    Favorites,
    Custom(String),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportMembership {
    pub collection: ExportCollectionRef,
    pub added_at: i64,
}

/// Removed from Continue watching until there is newer activity.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportHidden {
    pub hidden_at: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportDismissal {
    pub dismissed_at: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportWatched {
    pub watched: bool,
    /// Time of the last watched/unwatched mutation; merges keep the newest.
    pub updated_at: i64,
}
impl From<WatchState> for ExportWatched {
    fn from(state: WatchState) -> Self {
        Self {
            watched: state.watched,
            updated_at: state.updated_at,
        }
    }
}

/// A resume checkpoint. The position depends on the release that was played,
/// so `duration_ms` travels with it for an importer to judge compatibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportProgress {
    pub position_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportItem {
    pub kind: ExportKind,
    pub ids: ExportIds,
    /// Built-in collections first, then by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<ExportMembership>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continue_hidden: Option<ExportHidden>,
    /// "Not interested" in Discover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed: Option<ExportDismissal>,
    /// Movies only; series status is derived from episodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watched: Option<ExportWatched>,
    /// Movies only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<ExportProgress>,
    /// Series only, ordered by season then episode number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<ExportEpisode>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportEpisode {
    pub season: u32,
    pub episode: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watched: Option<ExportWatched>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<ExportProgress>,
}
impl ExportEpisode {
    fn has_records(&self) -> bool {
        self.watched.is_some() || self.progress.is_some()
    }
}

/// One title's personal records as read from storage, before identity checks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExportSource {
    pub kind: MediaKind,
    pub identifiers: Vec<ExternalIdentifier>,
    pub collections: Vec<ExportMembership>,
    pub hidden_at: Option<i64>,
    pub dismissed_at: Option<i64>,
    pub watched: Option<WatchState>,
    pub progress: Option<ExportProgress>,
    pub episodes: Vec<ExportEpisode>,
}

/// Counts for the user-facing outcome.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ExportSummary {
    pub titles: u64,
    pub episodes: u64,
    pub skipped: SkippedCounts,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportParseError {
    Malformed,
    WrongFormat,
    UnsupportedVersion,
    /// An item has no valid external identifier.
    InvalidIdentity,
}
impl std::fmt::Display for ExportParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Malformed => "The file is not a readable Kinema library export.",
            Self::WrongFormat => "The file is not a Kinema library export.",
            Self::UnsupportedVersion => "This library export version is not supported.",
            Self::InvalidIdentity => "The library export contains an item without a valid ID.",
        })
    }
}
impl std::error::Error for ExportParseError {}

impl LibraryExport {
    /// Builds a deterministic document. Invalid identifiers are dropped; a
    /// title left with none is counted in `skipped` (with its episodes), never
    /// silently lost. Sources with no personal records are ignored.
    pub fn build(
        exported_at: i64,
        mut collections: Vec<ExportCollection>,
        sources: impl IntoIterator<Item = ExportSource>,
    ) -> Self {
        collections.sort_by(|a, b| a.name.cmp(&b.name));
        let mut items = Vec::new();
        let mut skipped = SkippedCounts::default();
        for mut source in sources {
            let mut episodes = source
                .episodes
                .into_iter()
                .filter(ExportEpisode::has_records)
                .collect::<Vec<_>>();
            let movie = source.kind == MediaKind::Movie;
            let watched = source.watched.filter(|_| movie).map(ExportWatched::from);
            let progress = source.progress.filter(|_| movie);
            if movie {
                episodes.clear();
            }
            if source.collections.is_empty()
                && source.hidden_at.is_none()
                && source.dismissed_at.is_none()
                && watched.is_none()
                && progress.is_none()
                && episodes.is_empty()
            {
                continue;
            }
            let ids = pick_ids(source.identifiers);
            if !ids.is_valid() {
                skipped.titles += 1;
                skipped.episodes += episodes.len() as u64;
                continue;
            }
            episodes.sort_by_key(|e| (e.season, e.episode));
            episodes.dedup_by_key(|e| (e.season, e.episode));
            source
                .collections
                .sort_by(|a, b| a.collection.cmp(&b.collection));
            items.push(ExportItem {
                kind: source.kind.into(),
                ids,
                collections: source.collections,
                continue_hidden: source.hidden_at.map(|hidden_at| ExportHidden { hidden_at }),
                dismissed: source
                    .dismissed_at
                    .map(|dismissed_at| ExportDismissal { dismissed_at }),
                watched,
                progress,
                episodes,
            });
        }
        items.sort_by(|a, b| (a.kind, a.ids.sort_key()).cmp(&(b.kind, b.ids.sort_key())));
        Self {
            format: EXPORT_FORMAT.into(),
            version: EXPORT_VERSION,
            exported_at,
            collections,
            items,
            skipped,
        }
    }

    pub fn summary(&self) -> ExportSummary {
        ExportSummary {
            titles: self.items.len() as u64,
            episodes: self.items.iter().map(|i| i.episodes.len() as u64).sum(),
            skipped: self.skipped,
        }
    }

    /// Pretty-printed UTF-8 JSON with a trailing newline.
    pub fn to_json(&self) -> Result<Vec<u8>, ExportParseError> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|_| ExportParseError::Malformed)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    /// Reads and validates a document of this format and version.
    pub fn from_json(bytes: &[u8]) -> Result<Self, ExportParseError> {
        #[derive(Deserialize)]
        struct Header {
            format: String,
            version: u32,
        }
        let header: Header =
            serde_json::from_slice(bytes).map_err(|_| ExportParseError::Malformed)?;
        if header.format != EXPORT_FORMAT {
            return Err(ExportParseError::WrongFormat);
        }
        if header.version != EXPORT_VERSION {
            return Err(ExportParseError::UnsupportedVersion);
        }
        let document: Self =
            serde_json::from_slice(bytes).map_err(|_| ExportParseError::Malformed)?;
        if document.items.iter().any(|item| !item.ids.is_valid()) {
            return Err(ExportParseError::InvalidIdentity);
        }
        Ok(document)
    }
}

/// One ID per namespace, independent of input order: storage allows one per
/// title and namespace, but if several arrive the smallest (IMDb by text,
/// TMDB numerically) wins, so the document stays deterministic.
fn pick_ids(identifiers: Vec<ExternalIdentifier>) -> ExportIds {
    let mut ids = ExportIds::default();
    for identifier in identifiers.into_iter().filter(ExternalIdentifier::valid) {
        let ExternalIdentifier {
            namespace,
            external_id,
        } = identifier;
        match namespace.as_str() {
            "imdb" if ids.imdb.as_ref().is_none_or(|kept| external_id < *kept) => {
                ids.imdb = Some(external_id);
            }
            "tmdb"
                if ids.tmdb.as_ref().is_none_or(|kept| {
                    external_id.parse::<u64>().ok() < kept.parse::<u64>().ok()
                }) =>
            {
                ids.tmdb = Some(external_id);
            }
            _ => {}
        }
    }
    ids
}

/// Suggested file name for an export made at `now_ms`, e.g.
/// `kinema-library-2026-11-30.json` (UTC date).
pub fn export_file_name(now_ms: i64) -> String {
    let (year, month, day) = civil_date(now_ms.max(0).div_euclid(86_400_000));
    format!("kinema-library-{year:04}-{month:02}-{day:02}.json")
}

/// Days since 1970-01-01 to a proleptic Gregorian (year, month, day).
fn civil_date(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
#[path = "library_export_tests.rs"]
mod tests;
