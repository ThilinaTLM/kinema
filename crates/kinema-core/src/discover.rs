//! The personalized Discover page: which feeds it needs and which titles each
//! row shows. Rule-based and deterministic: the same day and data always give
//! the same page.
//!
//! Titles are canonical catalog row IDs, so the same movie from two feeds is
//! one title.

use std::collections::{HashMap, HashSet};

use crate::{
    MediaKind,
    browse_filters::genres_for,
    freshness::{FeedHistory, FeedKind, is_due},
};

/// Most seeds per kind, and the slots kept for titles that were only saved.
const SEEDS_PER_KIND: usize = 10;
const SAVED_SLOTS: usize = 3;
const BECAUSE_ROWS: usize = 3;
const GENRE_ROWS: usize = 2;
/// Genre rows rotate among this many favourites per kind.
const GENRE_POOL: usize = 4;
const TOP_PICKS: usize = 40;
/// Most Top picks that owe their place mainly to the same seed.
const PICKS_PER_SEED: usize = 4;
/// Dampens the lead of the first positions in a recommendation list.
const RANK_OFFSET: f64 = 10.;

/// One provider list that Discover is built from.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Feed {
    Trending(MediaKind),
    /// Titles recommended for one title, by its TMDB ID.
    Recommendations(MediaKind, u64),
    /// Recent releases of one TMDB genre.
    NewInGenre(MediaKind, u32),
}

impl Feed {
    pub const fn media_kind(self) -> MediaKind {
        match self {
            Self::Trending(kind) | Self::Recommendations(kind, _) | Self::NewInGenre(kind, _) => {
                kind
            }
        }
    }
    pub const fn freshness(self) -> FeedKind {
        match self {
            Self::Trending(_) => FeedKind::Trending,
            Self::Recommendations(..) => FeedKind::Recommendations,
            Self::NewInGenre(..) => FeedKind::NewInGenre,
        }
    }
}

/// What an explicit Refresh or Retry (at a Unix time) asks for beyond age.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Force {
    /// Only feeds past their deadline.
    #[default]
    None,
    /// Also every feed whose last attempt failed before this time.
    Failed(u64),
    /// Every feed not attempted since this time.
    All(u64),
}

/// Whether a feed should be fetched now. Each attempt, successful or not,
/// settles the feed, so repeating a request always ends.
pub fn needs_fetch(feed: FeedKind, history: FeedHistory, force: Force, now: u64) -> bool {
    match force {
        Force::All(since) => {
            history.fetched_at.is_none_or(|at| at < since)
                && history.failed_at.is_none_or(|at| at < since)
        }
        Force::Failed(since) if history.failed_at.is_some_and(|at| at < since) => true,
        _ => is_due(feed, history, now),
    }
}

/// Why a title says something about the user's taste, strongest first.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Activity {
    Watched,
    InProgress,
    Saved,
}

impl Activity {
    const fn weight(self) -> f64 {
        match self {
            Self::Watched => 3.,
            Self::InProgress => 2.,
            Self::Saved => 1.,
        }
    }
}

/// A title the user watched, started or saved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Seed {
    pub title: i64,
    pub kind: MediaKind,
    pub activity: Activity,
    /// Latest activity, in Unix milliseconds.
    pub at: i64,
    /// Provider genre labels.
    pub genres: Vec<String>,
}

/// The seeds to use for one kind: newest first, watched and started titles
/// before titles that were only saved. Some places stay reserved for saved
/// titles, so a long history does not silence the Library.
pub fn choose_seeds(kind: MediaKind, candidates: &[Seed]) -> Vec<Seed> {
    let newest = |saved: bool| {
        let mut seeds: Vec<&Seed> = candidates
            .iter()
            .filter(|seed| seed.kind == kind && (seed.activity == Activity::Saved) == saved)
            .collect();
        seeds.sort_by_key(|seed| (std::cmp::Reverse(seed.at), seed.title));
        seeds
    };
    let (played, saved) = (newest(false), newest(true));
    let reserved = saved.len().min(SAVED_SLOTS);
    let played_slots = played.len().min(SEEDS_PER_KIND - reserved);
    played
        .into_iter()
        .take(played_slots)
        .chain(saved.into_iter().take(SEEDS_PER_KIND - played_slots))
        .cloned()
        .collect()
}

