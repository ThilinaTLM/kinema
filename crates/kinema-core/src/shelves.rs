//! My Kinema: which shelf a title is on, what to watch next, and the order.
//!
//! Shelves are derived from collections and watch history, never stored. Every
//! function is pure and takes the time, so the same data always gives the same
//! page. Times are UTC Unix milliseconds and days are days since the epoch.
//!
//! Callers pass only what they know: an unknown air date is `None`, and an
//! episode or season without a row is left out.
use crate::watch_progress::{EpisodeMark, latest_resume, next_up};
use std::cmp::Reverse;

pub const DAY_MS: i64 = 86_400_000;
/// A position saved sooner than this after the watched mark belongs to the
/// same viewing (credits, seeking back to a scene), not to a rewatch.
pub const REWATCH_GAP_MS: i64 = 6 * 60 * 60 * 1000;
/// A rewatch leaves Continue watching after this long without activity.
pub const REWATCH_DAYS: i64 = 14;
/// Older titles leave Continue watching for "Pick up again".
pub const STALLED_DAYS: i64 = 60;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Shelf {
    Continue,
    Watchlist,
    CaughtUp,
    /// Like `Continue`, but nothing happened for [`STALLED_DAYS`].
    PickUpAgain,
    Watched,
}
impl Shelf {
    /// In page order.
    pub const ALL: [Self; 5] = [
        Self::Continue,
        Self::Watchlist,
        Self::CaughtUp,
        Self::PickUpAgain,
        Self::Watched,
    ];
}

