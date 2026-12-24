//! Pure My Kinema policy for Browse: scope, tabs, filters, card faces, per-scope view context,
//! personal-state projection and focus after a card leaves the result set.
use crate::{
    controllers::coordinator::{PersonalLoad, PersonalView},
    ui::blocks::state_toggle::ToggleStatus,
};
use gpui::SharedString;
use kinema_core::{
    MediaKind,
    library::{CollectionKey, LibraryKind, LibraryQuery, LibrarySort, LibrarySource, WatchFilter},
    shelves::{DAY_MS, Placement, Shelf},
};

/// Titles requested per grid page.
pub(crate) const PAGE_SIZE: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scope {
    Discover,
    #[default]
    Browse,
    MyKinema,
}
impl Scope {
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Discover => 0,
            Self::Browse => 1,
            Self::MyKinema => 2,
        }
    }
    /// Browse search covers both kinds, whatever the kind control shows.
    /// Discover has no search of its own: typing opens Browse.
    pub(crate) fn search_placeholder(self) -> &'static str {
        match self {
            Self::MyKinema => "Search My Kinema…",
            Self::Discover | Self::Browse => "Search movies and series…",
        }
    }
}

/// The tabs of My Kinema.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Tab {
    /// One row per shelf.
    #[default]
    Overview,
    /// Every title of one source.
    Grid(LibrarySource),
}
impl Tab {
    pub(crate) fn source(self) -> Option<LibrarySource> {
        match self {
            Self::Overview => None,
            Self::Grid(source) => Some(source),
        }
    }
    /// Where "See all" of a shelf leads. The Watchlist has its own tab.
    pub(crate) fn of_shelf(shelf: Shelf) -> Self {
        Self::Grid(match shelf {
            Shelf::Watchlist => LibrarySource::Collection(CollectionKey::Watchlist),
            shelf => LibrarySource::Shelf(shelf),
        })
    }
}
pub(crate) fn shelf_label(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Continue => "Continue watching",
        Shelf::Watchlist => "Watchlist",
        Shelf::CaughtUp => "Caught up",
        Shelf::PickUpAgain => "Pick up again",
        Shelf::Watched => "Watched",
    }
}

/// What a card says about where the user stands with its title.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CardFace {
    pub caption: SharedString,
    pub progress: Option<f32>,
    /// It has something to play next, and can be removed from there.
    pub continues: bool,
}
pub(crate) fn card_face(placement: &Placement, now: i64) -> CardFace {
    let Some(next) = placement.next else {
        return CardFace {
            caption: placement
                .next_air_day
                .map(|day| air_label(day, now.div_euclid(DAY_MS)))
                .unwrap_or_default()
                .into(),
            ..CardFace::default()
        };
    };
    let position = next.position.filter(|position| position.at_ms > 0);
    let left = position.and_then(|position| {
        let left = position.duration_ms?.checked_sub(position.at_ms)?;
        (left > 0).then(|| format!("{} min left", (left / 60_000).max(1)))
    });
    let detail = if next.new_episode && position.is_none() {
        Some("New".to_owned())
    } else {
        left
    };
    let episode = next
        .episode
        .map(|(season, number)| format!("S{season} E{number}"));
    CardFace {
        caption: [episode, detail]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
            .into(),
        progress: position.and_then(|position| {
            let duration = position.duration_ms.filter(|duration| *duration > 0)?;
            Some((position.at_ms as f32 / duration as f32).clamp(0., 1.))
        }),
        continues: true,
    }
}
/// When the next episode airs: a weekday within a week, else a date.
fn air_label(day: i64, today: i64) -> String {
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    match day - today {
        1 => return "Tomorrow".into(),
        // Day 0 was a Thursday.
        2..=6 => return WEEKDAYS[(day + 4).rem_euclid(7) as usize].into(),
        _ => {}
    }
    let (year, month, date) = civil(day);
    let label = format!("{date} {}", MONTHS[month - 1]);
    if civil(today).0 == year {
        label
    } else {
        format!("{label} {year}")
    }
}
/// Year, month (from 1) and day of a day number since 1970-01-01.
fn civil(day: i64) -> (i64, usize, i64) {
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (
        year + era * 400 + i64::from(month <= 2),
        month as usize,
        date,
    )
}