/// TMDB genre of a provider label. Cinemeta and TMDB name some genres
/// differently, and TMDB groups them differently for series. Unknown: `None`.
pub fn genre_id(kind: MediaKind, label: &str) -> Option<u32> {
    let label = label.trim().to_lowercase();
    let name = match (kind, label.as_str()) {
        (MediaKind::Movie, "sci-fi" | "science fiction" | "sci-fi & fantasy") => "science fiction",
        (MediaKind::Series, "sci-fi" | "science fiction" | "fantasy") => "sci-fi & fantasy",
        (MediaKind::Movie, "action & adventure") => "action",
        (MediaKind::Series, "action" | "adventure") => "action & adventure",
        (MediaKind::Movie, "war & politics") => "war",
        (MediaKind::Series, "war") => "war & politics",
        (MediaKind::Series, "reality-tv") => "reality",
        (MediaKind::Series, "talk-show") => "talk",
        (_, "musical") => "music",
        (_, other) => other,
    };
    genres_for(kind)
        .iter()
        .find(|genre| genre.name.eq_ignore_ascii_case(name))
        .map(|genre| genre.id)
}

/// Moves the start of a list by day. All of it is used before it repeats.
fn rotated<T: Copy>(items: &[T], day: u64, step: usize) -> Vec<T> {
    let mut items = items.to_vec();
    if !items.is_empty() {
        let start = (day % items.len() as u64) as usize * step % items.len();
        items.rotate_left(start);
    }
    items
}

/// The genres that get a "New in" row today.
pub fn genres_of_the_day(kinds: &[MediaKind], seeds: &[Seed], day: u64) -> Vec<(MediaKind, u32)> {
    let per_kind = GENRE_ROWS / kinds.len().max(1);
    kinds
        .iter()
        .flat_map(|&kind| {
            let mut scores: HashMap<u32, f64> = HashMap::new();
            for seed in seeds.iter().filter(|seed| seed.kind == kind) {
                let ids: HashSet<u32> = seed
                    .genres
                    .iter()
                    .filter_map(|label| genre_id(kind, label))
                    .collect();
                for id in ids {
                    *scores.entry(id).or_default() += seed.activity.weight();
                }
            }
            let mut favourites: Vec<(u32, f64)> = scores.into_iter().collect();
            favourites.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            favourites.truncate(GENRE_POOL);
            let favourites: Vec<u32> = favourites.into_iter().map(|(id, _)| id).collect();
            rotated(&favourites, day, per_kind)
                .into_iter()
                .take(per_kind)
                .map(move |id| (kind, id))
        })
        .collect()
}

/// What is known about one feed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum FeedState {
    /// Never answered; a fetch is due or running.
    #[default]
    Pending,
    /// Never answered, and the last attempt failed.
    Failed,
    /// The saved titles, in provider order (possibly none).
    Ready(Vec<i64>),
}