/// A saved position. Zero is the start, so it is no activity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub at_ms: i64,
    pub duration_ms: Option<i64>,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ViewingFacts {
    /// When it was marked watched; `None` when it is not watched.
    pub watched_at: Option<i64>,
    pub position: Option<Position>,
}
impl ViewingFacts {
    fn started(self) -> Option<Position> {
        self.position.filter(|position| position.at_ms > 0)
    }
    pub fn last_activity(self) -> Option<i64> {
        self.watched_at
            .max(self.started().map(|position| position.updated_at))
    }
    /// Watched before, and stopped partway through a later viewing.
    fn rewatch(self, now: i64) -> Option<Position> {
        let watched_at = self.watched_at?;
        let position = self.started()?;
        let duration = i128::from(position.duration_ms?);
        let at = i128::from(position.at_ms);
        (position.updated_at.saturating_sub(watched_at) >= REWATCH_GAP_MS
            && at * 20 >= duration
            && at * 10 < duration * 9
            && now.saturating_sub(position.updated_at) < REWATCH_DAYS * DAY_MS)
            .then_some(position)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SeasonFacts {
    pub number: u32,
    /// Advertised episodes; zero when unknown.
    pub episodes: u32,
    pub air_day: Option<i64>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EpisodeFacts {
    pub season: u32,
    pub number: u32,
    pub air_day: Option<i64>,
    pub viewing: ViewingFacts,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum History {
    Movie(ViewingFacts),
    Series {
        /// The provider says that no more episodes will come.
        ended: bool,
        seasons: Vec<SeasonFacts>,
        episodes: Vec<EpisodeFacts>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TitleFacts {
    pub in_watchlist: bool,
    /// When the user removed it from Continue watching.
    pub hidden_at: Option<i64>,
    pub history: History,
}

/// What a play button on the card would play.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NextUp {
    /// Season and number; `None` for a movie, or when the listing is too
    /// incomplete to name the episode.
    pub episode: Option<(u32, u32)>,
    /// Where it resumes.
    pub position: Option<Position>,
    /// It aired after the user's last activity.
    pub new_episode: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Placement {
    pub shelf: Option<Shelf>,
    /// The latest watched mark or saved position.
    pub last_activity: Option<i64>,
    /// Set in Continue watching and Pick up again.
    pub next: Option<NextUp>,
    /// Set in Caught up, when the next air date is known.
    pub next_air_day: Option<i64>,
    /// Newest first in Continue watching: the last activity, or the air date
    /// of an episode that came later.
    pub fresh_at: i64,
}

/// Whether a provider's status text says that a show is over.
pub fn has_ended(status: Option<&str>) -> bool {
    status.is_some_and(|status| {
        ["ended", "canceled", "cancelled"]
            .iter()
            .any(|ended| status.trim().eq_ignore_ascii_case(ended))
    })
}

/// Days since the epoch of a validated `YYYY-MM-DD` date.
pub fn day_of(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    Some(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468)
}

enum Ahead {
    /// An episode is ready to watch.
    Ready(NextUp),
    /// The listing does not say what follows.
    Unknown,
    /// Nothing more has aired; the date of the next one, if it is known.
    Waiting(Option<i64>),
    /// The listing ends here.
    Nothing,
}

fn ahead(
    ended: bool,
    seasons: &[SeasonFacts],
    episodes: &[EpisodeFacts],
    last_activity: i64,
    now: i64,
) -> Ahead {
    let regular = || episodes.iter().filter(|episode| episode.season > 0);
    let find = |at: (u32, u32)| regular().find(|e| (e.season, e.number) == at);
    let ready = |at: (u32, u32), position, new_episode| {
        Ahead::Ready(NextUp {
            episode: Some(at),
            position,
            new_episode,
        })
    };
    let rewatch = regular()
        .filter_map(|e| Some(((e.season, e.number), e.viewing.rewatch(now)?)))
        .max_by_key(|(at, position)| (position.updated_at, *at))
        // Only while it is the last thing the user did with this show.
        .filter(|(_, position)| position.updated_at >= last_activity);
    if let Some((at, position)) = rewatch {
        return ready(at, Some(position), false);
    }
    let resume = latest_resume(
        regular()
            .filter(|e| e.viewing.watched_at.is_none())
            .filter_map(|e| Some(((e.season, e.number), e.viewing.started()?.updated_at))),
    );
    if let Some(at) = resume {
        return ready(at, find(at).and_then(|e| e.viewing.started()), false);
    }
    let marks: Vec<EpisodeMark> = regular()
        .map(|e| EpisodeMark {
            season: e.season,
            number: e.number,
            watched: e.viewing.watched_at.is_some(),
        })
        .collect();
    let counts: Vec<(u32, u32)> = seasons.iter().map(|s| (s.number, s.episodes)).collect();
    let today = now.div_euclid(DAY_MS);
    let Some(at) = next_up(&marks, &counts) else {
        let latest = marks
            .iter()
            .filter(|mark| mark.watched)
            .map(|mark| (mark.season, mark.number))
            .max();
        let complete = latest.is_some_and(|(season, number)| {
            counts
                .iter()
                .any(|(n, count)| *n == season && *count > 0 && number >= *count)
        });
        return if complete {
            Ahead::Nothing
        } else {
            Ahead::Unknown
        };
    };
    let air_day = match find(at) {
        Some(episode) => episode.air_day,
        None => seasons
            .iter()
            .find(|season| season.number == at.0)
            .and_then(|season| season.air_day),
    };
    let aired = match air_day {
        Some(day) => day <= today,
        // An undated episode has aired if the show is over or a later one has.
        None => {
            ended
                || regular()
                    .any(|e| (e.season, e.number) > at && e.air_day.is_some_and(|day| day <= today))
        }
    };
    if aired {
        let new = air_day.is_some_and(|day| day * DAY_MS > last_activity);
        ready(at, None, new)
    } else {
        Ahead::Waiting(air_day)
    }
}

/// The title's shelf. Without activity it is on the Watchlist or on no shelf.
pub fn place(facts: &TitleFacts, now: i64) -> Placement {
    let last_activity = match &facts.history {
        History::Movie(viewing) => viewing.last_activity(),
        History::Series { episodes, .. } => episodes
            .iter()
            .filter_map(|episode| episode.viewing.last_activity())
            .max(),
    };
    let Some(last) = last_activity else {
        return Placement {
            shelf: facts.in_watchlist.then_some(Shelf::Watchlist),
            ..Default::default()
        };
    };
    let mut placement = Placement {
        last_activity,
        fresh_at: last,
        ..Default::default()
    };
    let next = match &facts.history {
        History::Movie(viewing) => {
            let position = match viewing.watched_at {
                None => viewing.started(),
                Some(_) => viewing.rewatch(now),
            };
            if position.is_none() {
                placement.shelf = Some(Shelf::Watched);
                return placement;
            }
            NextUp {
                position,
                ..Default::default()
            }
        }
        History::Series {
            ended,
            seasons,
            episodes,
        } => match ahead(*ended, seasons, episodes, last, now) {
            Ahead::Ready(next) => {
                if next.new_episode
                    && let Some(day) = next.episode.and_then(|at| {
                        episodes
                            .iter()
                            .find(|e| (e.season, e.number) == at)
                            .map_or_else(
                                || {
                                    seasons
                                        .iter()
                                        .find(|s| s.number == at.0)
                                        .and_then(|s| s.air_day)
                                },
                                |e| e.air_day,
                            )
                    })
                {
                    placement.fresh_at = last.max(day * DAY_MS);
                }
                next
            }
            Ahead::Unknown => NextUp::default(),
            Ahead::Waiting(day) => {
                placement.shelf = Some(Shelf::CaughtUp);
                placement.next_air_day = day;
                return placement;
            }
            Ahead::Nothing => {
                placement.shelf = Some(if *ended {
                    Shelf::Watched
                } else {
                    Shelf::CaughtUp
                });
                return placement;
            }
        },
    };
    if facts.hidden_at.is_some_and(|hidden| hidden >= last) {
        return placement;
    }
    let stalled = now.saturating_sub(placement.fresh_at) >= STALLED_DAYS * DAY_MS;
    placement.shelf = Some(if stalled {
        Shelf::PickUpAgain
    } else {
        Shelf::Continue
    });
    placement.next = Some(next);
    placement
}

/// Sorts one shelf other than the Watchlist, which uses [`suggested`].
pub fn sort_shelf(shelf: Shelf, titles: &mut [(i64, Placement)]) {
    match shelf {
        Shelf::Continue | Shelf::PickUpAgain => {
            titles.sort_by_key(|(id, p)| (Reverse(p.fresh_at), *id));
        }
        Shelf::CaughtUp => titles.sort_by_key(|(id, p)| {
            (
                p.next_air_day.is_none(),
                p.next_air_day,
                Reverse(p.last_activity),
                *id,
            )
        }),
        Shelf::Watched | Shelf::Watchlist => {
            titles.sort_by_key(|(id, p)| (Reverse(p.last_activity), *id));
        }
    }
}

/// Watching within this long says what the user is into these days.
pub const INTEREST_DAYS: i64 = 30;
const RECENTLY_ADDED_DAYS: i64 = 14;
const RECENT_RELEASE_DAYS: i64 = 60;

/// What the Suggested order knows about one title of a collection.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Candidate {
    pub id: i64,
    pub added_at: i64,
    pub release_day: Option<i64>,
    /// Nothing left to watch.
    pub finished: bool,
    /// TMDB recommends it for a title watched in the last [`INTEREST_DAYS`].
    pub recommended: bool,
    /// Genres it shares with those titles.
    pub shared_genres: usize,
}
impl Candidate {
    fn points(&self, now: i64) -> usize {
        let today = now.div_euclid(DAY_MS);
        let added = now.saturating_sub(self.added_at) < RECENTLY_ADDED_DAYS * DAY_MS;
        let released = self
            .release_day
            .is_some_and(|day| day <= today && today - day < RECENT_RELEASE_DAYS);
        3 * usize::from(self.recommended)
            + self.shared_genres.min(2)
            + 2 * usize::from(added)
            + 2 * usize::from(released)
    }
}

/// What fits the user's interest these days, first. Unreleased and finished
/// titles go last, in that order. Ties go to the newest added.
pub fn suggested(candidates: &mut [Candidate], now: i64) {
    let today = now.div_euclid(DAY_MS);
    candidates.sort_by_cached_key(|candidate| {
        (
            candidate.finished,
            candidate.release_day.is_some_and(|day| day > today),
            Reverse(candidate.points(now)),
            Reverse(candidate.added_at),
            candidate.id,
        )
    });
}

#[cfg(test)]
#[path = "shelves_tests.rs"]
mod tests;
