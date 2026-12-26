//! Provider-independent personal library policy. Times are UTC Unix milliseconds.
use crate::{MediaKind, shelves::Shelf};

macro_rules! canonical_id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
        pub struct $name(i64);
        impl $name {
            pub const fn new(value: i64) -> Option<Self> {
                if value > 0 { Some(Self(value)) } else { None }
            }
            pub const fn get(self) -> i64 {
                self.0
            }
        }
    };
}
canonical_id!(TitleId);
canonical_id!(EpisodeId);
canonical_id!(SeasonId);
canonical_id!(CollectionId);

/// A named set of titles the user filled. Built-ins always exist and are found
/// by key; their labels live in the UI.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum CollectionKey {
    Watchlist,
    Favorites,
    Custom(CollectionId),
}
impl CollectionKey {
    pub const fn custom(self) -> Option<CollectionId> {
        match self {
            Self::Custom(id) => Some(id),
            _ => None,
        }
    }
}

/// Longest name of a custom collection, in characters.
pub const COLLECTION_NAME_MAX: usize = 60;

/// The stored form of a collection name: trimmed, one line, bounded. `None`
/// when nothing usable is left.
pub fn collection_name(input: &str) -> Option<String> {
    let name = input.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()
        && name.chars().count() <= COLLECTION_NAME_MAX
        && !name.chars().any(char::is_control))
    .then_some(name)
}

/// Tabs of My Kinema that a custom collection must not be confused with.
pub const RESERVED_COLLECTION_NAMES: [&str; 4] = ["Overview", "All", "Watchlist", "Favorites"];
pub fn reserved_collection_name(name: &str) -> bool {
    RESERVED_COLLECTION_NAMES
        .iter()
        .any(|reserved| same_collection_name(reserved, name))
}

/// Whether two names are the same to the user: case is ignored in any script.
pub fn same_collection_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LibraryKind {
    #[default]
    All,
    Movies,
    Series,
}
impl LibraryKind {
    /// The media kinds this choice covers, Movies first.
    pub const fn kinds(self) -> &'static [MediaKind] {
        match self {
            Self::All => &[MediaKind::Movie, MediaKind::Series],
            Self::Movies => &[MediaKind::Movie],
            Self::Series => &[MediaKind::Series],
        }
    }
    pub fn accepts(self, kind: MediaKind) -> bool {
        matches!(
            (self, kind),
            (Self::All, _) | (Self::Movies, MediaKind::Movie) | (Self::Series, MediaKind::Series)
        )
    }
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum WatchFilter {
    #[default]
    Any,
    Unwatched,
    InProgress,
    Watched,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LibrarySort {
    /// The shelf's own order, or what fits the user's interest these days.
    #[default]
    Smart,
    LastWatched,
    RecentlyAdded,
    Title,
    NewestRelease,
}
/// Which titles a My Kinema grid lists.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum LibrarySource {
    /// Every title in a collection or in the watch history.
    #[default]
    All,
    Shelf(Shelf),
    Collection(CollectionKey),
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LibraryQuery {
    pub source: LibrarySource,
    pub kind: LibraryKind,
    pub search: String,
    pub status: WatchFilter,
    pub sort: LibrarySort,
    pub offset: usize,
    /// Clamped to 1..=500 by persistence.
    pub limit: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WatchState {
    pub watched: bool,
    pub updated_at: i64,
}
/// Absence is unwatched, but does not override explicit state during merges.
pub fn reconcile_watch(a: Option<WatchState>, b: Option<WatchState>) -> Option<WatchState> {
    match (a, b) {
        (None, value) | (value, None) => value,
        (Some(a), Some(b)) => Some(if a.updated_at > b.updated_at {
            a
        } else if b.updated_at > a.updated_at {
            b
        } else {
            WatchState {
                watched: a.watched && b.watched,
                updated_at: a.updated_at,
            }
        }),
    }
}
pub fn next_watch_timestamp(wall: i64, last: i64) -> Option<i64> {
    if wall < 0 || last < 0 {
        return None;
    }
    Some(wall.max(last.checked_add(1)?))
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShowSummary {
    pub watched: usize,
    pub total: usize,
    pub complete: bool,
}
impl ShowSummary {
    pub fn status(self) -> Option<WatchFilter> {
        if !self.complete || self.total == 0 || self.watched > self.total {
            return None;
        }
        Some(if self.watched == 0 {
            WatchFilter::Unwatched
        } else if self.watched == self.total {
            WatchFilter::Watched
        } else {
            WatchFilter::InProgress
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conservative_completion() {
        assert_eq!(
            ShowSummary {
                watched: 0,
                total: 0,
                complete: true
            }
            .status(),
            None
        );
        assert_eq!(
            ShowSummary {
                watched: 3,
                total: 3,
                complete: false
            }
            .status(),
            None
        );
        assert_eq!(
            ShowSummary {
                watched: 1,
                total: 3,
                complete: true
            }
            .status(),
            Some(WatchFilter::InProgress)
        );
    }
    #[test]
    fn collection_names_are_one_clean_line() {
        assert_eq!(
            collection_name("  Horror \n night "),
            Some("Horror night".into())
        );
        assert_eq!(collection_name(" \t "), None);
        assert_eq!(collection_name("a\u{7}b"), None);
        assert!(collection_name(&"é".repeat(COLLECTION_NAME_MAX)).is_some());
        assert_eq!(collection_name(&"é".repeat(COLLECTION_NAME_MAX + 1)), None);
        assert!(same_collection_name("ÉTÉ", "été"));
        assert!(!same_collection_name("Horror", "Horror night"));
        assert!(reserved_collection_name("watchlist") && !reserved_collection_name("Watch"));
    }
    #[test]
    fn merge_and_clock() {
        let a = WatchState {
            watched: true,
            updated_at: 10,
        };
        let b = WatchState {
            watched: false,
            updated_at: 10,
        };
        assert_eq!(reconcile_watch(Some(a), Some(b)), Some(b));
        assert_eq!(reconcile_watch(None, Some(b)), Some(b));
        assert_eq!(next_watch_timestamp(2, 10), Some(11));
        assert_eq!(next_watch_timestamp(10, 10), Some(11));
        assert_eq!(next_watch_timestamp(12, 10), Some(12));
        assert_eq!(next_watch_timestamp(2, i64::MAX), None);
        assert!(TitleId::new(0).is_none());
    }
}