/// Grid controls of My Kinema; Browse keeps its own provider kind/sort in the coordinator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LibraryFilters {
    pub kind: LibraryKind,
    pub status: WatchFilter,
    pub sort: LibrarySort,
}
impl LibraryFilters {
    pub(crate) fn kind_options() -> Vec<(LibraryKind, SharedString)> {
        vec![
            (LibraryKind::All, "All".into()),
            (LibraryKind::Movies, "Movies".into()),
            (LibraryKind::Series, "Series".into()),
        ]
    }
    /// In progress applies to every kind: movies with an unwatched checkpoint
    /// and shows with a checkpoint or partial watched totals.
    pub(crate) fn status_options(_kind: LibraryKind) -> Vec<(WatchFilter, SharedString)> {
        vec![
            (WatchFilter::Any, "Any status".into()),
            (WatchFilter::Unwatched, "Unwatched".into()),
            (WatchFilter::InProgress, "In progress".into()),
            (WatchFilter::Watched, "Watched".into()),
        ]
    }
    pub(crate) fn sort_options(source: LibrarySource) -> Vec<(LibrarySort, SharedString)> {
        let smart = match source {
            LibrarySource::Collection(_) => "Suggested",
            LibrarySource::All => "Recent activity",
            LibrarySource::Shelf(_) => "Up next",
        };
        vec![
            (LibrarySort::Smart, smart.into()),
            (LibrarySort::LastWatched, "Last watched".into()),
            (LibrarySort::RecentlyAdded, "Recently added".into()),
            (LibrarySort::Title, "Title A–Z".into()),
            (LibrarySort::NewestRelease, "Newest".into()),
        ]
    }
    pub(crate) fn set_kind(&mut self, kind: LibraryKind) {
        self.kind = kind;
    }
    pub(crate) fn query(&self, source: LibrarySource, search: &str) -> LibraryQuery {
        LibraryQuery {
            source,
            kind: self.kind,
            search: search.trim().to_owned(),
            status: self.status,
            sort: self.sort,
            offset: 0,
            limit: PAGE_SIZE,
        }
    }
    pub(crate) fn is_filtered(&self, search: &str) -> bool {
        self.kind != LibraryKind::All
            || self.status != WatchFilter::Any
            || !search.trim().is_empty()
    }
}

/// What a scope remembers while the other one (or Detail) is showing.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ScopeContext {
    pub search: String,
    pub selected: Option<String>,
    /// First visible grid row.
    pub scroll_row: usize,
    /// A card had focus, so Back should return focus to it rather than the grid.
    pub card_focused: bool,
}

/// Watchlist state for a card's bookmark; unknown is never presented as unsaved.
pub(crate) fn membership_status(view: &PersonalView) -> ToggleStatus {
    match &view.state {
        PersonalLoad::Loading => ToggleStatus::Loading,
        PersonalLoad::Failed(_) => ToggleStatus::Failed,
        PersonalLoad::Ready(title) => ToggleStatus::Known {
            on: title.is_in(CollectionKey::Watchlist),
            pending: view.pending,
        },
    }
}
/// Movie watched value; `None` while unknown or failed (never "unwatched").
pub(crate) fn movie_watched(view: &PersonalView) -> Option<bool> {
    match &view.state {
        PersonalLoad::Ready(title) if title.kind == MediaKind::Movie => {
            Some(title.movie_watch.is_some_and(|w| w.watched))
        }
        _ => None,
    }
}

/// Where focus goes when the focused card at `removed` leaves a list that now
/// holds `remaining` cards: the next card, else the previous, else the empty state.
pub(crate) fn focus_after_removal(removed: usize, remaining: usize) -> Option<usize> {
    match remaining {
        0 => None,
        n => Some(removed.min(n - 1)),
    }
}