impl FeedState {
    fn titles(&self) -> &[i64] {
        match self {
            Self::Ready(titles) => titles,
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RowKey {
    TopPicks,
    /// Recommendations of one seed, by its canonical title ID.
    Because(i64),
    Trending,
    NewInGenre(MediaKind, u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RowState {
    Loading,
    /// The service failed and there is nothing saved to show.
    Failed,
    Ready,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub key: RowKey,
    pub state: RowState,
    pub titles: Vec<i64>,
}

/// Everything the page is computed from.
#[derive(Debug, Default)]
pub struct PageInput {
    /// Chosen seeds with their recommendations.
    pub seeds: Vec<(Seed, FeedState)>,
    pub trending: Vec<FeedState>,
    pub genres: Vec<((MediaKind, u32), FeedState)>,
    /// Titles the user already knows or does not want.
    pub hidden: HashSet<i64>,
    /// Days since the epoch.
    pub day: u64,
}

/// The rows in display order. A title appears once, in the first row that
/// claims it, and rows that successfully have nothing to show are dropped.
pub fn build_page(input: &PageInput) -> Vec<Row> {
    let mut taken = input.hidden.clone();
    let seeds: Vec<(&Seed, &FeedState)> = input.seeds.iter().map(|(s, f)| (s, f)).collect();
    taken.extend(seeds.iter().map(|(seed, _)| seed.title));
    let mut rows = Vec::new();
    let mut push = |key, states: &[&FeedState], titles: Vec<i64>| {
        let mut row = Row {
            key,
            state: RowState::Ready,
            titles,
        };
        if row.titles.is_empty() {
            row.state = if states.iter().any(|state| **state == FeedState::Pending) {
                RowState::Loading
            } else if states.iter().any(|state| **state == FeedState::Failed) {
                RowState::Failed
            } else {
                return;
            };
        }
        rows.push(row);
    };

    let feeds: Vec<&FeedState> = seeds.iter().map(|(_, feed)| *feed).collect();
    // Half-known picks would reshuffle with every answer: wait for all of them.
    let settled = !feeds.iter().any(|feed| **feed == FeedState::Pending);
    // With a single seed they would only repeat its "Because you…" row.
    if seeds.len() > 1 {
        let picks = if settled {
            top_picks(&seeds, &taken)
        } else {
            Vec::new()
        };
        taken.extend(&picks);
        push(RowKey::TopPicks, &feeds, picks);
    }

    let order: Vec<usize> = (0..seeds.len()).collect();
    let mut because = 0;
    for index in rotated(&order, input.day, BECAUSE_ROWS) {
        let (seed, feed) = seeds[index];
        let titles = claim(feed.titles().iter().copied(), &mut taken);
        let empty = titles.is_empty() && matches!(feed, FeedState::Ready(_));
        if because == BECAUSE_ROWS || empty {
            for title in titles {
                taken.remove(&title);
            }
            continue;
        }
        because += 1;
        push(RowKey::Because(seed.title), &[feed], titles);
    }

    let trending: Vec<&FeedState> = input.trending.iter().collect();
    let titles = claim(interleave(&trending).into_iter(), &mut taken);
    push(RowKey::Trending, &trending, titles);

    for ((kind, genre), feed) in &input.genres {
        let titles = claim(feed.titles().iter().copied(), &mut taken);
        push(RowKey::NewInGenre(*kind, *genre), &[feed], titles);
    }
    rows
}

/// The titles not taken yet, which become taken.
fn claim(titles: impl Iterator<Item = i64>, taken: &mut HashSet<i64>) -> Vec<i64> {
    titles.filter(|title| taken.insert(*title)).collect()
}

fn interleave(feeds: &[&FeedState]) -> Vec<i64> {
    let longest = feeds.iter().map(|feed| feed.titles().len()).max();
    (0..longest.unwrap_or(0))
        .flat_map(|i| feeds.iter().filter_map(move |feed| feed.titles().get(i)))
        .copied()
        .collect()
}

/// Titles recommended by the most, and the strongest, seeds first.
fn top_picks(seeds: &[(&Seed, &FeedState)], taken: &HashSet<i64>) -> Vec<i64> {
    struct Candidate {
        title: i64,
        score: f64,
        /// The seed that contributed most, and how much.
        lead: (i64, f64),
    }
    let mut candidates: HashMap<i64, Candidate> = HashMap::new();
    for (seed, feed) in seeds {
        for (position, title) in feed.titles().iter().enumerate() {
            if taken.contains(title) {
                continue;
            }
            let score = seed.activity.weight() / (RANK_OFFSET + position as f64);
            let candidate = candidates.entry(*title).or_insert(Candidate {
                title: *title,
                score: 0.,
                lead: (seed.title, 0.),
            });
            candidate.score += score;
            if score > candidate.lead.1 {
                candidate.lead = (seed.title, score);
            }
        }
    }
    let mut ranked: Vec<Candidate> = candidates.into_values().collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.title.cmp(&b.title)));
    let mut per_seed: HashMap<i64, usize> = HashMap::new();
    ranked
        .into_iter()
        .filter(|candidate| {
            let used = per_seed.entry(candidate.lead.0).or_default();
            *used += 1;
            *used <= PICKS_PER_SEED
        })
        .take(TOP_PICKS)
        .map(|candidate| candidate.title)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use MediaKind::{Movie, Series};

    fn seed(title: i64, activity: Activity, at: i64) -> Seed {
        Seed {
            title,
            kind: Movie,
            activity,
            at,
            genres: Vec::new(),
        }
    }
    fn ready(titles: impl IntoIterator<Item = i64>) -> FeedState {
        FeedState::Ready(titles.into_iter().collect())
    }
    fn watched(title: i64, feed: FeedState) -> (Seed, FeedState) {
        (seed(title, Activity::Watched, 100 - title), feed)
    }
    fn row(rows: &[Row], key: RowKey) -> Option<&Row> {
        rows.iter().find(|row| row.key == key)
    }

    #[test]
    fn seeds_prefer_recent_viewing_but_keep_room_for_saved_titles() {
        let mut all: Vec<Seed> = (0..20).map(|n| seed(n, Activity::Watched, n)).collect();
        all.extend((100..120).map(|n| seed(n, Activity::Saved, n)));
        all.push(Seed {
            kind: Series,
            ..seed(500, Activity::Watched, 999)
        });
        let chosen: Vec<i64> = choose_seeds(Movie, &all).iter().map(|s| s.title).collect();
        assert_eq!(chosen, [19, 18, 17, 16, 15, 14, 13, 119, 118, 117]);
        // Unused places go to the other group.
        let few: Vec<Seed> = all.iter().filter(|s| s.title != 3).cloned().collect();
        let few = &few[17..];
        assert_eq!(choose_seeds(Movie, few).len(), SEEDS_PER_KIND);
        assert!(choose_seeds(Series, &all[..20]).is_empty());
    }

    #[test]
    fn provider_genre_labels_map_per_kind() {
        assert_eq!(genre_id(Movie, "Sci-Fi"), Some(878));
        assert_eq!(genre_id(Series, "Sci-Fi"), Some(10765));
        assert_eq!(genre_id(Series, "Adventure"), Some(10759));
        assert_eq!(genre_id(Movie, " drama "), Some(18));
        assert_eq!(genre_id(Movie, "Film-Noir"), None);
        assert_eq!(genre_id(Series, "Horror"), None);
    }

    #[test]
    fn genres_rotate_through_the_favourites_by_day() {
        let mut one = seed(1, Activity::Watched, 1);
        one.genres = ["Drama", "Crime", "Action", "Comedy", "Horror"]
            .map(String::from)
            .to_vec();
        let mut two = seed(2, Activity::Watched, 2);
        two.genres = ["Drama", "Crime", "Action", "Comedy"]
            .map(String::from)
            .to_vec();
        let seeds = [one, two];
        let pages: Vec<_> = (0..2)
            .map(|day| genres_of_the_day(&[Movie], &seeds, day))
            .collect();
        assert_eq!(pages[0].len(), GENRE_ROWS);
        assert_ne!(pages[0], pages[1]);
        let shown: HashSet<_> = pages.concat().into_iter().collect();
        // Horror is outside the pool of four favourites.
        assert_eq!(shown.len(), GENRE_POOL);
        assert!(!shown.contains(&(Movie, 27)));
        assert_eq!(genres_of_the_day(&[Movie, Series], &seeds, 0).len(), 1);
    }

    #[test]
    fn titles_recommended_by_several_seeds_lead_and_one_seed_cannot_fill_the_row() {
        let input = PageInput {
            seeds: vec![watched(1, ready(10..30)), watched(2, ready([50, 51, 29]))],
            ..Default::default()
        };
        let rows = build_page(&input);
        let picks = &row(&rows, RowKey::TopPicks)
            .unwrap_or_else(|| panic!("picks"))
            .titles;
        assert_eq!(picks[0], 29);
        assert!(picks.iter().filter(|t| (10..29).contains(*t)).count() <= PICKS_PER_SEED);
    }

    #[test]
    fn a_title_appears_once_and_known_titles_never() {
        let input = PageInput {
            seeds: vec![watched(1, ready([2, 10, 11, 12, 13, 14, 15, 99]))],
            trending: vec![ready([1, 10, 15, 20]), ready([30, 99])],
            genres: vec![((Movie, 18), ready([20, 21]))],
            hidden: [2, 99].into(),
            day: 0,
        };
        let rows = build_page(&input);
        let all: Vec<i64> = rows.iter().flat_map(|r| r.titles.clone()).collect();
        let unique: HashSet<i64> = all.iter().copied().collect();
        assert_eq!(all.len(), unique.len());
        assert!(unique.is_disjoint(&[1, 2, 99].into()));
        let keys: Vec<RowKey> = rows.iter().map(|r| r.key).collect();
        assert_eq!(
            keys,
            [
                RowKey::Because(1),
                RowKey::Trending,
                RowKey::NewInGenre(Movie, 18)
            ]
        );
        assert_eq!(rows[1].titles, [30, 20]);
    }

    #[test]
    fn because_rows_change_by_day_and_skip_seeds_without_recommendations() {
        let seeds = |first: FeedState| PageInput {
            seeds: std::iter::once(watched(1, first))
                .chain((2..9).map(|n| watched(n, ready(n * 100..n * 100 + 20))))
                .collect(),
            ..Default::default()
        };
        let because = |input: &PageInput| -> Vec<i64> {
            build_page(input)
                .iter()
                .filter_map(|r| match r.key {
                    RowKey::Because(id) => Some(id),
                    _ => None,
                })
                .collect()
        };
        let mut input = seeds(ready(100..120));
        assert_eq!(because(&input), [1, 2, 3]);
        input.day = 1;
        assert_eq!(because(&input), [4, 5, 6]);
        assert_eq!(because(&seeds(ready([]))), [2, 3, 4]);
    }

    #[test]
    fn loading_failure_and_empty_stay_distinct() {
        let page = |seed_feed: FeedState, trending| {
            build_page(&PageInput {
                seeds: vec![watched(1, seed_feed.clone()), watched(2, seed_feed)],
                trending: vec![trending],
                ..Default::default()
            })
        };
        let rows = page(FeedState::Pending, FeedState::Failed);
        assert_eq!(rows[0].state, RowState::Loading);
        assert_eq!(rows[1].state, RowState::Loading);
        assert_eq!(rows[3].state, RowState::Failed);
        assert!(page(ready([]), ready([])).is_empty());
        // One seed failing does not hide what another one recommends.
        let rows = build_page(&PageInput {
            seeds: vec![watched(1, FeedState::Failed), watched(2, ready([5]))],
            ..Default::default()
        });
        assert_eq!(rows[0].state, RowState::Ready);
        assert_eq!(rows[1].state, RowState::Failed);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn without_history_only_trending_shows() {
        let rows = build_page(&PageInput {
            trending: vec![ready([1, 2])],
            ..Default::default()
        });
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, RowKey::Trending);
    }

    #[test]
    fn forced_fetches_settle_after_one_attempt() {
        let feed = FeedKind::Trending;
        let history = |fetched_at, failed_at| FeedHistory {
            fetched_at,
            failed_at,
        };
        let now = 1_000_000;
        let fresh = history(Some(now - 10), None);
        assert!(!needs_fetch(feed, fresh, Force::None, now));
        assert!(needs_fetch(feed, fresh, Force::All(now), now));
        assert!(!needs_fetch(
            feed,
            history(Some(now), None),
            Force::All(now),
            now
        ));
        assert!(!needs_fetch(
            feed,
            history(None, Some(now)),
            Force::All(now),
            now
        ));
        let failed = history(None, Some(now - 10));
        assert!(!needs_fetch(feed, failed, Force::None, now));
        assert!(needs_fetch(feed, failed, Force::Failed(now), now));
        assert!(!needs_fetch(feed, fresh, Force::Failed(now), now));
        assert!(!needs_fetch(
            feed,
            history(None, Some(now)),
            Force::Failed(now),
            now
        ));
    }
}
