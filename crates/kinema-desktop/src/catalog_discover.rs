//! Storage side of Discover: reads the user's activity and the saved feeds,
//! lists the feeds that need a fetch, and saves their answers. Which titles a
//! row shows is decided in `kinema_core::discover`.
//!
//! The catalog owner calls this in rounds: each round fetches at most
//! [`BATCH`] feeds and returns the page again, so rows fill in while the rest
//! is still loading. Every attempt is recorded, so the rounds always end.
use super::normalized::{Target, fetch, identifier, resolve_title};
use super::*;
use crate::tmdb::{TmdbClient, TmdbData, TmdbError, TmdbQuery, TmdbTitle};
use kinema_core::{
    catalog_normalized::{ExternalIdentifier, Quality, TitleObservation},
    discover::{
        Activity, Feed, FeedState, Force, PageInput, RowKey, RowState, Seed, build_page,
        choose_seeds, genres_of_the_day, needs_fetch,
    },
    freshness::{FeedHistory, FeedKind},
};
use rusqlite::Transaction;
use std::collections::HashSet;

/// Requests in one round. They run one after another in one fetch slot.
const BATCH: usize = 8;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct DiscoverRequest {
    /// `None` shows movies and series together.
    pub kind: Option<MediaKind>,
    /// Use the user's activity. Off: trending only.
    pub personal: bool,
    /// Days since the epoch; picks the daily rotation.
    pub day: u64,
    pub force: Force,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DiscoverRow {
    pub key: RowKey,
    /// The seed's name and activity, for a "Because you…" heading.
    pub seed: Option<(String, Activity)>,
    pub state: RowState,
    pub titles: Vec<TmdbTitle>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct DiscoverPage {
    pub rows: Vec<DiscoverRow>,
    /// The user has watched, started or saved something to build on.
    pub has_seeds: bool,
    /// Saved titles are shown although their latest refresh failed.
    pub stale: bool,
    /// Requests still due; another round follows while this is not zero.
    pub remaining: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Job {
    Feed(Feed),
    /// A seed known only by its IMDb ID needs its TMDB ID first.
    Map {
        kind: MediaKind,
        imdb: ImdbId,
    },
}

type Rich = Vec<normalized_rich::RichRecord>;
pub(super) enum Answer {
    Feed(Box<TmdbData>, Rich),
    Mapped(Option<u64>),
}
pub(super) type Answers = Vec<(Job, Result<Answer, TmdbError>)>;

struct Plan {
    input: PageInput,
    due: Vec<Job>,
    stale: bool,
}

/// Failures that every further request would share.
fn ends_round(error: TmdbError) -> bool {
    matches!(
        error,
        TmdbError::Network
            | TmdbError::RateLimited
            | TmdbError::RejectedCredential
            | TmdbError::InvalidCredential
    )
}

/// Runs one round on a fetch thread. A shared failure answers the remaining
/// jobs too, so an outage costs one request, not one per feed.
pub(super) fn run(
    client: &TmdbClient,
    jobs: Vec<Job>,
    cancel: &AtomicBool,
) -> Result<Answers, CatalogError> {
    let mut answers = Answers::new();
    let mut outage = None;
    for (index, job) in jobs.into_iter().enumerate() {
        check_cancellation(Some(cancel))?;
        if let Some(error) = outage {
            answers.push((job, Err(error)));
            continue;
        }
        if index == BATCH {
            break;
        }
        let result = match &job {
            Job::Feed(feed) => client
                .fetch_normalized(&TmdbQuery::Feed(*feed))
                .map(|(data, rich)| Answer::Feed(Box::new(data), rich)),
            Job::Map { kind, imdb } => client.find_by_imdb(*kind, imdb).map(Answer::Mapped),
        };
        if let Err(error) = &result
            && ends_round(*error)
        {
            outage = Some(*error);
        }
        answers.push((job, result));
    }
    Ok(answers)
}

impl CatalogService {
    pub(crate) fn read_discover(
        &mut self,
        request: &DiscoverRequest,
    ) -> Result<DiscoverPage, CatalogError> {
        let tx = self.connection.transaction()?;
        let plan = plan(&tx, request)?;
        let rows = build_page(&plan.input)
            .into_iter()
            .map(|row| {
                let titles = row
                    .titles
                    .iter()
                    .map(|id| normalized_tmdb::any_title(&tx, *id))
                    .collect::<Result<_, _>>()?;
                let seed = match row.key {
                    RowKey::Because(id) => {
                        let name: Option<String> =
                            tx.query_row("SELECT name FROM titles WHERE id=?1", [id], |r| {
                                r.get(0)
                            })?;
                        let seed = plan.input.seeds.iter().find(|(s, _)| s.title == id);
                        name.zip(seed.map(|(seed, _)| seed.activity))
                    }
                    _ => None,
                };
                Ok(DiscoverRow {
                    key: row.key,
                    seed,
                    state: row.state,
                    titles,
                })
            })
            .collect::<Result<_, CatalogError>>()?;
        Ok(DiscoverPage {
            rows,
            has_seeds: !plan.input.seeds.is_empty(),
            stale: plan.stale,
            remaining: plan.due.len(),
        })
    }

    pub(super) fn discover_jobs(
        &mut self,
        request: &DiscoverRequest,
    ) -> Result<Vec<Job>, CatalogError> {
        let tx = self.connection.transaction()?;
        Ok(plan(&tx, request)?.due)
    }

    pub(super) fn save_discover(
        &mut self,
        request: &DiscoverRequest,
        answers: Answers,
    ) -> Result<DiscoverPage, CatalogError> {
        for (job, answer) in answers {
            self.ensure_active()?;
            let result = match (&job, answer) {
                (Job::Feed(feed), Ok(Answer::Feed(data, rich))) => self
                    .save_tmdb_rich(&TmdbQuery::Feed(*feed), *data, &rich)
                    .map(|_| ()),
                (Job::Map { kind, imdb }, Ok(Answer::Mapped(tmdb))) => {
                    self.save_seed_mapping(*kind, imdb, tmdb)
                }
                (_, Err(error)) => Err(CatalogError::Tmdb(error)),
                _ => Err(CatalogError::InvalidResponse),
            };
            let Err(error) = result else { continue };
            if matches!(error, CatalogError::Canceled | CatalogError::Storage) {
                return Err(error);
            }
            if error == CatalogError::Tmdb(TmdbError::RejectedCredential) {
                self.tmdb = None;
            }
            match job {
                Job::Feed(feed) => normalized_fetches::tmdb(self, &TmdbQuery::Feed(feed), error),
                Job::Map { kind, imdb } => {
                    normalized_fetches::imdb_find(self, kind, &imdb, error);
                }
            }
        }
        self.ensure_active()?;
        self.read_discover(request)
    }

    /// Keeps TMDB's answer for an IMDb title, including "TMDB has none".
    fn save_seed_mapping(
        &mut self,
        kind: MediaKind,
        imdb: &ImdbId,
        tmdb: Option<u64>,
    ) -> Result<(), CatalogError> {
        let (_, time) = metadata::timestamp_now()?;
        let priority = self.provider_priority.clone();
        let external = |namespace: &str, id: String| ExternalIdentifier {
            namespace: namespace.into(),
            external_id: id,
        };
        let mut observation = TitleObservation {
            kind,
            identifiers: vec![external("imdb", imdb.as_str().into())],
            fields: vec![],
            ratings: vec![],
        };
        let mapped = tmdb.map(|id| external("tmdb", id.to_string()));
        observation.identifiers.extend(mapped.clone());
        let tx = self.connection.transaction()?;
        let title = resolve_title(&tx, &observation, time, &priority)?;
        let fetch_id = fetch(
            &tx,
            Target::Title(title),
            "tmdb",
            &crate::tmdb::imdb_find_identity(kind, imdb),
            Quality::Summary,
            tmdb.is_none(),
            time,
        )?;
        if let Some(mapped) = &mapped {
            identifier(
                &tx,
                Target::Title(title),
                Some(kind),
                mapped,
                fetch_id,
                time,
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn plan(tx: &Transaction<'_>, request: &DiscoverRequest) -> Result<Plan, CatalogError> {
    let (now, _) = metadata::timestamp_now()?;
    let kinds = match request.kind {
        Some(kind) => vec![kind],
        None => vec![MediaKind::Movie, MediaKind::Series],
    };
    let mut due = Vec::new();
    let mut stale = false;
    let mut feed = |feed: Feed, late: &mut Vec<Job>| -> Result<FeedState, CatalogError> {
        let (state, history) = feed_state(tx, feed)?;
        stale |= matches!(state, FeedState::Ready(_)) && history.failed_at.is_some();
        if needs_fetch(feed.freshness(), history, request.force, now) {
            late.push(Job::Feed(feed));
        }
        Ok(state)
    };

    // Trending answers first: it is the only row a new user can see.
    let mut input = PageInput {
        day: request.day,
        ..Default::default()
    };
    for &kind in &kinds {
        let state = feed(Feed::Trending(kind), &mut due)?;
        input.trending.push(state);
    }
    let mut activity = activity(tx)?;
    let dismissed = tx
        .prepare("SELECT title_id FROM dismissed_titles")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<HashSet<i64>, _>>()?;
    input.hidden = activity.iter().map(|seed| seed.title).collect();
    input.hidden.extend(&dismissed);
    // "Not interested" also means no picks because of it.
    activity.retain(|seed| !dismissed.contains(&seed.title));
    if request.personal {
        let mut chosen: Vec<Vec<Seed>> = kinds
            .iter()
            .map(|kind| choose_seeds(*kind, &activity))
            .collect();
        for seed in chosen.iter_mut().flatten() {
            seed.genres = genres(tx, seed.title)?;
        }
        let longest = chosen.iter().map(Vec::len).max().unwrap_or(0);
        // Alternate kinds, so the daily "Because you…" rows mix both.
        let seeds: Vec<Seed> = (0..longest)
            .flat_map(|i| chosen.iter().filter_map(move |seeds| seeds.get(i)))
            .cloned()
            .collect();
        for (kind, genre) in genres_of_the_day(&kinds, &seeds, request.day) {
            let state = feed(Feed::NewInGenre(kind, genre), &mut due)?;
            input.genres.push(((kind, genre), state));
        }
        for seed in seeds {
            let state = match tmdb_id(tx, seed.title)? {
                Some(id) => feed(Feed::Recommendations(seed.kind, id), &mut due)?,
                None => mapping_state(tx, &seed, request.force, now, &mut due)?,
            };
            input.seeds.push((seed, state));
        }
    }
    Ok(Plan { input, due, stale })
}

/// Every title with activity, by its strongest signal and latest time. An
/// explicit "not watched" is no signal, and neither is a cleared position.
fn activity(tx: &Transaction<'_>) -> Result<Vec<Seed>, CatalogError> {
    let mut statement = tx.prepare(
        "WITH signals(id,strength,at) AS (
            SELECT title_id,2,added_at FROM collection_items
            UNION ALL SELECT title_id,0,updated_at FROM movie_watch_state WHERE watched=1
            UNION ALL SELECT title_id,1,updated_at FROM movie_playback_progress WHERE position_ms>0
            UNION ALL SELECT s.series_id,0,w.updated_at FROM episode_watch_state w
                JOIN episodes e ON e.id=w.episode_id JOIN seasons s ON s.id=e.season_id WHERE w.watched=1
            UNION ALL SELECT s.series_id,1,p.updated_at FROM episode_playback_progress p
                JOIN episodes e ON e.id=p.episode_id JOIN seasons s ON s.id=e.season_id WHERE p.position_ms>0
        )
        SELECT t.id,t.kind,min(strength),max(at) FROM signals JOIN titles t ON t.id=signals.id GROUP BY t.id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;
    rows.map(|row| {
        let (title, kind, strength, at) = row?;
        Ok(Seed {
            title,
            kind: match kind.as_str() {
                "movie" => MediaKind::Movie,
                "series" => MediaKind::Series,
                _ => return Err(CatalogError::InvalidCache),
            },
            activity: match strength {
                0 => Activity::Watched,
                1 => Activity::InProgress,
                _ => Activity::Saved,
            },
            at,
            genres: Vec::new(),
        })
    })
    .collect()
}

fn genres(tx: &Transaction<'_>, title: i64) -> Result<Vec<String>, CatalogError> {
    let labels: Option<String> =
        tx.query_row("SELECT genres_json FROM titles WHERE id=?1", [title], |r| {
            r.get(0)
        })?;
    labels.map_or(Ok(Vec::new()), |labels| {
        serde_json::from_str(&labels).map_err(|_| CatalogError::InvalidCache)
    })
}

pub(super) fn external_id(
    tx: &Transaction<'_>,
    title: i64,
    namespace: &str,
) -> Result<Option<String>, CatalogError> {
    Ok(tx
        .query_row(
            "SELECT external_id FROM title_identifiers WHERE title_id=?1 AND namespace=?2",
            params![title, namespace],
            |row| row.get(0),
        )
        .optional()?)
}

pub(super) fn tmdb_id(tx: &Transaction<'_>, title: i64) -> Result<Option<u64>, CatalogError> {
    external_id(tx, title, "tmdb")?
        .map(|id| id.parse().map_err(|_| CatalogError::InvalidCache))
        .transpose()
}

/// A seed without a TMDB ID has no recommendations yet. Once TMDB answered
/// that it does not know the title, it never will.
fn mapping_state(
    tx: &Transaction<'_>,
    seed: &Seed,
    force: Force,
    now: u64,
    due: &mut Vec<Job>,
) -> Result<FeedState, CatalogError> {
    let Some(imdb) = external_id(tx, seed.title, "imdb")? else {
        return Ok(FeedState::Ready(Vec::new()));
    };
    let imdb = ImdbId::new(imdb).map_err(|_| CatalogError::InvalidCache)?;
    let history = CatalogService::fetch_history(
        tx,
        "SELECT fetched_at,CASE WHEN last_error_code IS NOT NULL THEN last_attempt_at END FROM metadata_fetches WHERE title_id=?1 AND provider='tmdb' AND resource_key=?2 AND locale='en-US'",
        params![
            seed.title,
            crate::tmdb::imdb_find_identity(seed.kind, &imdb)
        ],
    )?;
    if history.fetched_at.is_some() {
        return Ok(FeedState::Ready(Vec::new()));
    }
    if needs_fetch(FeedKind::Recommendations, history, force, now) {
        due.push(Job::Map {
            kind: seed.kind,
            imdb,
        });
    }
    Ok(unanswered(history))
}

fn unanswered(history: FeedHistory) -> FeedState {
    if history.failed_at.is_some() {
        FeedState::Failed
    } else {
        FeedState::Pending
    }
}

pub(super) fn feed_state(
    tx: &Transaction<'_>,
    feed: Feed,
) -> Result<(FeedState, FeedHistory), CatalogError> {
    let key =
        crate::tmdb::cache_query_identity(&TmdbQuery::Feed(feed)).map_err(CatalogError::Tmdb)?;
    let history = CatalogService::page_history(tx, "tmdb", &key)?;
    let state = match normalized_pages::read_page(tx, "tmdb", &key, 1)? {
        Some(page) => FeedState::Ready(page.ids),
        None => unanswered(history),
    };
    Ok((state, history))
}

#[cfg(test)]
#[path = "catalog_discover_tests.rs"]
mod tests;