/// Position the focused key now occupies; falls back per [`focus_after_removal`]
/// using its old index when the key was filtered out.
pub(crate) fn refocus(old_keys: &[String], new_keys: &[String], focused: &str) -> Option<usize> {
    if let Some(i) = new_keys.iter().position(|k| k == focused) {
        return Some(i);
    }
    let old = old_keys.iter().position(|k| k == focused)?;
    // Prefer the first surviving successor so "next card" is stable across removals.
    old_keys[old + 1..]
        .iter()
        .find_map(|k| new_keys.iter().position(|n| n == k))
        .or_else(|| focus_after_removal(old, new_keys.len()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::catalog::library::Collected;
    use crate::controllers::coordinator::PersonalTitle;
    use kinema_core::library::{TitleId, WatchState};
    use kinema_core::shelves::{NextUp, Position, day_of};

    fn view(state: PersonalLoad<PersonalTitle>, pending: bool) -> PersonalView {
        PersonalView { state, pending }
    }
    fn title(added: Option<i64>, kind: MediaKind, watched: Option<bool>) -> PersonalTitle {
        PersonalTitle {
            dismissed: false,
            title_id: TitleId::new(1).unwrap(),
            kind,
            collections: added
                .map(|added_at| Collected {
                    key: CollectionKey::Watchlist,
                    added_at,
                })
                .into_iter()
                .collect(),
            has_resume: false,
            playback_progress: None,
            movie_watch: watched.map(|watched| WatchState {
                watched,
                updated_at: 1,
            }),
            show_summary: None,
        }
    }
    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn unknown_is_not_unsaved_or_unwatched() {
        let loading = view(PersonalLoad::Loading, false);
        assert_eq!(membership_status(&loading), ToggleStatus::Loading);
        assert_eq!(movie_watched(&loading), None);
        let failed = view(PersonalLoad::Failed("db".into()), false);
        assert_eq!(membership_status(&failed), ToggleStatus::Failed);
        assert_eq!(movie_watched(&failed), None);
    }

    #[test]
    fn ready_state_projects_membership_and_watch() {
        let saved = view(
            PersonalLoad::Ready(title(Some(5), MediaKind::Movie, Some(true))),
            true,
        );
        assert_eq!(
            membership_status(&saved),
            ToggleStatus::Known {
                on: true,
                pending: true
            }
        );
        assert_eq!(movie_watched(&saved), Some(true));
        let absent = view(
            PersonalLoad::Ready(title(None, MediaKind::Movie, None)),
            false,
        );
        assert_eq!(
            membership_status(&absent),
            ToggleStatus::Known {
                on: false,
                pending: false
            }
        );
        assert_eq!(movie_watched(&absent), Some(false));
        let show = view(
            PersonalLoad::Ready(title(Some(1), MediaKind::Series, None)),
            false,
        );
        assert_eq!(movie_watched(&show), None);
    }

    #[test]
    fn in_progress_is_offered_and_kept_for_every_kind() {
        let mut f = LibraryFilters {
            status: WatchFilter::InProgress,
            ..Default::default()
        };
        for kind in [LibraryKind::All, LibraryKind::Movies, LibraryKind::Series] {
            f.set_kind(kind);
            assert_eq!(f.status, WatchFilter::InProgress);
            assert!(
                LibraryFilters::status_options(kind)
                    .iter()
                    .any(|(s, _)| *s == WatchFilter::InProgress)
            );
        }
    }

    #[test]
    fn query_defaults_and_trims_search() {
        let q = LibraryFilters::default().query(LibrarySource::All, "  dune ");
        assert_eq!(q.search, "dune");
        assert_eq!(q.sort, LibrarySort::Smart);
        assert_eq!((q.offset, q.limit), (0, PAGE_SIZE));
        assert!(!LibraryFilters::default().is_filtered("  "));
        assert!(LibraryFilters::default().is_filtered("x"));
    }

    #[test]
    fn cards_say_what_is_next() {
        let next = |episode, position, new_episode| Placement {
            next: Some(NextUp {
                episode,
                position,
                new_episode,
            }),
            ..Placement::default()
        };
        let position = |at_ms, duration_ms| {
            Some(Position {
                at_ms,
                duration_ms,
                updated_at: 1,
            })
        };
        let face = card_face(
            &next(None, position(60_000 * 72, Some(60_000 * 120)), false),
            0,
        );
        assert_eq!(
            (face.caption.as_ref(), face.progress),
            ("48 min left", Some(0.6))
        );
        assert!(face.continues);
        let face = card_face(&next(Some((2, 4)), None, true), 0);
        assert_eq!(
            (face.caption.as_ref(), face.progress),
            ("S2 E4 · New", None)
        );
        let face = card_face(&next(Some((2, 4)), position(5, None), false), 0);
        assert_eq!((face.caption.as_ref(), face.progress), ("S2 E4", None));
        assert_eq!(card_face(&Placement::default(), 0), CardFace::default());
    }

    #[test]
    fn air_dates_read_like_a_calendar() {
        let day = |date| day_of(date).unwrap();
        let today = day("2026-12-24");
        assert_eq!(air_label(day("2026-12-25"), today), "Tomorrow");
        assert_eq!(air_label(day("2026-12-28"), today), "Mon");
        assert_eq!(air_label(day("2026-12-31"), today), "31 Dec");
        assert_eq!(air_label(day("2027-02-28"), today), "28 Feb 2027");
        assert_eq!(civil(day("2028-02-29")), (2028, 2, 29));
        assert_eq!(civil(0), (1970, 1, 1));
    }

    #[test]
    fn focus_prefers_next_then_previous_then_empty() {
        assert_eq!(focus_after_removal(1, 3), Some(1));
        assert_eq!(focus_after_removal(2, 2), Some(1));
        assert_eq!(focus_after_removal(0, 0), None);
        let old = keys(&["a", "b", "c"]);
        assert_eq!(refocus(&old, &keys(&["a", "c"]), "b"), Some(1));
        assert_eq!(refocus(&old, &keys(&["a", "b"]), "c"), Some(1));
        assert_eq!(refocus(&old, &keys(&["a", "b", "c"]), "b"), Some(1));
        assert_eq!(refocus(&old, &[], "b"), None);
        assert_eq!(refocus(&old, &keys(&["a"]), "zzz"), None);
    }
}
