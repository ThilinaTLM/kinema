//! My Kinema on the storage side: gathers what is known about every title in a
//! collection or in the watch history, and lists shelves and grids. The rules
//! are in `kinema_core::shelves`.
use super::*;
use kinema_core::discover::{Feed, FeedState, genre_id};
use kinema_core::shelves::{
    Candidate, DAY_MS, EpisodeFacts, History, INTEREST_DAYS, Placement, Position, SeasonFacts,
    Shelf, TitleFacts, ViewingFacts, day_of, has_ended, place, sort_shelf, suggested,
};
use std::collections::{HashMap, HashSet};

/// Titles whose recommendations feed the Suggested order, newest first.
const MAX_INTERESTS: usize = 30;

/// Every title in a collection or with activity. A watch-state row alone proves
/// nothing: starting playback and marking unwatched leave one too.
const PERSONAL_IDS: &str = "WITH personal(id) AS (
 SELECT title_id FROM collection_items
 UNION SELECT title_id FROM movie_watch_state WHERE watched=1
 UNION SELECT title_id FROM movie_playback_progress WHERE position_ms>0
 UNION SELECT s.series_id FROM episode_watch_state w JOIN episodes e ON e.id=w.episode_id JOIN seasons s ON s.id=e.season_id WHERE w.watched=1
 UNION SELECT s.series_id FROM episode_playback_progress p JOIN episodes e ON e.id=p.episode_id JOIN seasons s ON s.id=e.season_id WHERE p.position_ms>0
)";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ShelvesRequest {
    /// Movies, series or both.
    pub kind: LibraryKind,
    /// Titles returned per shelf; `total` counts all of them.
    pub per_shelf: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShelfRow {
    pub shelf: Shelf,
    pub total: usize,
    pub entries: Vec<LibraryEntry>,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShelvesPage {
    /// Shelves that have titles, in page order.
    pub rows: Vec<ShelfRow>,
    pub collections: Vec<Collection>,
}

/// One title of My Kinema.
pub(in crate::catalog) struct Known {
    pub kind: MediaKind,
    pub name: String,
    pub year: i64,
    release_day: Option<i64>,
    genres: Option<String>,
    status: Option<String>,
    /// Collection row IDs and when the title was added.
    collections: Vec<(i64, i64)>,
    hidden_at: Option<i64>,
    /// Series: the regular season the user watched last.
    pub current_season: Option<u32>,
    pub placement: Placement,
}
impl Known {
    pub(in crate::catalog) fn ended(&self) -> bool {
        has_ended(self.status.as_deref())
    }
    fn added_at(&self, collection: Option<i64>) -> Option<i64> {
        self.collections
            .iter()
            .filter(|(id, _)| collection.is_none_or(|wanted| *id == wanted))
            .map(|(_, at)| *at)
            .max()
    }
    fn genre_ids(&self) -> Result<HashSet<u32>, CatalogError> {
        let labels: Vec<String> = match &self.genres {
            Some(json) => serde_json::from_str(json).map_err(|_| CatalogError::InvalidCache)?,
            None => Vec::new(),
        };
        Ok(labels
            .iter()
            .filter_map(|label| genre_id(self.kind, label))
            .collect())
    }
}

/// Reads all of My Kinema in a fixed number of queries.
pub(in crate::catalog) fn known(
    tx: &Transaction<'_>,
    now: i64,
) -> Result<HashMap<i64, Known>, CatalogError> {
    let watchlist = collections::row_id(tx, CollectionKey::Watchlist)?;
    let mut titles = HashMap::new();
    let mut stmt = tx.prepare(&format!(
        "{PERSONAL_IDS} SELECT t.id,t.kind,coalesce(t.name,''),coalesce(t.release_year,t.first_air_year,0),coalesce(t.release_date,t.first_air_date),t.genres_json,t.status,h.hidden_at
         FROM personal JOIN titles t ON t.id=personal.id LEFT JOIN continue_hidden h ON h.title_id=t.id"
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let date: Option<String> = r.get(4)?;
        titles.insert(
            r.get::<_, i64>(0)?,
            Known {
                kind: kind_of(&r.get::<_, String>(1)?)?,
                name: r.get(2)?,
                year: r.get(3)?,
                release_day: date.as_deref().and_then(day_of),
                genres: r.get(5)?,
                status: r.get(6)?,
                collections: Vec::new(),
                hidden_at: r.get(7)?,
                current_season: None,
                placement: Placement::default(),
            },
        );
    }
    let mut stmt = tx.prepare("SELECT title_id,collection_id,added_at FROM collection_items")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        if let Some(title) = titles.get_mut(&r.get(0)?) {
            title.collections.push((r.get(1)?, r.get(2)?));
        }
    }

    let mut movies: HashMap<i64, ViewingFacts> = HashMap::new();
    let mut stmt = tx.prepare(&format!(
        "{PERSONAL_IDS} SELECT t.id,{VIEWING} FROM personal JOIN titles t ON t.id=personal.id AND t.kind='movie'
         LEFT JOIN movie_watch_state w ON w.title_id=t.id LEFT JOIN movie_playback_progress p ON p.title_id=t.id"
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        movies.insert(r.get(0)?, viewing(r, 1)?);
    }
    let mut seasons: HashMap<i64, Vec<SeasonFacts>> = HashMap::new();
    let mut stmt = tx.prepare(&format!(
        "{PERSONAL_IDS} SELECT s.series_id,s.season_number,coalesce(s.episode_count,0),s.air_date FROM personal JOIN seasons s ON s.series_id=personal.id"
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        seasons.entry(r.get(0)?).or_default().push(SeasonFacts {
            number: r.get(1)?,
            episodes: r.get(2)?,
            air_day: r.get::<_, Option<String>>(3)?.as_deref().and_then(day_of),
        });
    }
    let mut episodes: HashMap<i64, Vec<EpisodeFacts>> = HashMap::new();
    let mut stmt = tx.prepare(&format!(
        "{PERSONAL_IDS} SELECT s.series_id,s.season_number,e.episode_number,e.air_date,{VIEWING}
         FROM personal JOIN seasons s ON s.series_id=personal.id JOIN episodes e ON e.season_id=s.id
         LEFT JOIN episode_watch_state w ON w.episode_id=e.id LEFT JOIN episode_playback_progress p ON p.episode_id=e.id"
    ))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        episodes.entry(r.get(0)?).or_default().push(EpisodeFacts {
            season: r.get(1)?,
            number: r.get(2)?,
            air_day: r.get::<_, Option<String>>(3)?.as_deref().and_then(day_of),
            viewing: viewing(r, 4)?,
        });
    }
    for (id, title) in &mut titles {
        let history = match title.kind {
            MediaKind::Movie => History::Movie(movies.remove(id).unwrap_or_default()),
            MediaKind::Series => {
                let episodes = episodes.remove(id).unwrap_or_default();
                title.current_season = episodes
                    .iter()
                    .filter(|episode| episode.season > 0)
                    .filter_map(|episode| Some((episode.viewing.last_activity()?, episode.season)))
                    .max()
                    .map(|(_, season)| season);
                History::Series {
                    ended: title.ended(),
                    seasons: seasons.remove(id).unwrap_or_default(),
                    episodes,
                }
            }
        };
        title.placement = place(
            &TitleFacts {
                in_watchlist: title.added_at(Some(watchlist)).is_some(),
                hidden_at: title.hidden_at,
                history,
            },
            now,
        );
    }
    Ok(titles)
}

/// Columns [`viewing`] reads, from watch state `w` and progress `p`.
const VIEWING: &str =
    "CASE WHEN w.watched=1 THEN w.updated_at END,p.position_ms,p.duration_ms,p.updated_at";
fn viewing(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<ViewingFacts> {
    let position = match r.get::<_, Option<i64>>(first + 1)? {
        Some(at_ms) => Some(Position {
            at_ms,
            duration_ms: r.get(first + 2)?,
            updated_at: r.get(first + 3)?,
        }),
        None => None,
    };
    Ok(ViewingFacts {
        watched_at: r.get(first)?,
        position,
    })
}

/// Puts `ids` in the Suggested order for one collection.
fn suggest(
    tx: &Transaction<'_>,
    titles: &HashMap<i64, Known>,
    ids: &mut Vec<i64>,
    collection: i64,
    now: i64,
) -> Result<(), CatalogError> {
    let mut interests: Vec<(i64, i64)> = titles
        .iter()
        .filter_map(|(id, title)| Some((title.placement.last_activity?, *id)))
        .filter(|(at, _)| now.saturating_sub(*at) < INTEREST_DAYS * DAY_MS)
        .collect();
    interests.sort_unstable_by(|a, b| b.cmp(a));
    interests.truncate(MAX_INTERESTS);
    let mut genres = HashSet::new();
    let mut recommended = HashSet::new();
    for (_, id) in interests {
        let title = &titles[&id];
        genres.extend(title.genre_ids()?);
        if let Some(tmdb) = discover::tmdb_id(tx, id)?
            && let (FeedState::Ready(feed), _) =
                discover::feed_state(tx, Feed::Recommendations(title.kind, tmdb))?
        {
            recommended.extend(feed);
        }
    }
    let mut candidates = ids
        .iter()
        .map(|id| {
            let title = &titles[id];
            Ok(Candidate {
                id: *id,
                added_at: title.added_at(Some(collection)).unwrap_or_default(),
                release_day: title.release_day,
                finished: title.placement.shelf == Some(Shelf::Watched),
                recommended: recommended.contains(id),
                shared_genres: title.genre_ids()?.intersection(&genres).count(),
            })
        })
        .collect::<Result<Vec<_>, CatalogError>>()?;
    suggested(&mut candidates, now);
    *ids = candidates.into_iter().map(|title| title.id).collect();
    Ok(())
}

/// Sorts a grid. Ties always end with the ID, so pages never overlap.
pub(super) fn sort(
    tx: &Transaction<'_>,
    titles: &HashMap<i64, Known>,
    ids: &mut Vec<i64>,
    source: LibrarySource,
    order: LibrarySort,
    now: i64,
) -> Result<(), CatalogError> {
    let collection = match source {
        LibrarySource::Collection(key) => Some(collections::row_id(tx, key)?),
        LibrarySource::Shelf(Shelf::Watchlist) => {
            Some(collections::row_id(tx, CollectionKey::Watchlist)?)
        }
        LibrarySource::All | LibrarySource::Shelf(_) => None,
    };
    let newest = |value: Option<i64>| std::cmp::Reverse(value);
    match order {
        LibrarySort::Smart => match (source, collection) {
            (_, Some(collection)) => suggest(tx, titles, ids, collection, now)?,
            (LibrarySource::Shelf(shelf), None) => {
                let mut placed: Vec<_> = ids.iter().map(|id| (*id, titles[id].placement)).collect();
                sort_shelf(shelf, &mut placed);
                *ids = placed.into_iter().map(|(id, _)| id).collect();
            }
            _ => ids.sort_by_key(|id| {
                let title = &titles[id];
                let latest = title.placement.last_activity.max(title.added_at(None));
                (newest(latest), *id)
            }),
        },
        LibrarySort::LastWatched => ids.sort_by_key(|id| {
            let title = &titles[id];
            (
                newest(title.placement.last_activity),
                newest(title.added_at(collection)),
                *id,
            )
        }),
        LibrarySort::RecentlyAdded => {
            ids.sort_by_key(|id| (newest(titles[id].added_at(collection)), *id));
        }
        LibrarySort::Title => {
            ids.sort_by_cached_key(|id| (titles[id].name.to_lowercase(), *id));
        }
        LibrarySort::NewestRelease => {
            ids.sort_by_key(|id| (std::cmp::Reverse(titles[id].year), *id));
        }
    }
    Ok(())
}

/// Whether a grid of `source` holds this title.
pub(super) fn holds(
    tx: &Transaction<'_>,
    source: LibrarySource,
) -> Result<impl Fn(&Known) -> bool, CatalogError> {
    let collection = match source {
        LibrarySource::Collection(key) => Some(collections::row_id(tx, key)?),
        _ => None,
    };
    Ok(move |title: &Known| match source {
        LibrarySource::All => true,
        LibrarySource::Shelf(shelf) => title.placement.shelf == Some(shelf),
        LibrarySource::Collection(_) => title.added_at(collection).is_some(),
    })
}

pub(super) fn page(
    tx: &Transaction<'_>,
    request: &ShelvesRequest,
    now: i64,
) -> Result<ShelvesPage, CatalogError> {
    let titles = known(tx, now)?;
    let mut rows = Vec::new();
    for shelf in Shelf::ALL {
        let mut ids: Vec<i64> = titles
            .iter()
            .filter(|(_, title)| {
                title.placement.shelf == Some(shelf) && request.kind.accepts(title.kind)
            })
            .map(|(id, _)| *id)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let source = LibrarySource::Shelf(shelf);
        sort(tx, &titles, &mut ids, source, LibrarySort::Smart, now)?;
        let total = ids.len();
        ids.truncate(request.per_shelf);
        rows.push(ShelfRow {
            shelf,
            total,
            entries: query::entries(tx, &ids, &titles)?,
        });
    }
    Ok(ShelvesPage {
        rows,
        collections: collections::all(tx)?,
    })
}

#[cfg(test)]
#[path = "catalog_shelves_tests.rs"]
mod tests;
