//! Keeps the shows of My Kinema current: finds unfinished shows whose saved
//! details are old, and saves what the provider answers.
//!
//! It runs in rounds like Discover: each fetches at most [`BATCH`] resources and
//! reports how many are left. Every attempt is recorded, so the rounds end.
use super::*;
use crate::tmdb::{TmdbClient, TmdbData, TmdbError, TmdbQuery};
use kinema_core::{
    catalog::TitleDetails,
    freshness::{FeedKind, is_due},
    library::EpisodeId,
    provider::ProviderId,
    shelves::Shelf,
};
use rusqlite::Transaction;

/// Requests in one round. They run one after another in one fetch slot.
const BATCH: usize = 8;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct ShowRefreshRequest {
    /// Active providers in priority order. A show uses the first that knows it.
    pub providers: Vec<ProviderId>,
    /// Only the show of this episode, which the user just finished.
    pub only: Option<EpisodeId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Job {
    Tmdb(TmdbQuery),
    Cinemeta(ImdbId),
}
pub(super) enum Answer {
    Tmdb(Box<TmdbData>, Vec<normalized_rich::RichRecord>),
    Cinemeta(Box<TitleDetails>, Vec<normalized_rich::RichRecord>),
}
pub(super) type Answers = Vec<(Job, Result<Answer, CatalogError>)>;

pub(super) struct Clients {
    pub tmdb: Option<Arc<TmdbClient>>,
    pub http: Client,
    pub endpoint: Url,
}

/// Failures that every further request to the same provider would share.
fn is_outage(error: CatalogError) -> bool {
    matches!(
        error,
        CatalogError::Network
            | CatalogError::Tmdb(
                TmdbError::Network
                    | TmdbError::RateLimited
                    | TmdbError::RejectedCredential
                    | TmdbError::InvalidCredential
            )
    )
}

/// Runs one round on a fetch thread. An outage answers the provider's other
/// jobs too, so it costs one request instead of one per show.
pub(super) fn run(
    clients: &Clients,
    jobs: Vec<Job>,
    cancel: &AtomicBool,
) -> Result<Answers, CatalogError> {
    let mut answers = Answers::new();
    let mut outages: [Option<CatalogError>; 2] = [None; 2];
    let mut requests = 0;
    for job in jobs {
        check_cancellation(Some(cancel))?;
        let outage = &mut outages[usize::from(matches!(job, Job::Tmdb(_)))];
        if let Some(error) = *outage {
            answers.push((job, Err(error)));
            continue;
        }
        if requests == BATCH {
            break;
        }
        requests += 1;
        let result = match &job {
            Job::Tmdb(query) => match &clients.tmdb {
                Some(client) => client
                    .fetch_normalized(query)
                    .map(|(data, rich)| Answer::Tmdb(Box::new(data), rich))
                    .map_err(CatalogError::Tmdb),
                None => Err(CatalogError::TmdbMissingCredential),
            },
            Job::Cinemeta(id) => metadata::fetch_cinemeta_details(
                &clients.http,
                &clients.endpoint,
                MediaKind::Series,
                id,
                cancel,
            )
            .map(|(details, rich)| Answer::Cinemeta(Box::new(details), rich)),
        };
        if let Err(error) = result
            && is_outage(error)
        {
            *outage = Some(error);
        }
        answers.push((job, result));
    }
    Ok(answers)
}

impl CatalogService {
    pub(crate) fn show_refresh_jobs(
        &mut self,
        request: &ShowRefreshRequest,
    ) -> Result<Vec<Job>, CatalogError> {
        let tx = self.connection.transaction()?;
        plan(&tx, request)
    }

    pub(super) fn show_refresh_clients(&mut self, jobs: &[Job]) -> Result<Clients, CatalogError> {
        let tmdb = jobs
            .iter()
            .any(|job| matches!(job, Job::Tmdb(_)))
            .then(|| self.tmdb_client(|| crate::credentials::MetadataCredentialStore::new().get()))
            .transpose()?;
        Ok(Clients {
            tmdb,
            http: self.client.clone(),
            endpoint: self.endpoint.clone(),
        })
    }

    /// Saves a round; returns how many jobs are left.
    pub(super) fn save_show_refresh(
        &mut self,
        request: &ShowRefreshRequest,
        answers: Answers,
    ) -> Result<usize, CatalogError> {
        for (job, answer) in answers {
            self.ensure_active()?;
            let result = match (&job, answer) {
                (Job::Tmdb(query), Ok(Answer::Tmdb(data, rich))) => {
                    self.save_tmdb_rich(query, *data, &rich).map(|_| ())
                }
                (Job::Cinemeta(id), Ok(Answer::Cinemeta(details, rich))) => self
                    .save_details(MediaKind::Series, id, *details, rich)
                    .map(|_| ()),
                (_, Err(error)) => Err(error),
                _ => Err(CatalogError::InvalidResponse),
            };
            let Err(error) = result else { continue };
            if matches!(error, CatalogError::Canceled | CatalogError::Storage) {
                return Err(error);
            }
            if error == CatalogError::Tmdb(TmdbError::RejectedCredential) {
                self.tmdb = None;
            }
            match &job {
                Job::Tmdb(query) => normalized_fetches::tmdb(self, query, error),
                Job::Cinemeta(id) => {
                    normalized_fetches::details(self, MediaKind::Series, id, error);
                }
            }
        }
        self.ensure_active()?;
        Ok(self.show_refresh_jobs(request)?.len())
    }
}

/// The due resources, most recently watched show first.
fn plan(tx: &Transaction<'_>, request: &ShowRefreshRequest) -> Result<Vec<Job>, CatalogError> {
    let (now, _) = metadata::timestamp_now()?;
    let only: Option<i64> = match request.only {
        Some(episode) => tx
            .query_row(
                "SELECT s.series_id FROM episodes e JOIN seasons s ON s.id=e.season_id WHERE e.id=?1",
                [episode.get()],
                |r| r.get(0),
            )
            .optional()?,
        None => None,
    };
    if request.only.is_some() && only.is_none() {
        return Ok(Vec::new());
    }
    let titles = library::shelves::known(tx, library::wall_millis()?)?;
    let mut shows: Vec<_> = titles
        .iter()
        .filter(|(id, title)| {
            let placement = &title.placement;
            title.kind == MediaKind::Series
                && only.is_none_or(|only| only == **id)
                && matches!(
                    placement.shelf,
                    Some(Shelf::Continue | Shelf::CaughtUp | Shelf::PickUpAgain)
                )
                // An ended show matters only while its next episode is unknown.
                && (!title.ended()
                    || placement.next.is_some_and(|next| next.episode.is_none()))
        })
        .map(|(id, title)| (std::cmp::Reverse(title.placement.last_activity), *id))
        .collect();
    shows.sort_unstable();
    let mut jobs = Vec::new();
    for (_, id) in shows {
        for provider in &request.providers {
            let known = match provider {
                ProviderId::Tmdb => match discover::tmdb_id(tx, id)? {
                    Some(tmdb) => {
                        tmdb_jobs(tx, id, tmdb, titles[&id].current_season, now, &mut jobs)?;
                        true
                    }
                    None => false,
                },
                ProviderId::Cinemeta => match discover::external_id(tx, id, "imdb")? {
                    Some(imdb) => {
                        let imdb = ImdbId::new(imdb).map_err(|_| CatalogError::InvalidCache)?;
                        let key = normalized_pages::cinemeta_detail_key(MediaKind::Series, &imdb);
                        if due(tx, "title_id", id, "cinemeta", &key, now)? {
                            jobs.push(Job::Cinemeta(imdb));
                        }
                        true
                    }
                    None => false,
                },
            };
            if known {
                break;
            }
        }
    }
    Ok(jobs)
}

/// TMDB lists episodes per season. Details come first, because they say which
/// seasons exist; then the season being watched and the one after it, while
/// they still miss episodes or wait for them to air.
fn tmdb_jobs(
    tx: &Transaction<'_>,
    title: i64,
    tmdb: u64,
    current: Option<u32>,
    now: u64,
    jobs: &mut Vec<Job>,
) -> Result<(), CatalogError> {
    let details = TmdbQuery::Details {
        kind: MediaKind::Series,
        id: tmdb,
    };
    if due(tx, "title_id", title, "tmdb", &identity(&details)?, now)? {
        jobs.push(Job::Tmdb(details));
        return Ok(());
    }
    let mut stmt = tx.prepare(
        "SELECT s.id,s.season_number FROM seasons s
         WHERE s.series_id=?1 AND s.season_number>=?2 AND s.season_number>0 AND coalesce(s.episode_count,1)>0
          AND (coalesce(s.episode_count,0)=0
           OR s.episode_count>(SELECT count(*) FROM episodes e WHERE e.season_id=s.id)
           OR EXISTS(SELECT 1 FROM episodes e WHERE e.season_id=s.id AND (e.air_date IS NULL OR e.air_date>=date(?3,'unixepoch'))))
          AND s.season_number<=(SELECT coalesce(min(n.season_number),?2) FROM seasons n WHERE n.series_id=?1 AND n.season_number>?2)
         ORDER BY s.season_number",
    )?;
    let seasons = stmt
        .query_map(params![title, current.unwrap_or(1), now as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, u32>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (row, season) in seasons {
        let query = TmdbQuery::Season {
            series_id: tmdb,
            season,
        };
        if due(tx, "season_id", row, "tmdb", &identity(&query)?, now)? {
            jobs.push(Job::Tmdb(query));
        }
    }
    Ok(())
}

fn identity(query: &TmdbQuery) -> Result<String, CatalogError> {
    crate::tmdb::cache_query_identity(query).map_err(CatalogError::Tmdb)
}

fn due(
    tx: &Transaction<'_>,
    column: &str,
    id: i64,
    provider: &str,
    key: &str,
    now: u64,
) -> Result<bool, CatalogError> {
    let history = CatalogService::fetch_history(
        tx,
        &format!(
            "SELECT fetched_at,CASE WHEN last_error_code IS NOT NULL THEN last_attempt_at END FROM metadata_fetches WHERE {column}=?1 AND provider=?2 AND resource_key=?3 AND locale='en-US'"
        ),
        params![id, provider, key],
    )?;
    Ok(is_due(FeedKind::FollowedShow, history, now))
}

#[cfg(test)]
#[path = "catalog_show_refresh_tests.rs"]
mod tests;
