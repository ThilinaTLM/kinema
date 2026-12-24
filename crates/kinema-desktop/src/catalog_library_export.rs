//! Read-only collection of personal records for the portable export. Runs on
//! the catalog owner inside one transaction, so the snapshot is consistent.
//! Row IDs are used only to group records here; they never leave this module.
use super::*;
use kinema_core::{
    catalog_normalized::ExternalIdentifier,
    library::WatchState,
    library_export::{
        ExportCollection, ExportCollectionRef, ExportEpisode, ExportMembership, ExportProgress,
        ExportSource, ExportWatched, LibraryExport,
    },
};
use std::collections::BTreeMap;

/// Titles with any personal record: a collection, movie state, or episode state.
const PERSONAL_TITLES: &str = "WITH personal(id) AS (
 SELECT title_id FROM collection_items
 UNION SELECT title_id FROM continue_hidden
 UNION SELECT title_id FROM dismissed_titles
 UNION SELECT title_id FROM movie_watch_state
 UNION SELECT title_id FROM movie_playback_progress
 UNION SELECT s.series_id FROM episode_watch_state w JOIN episodes e ON e.id=w.episode_id JOIN seasons s ON s.id=e.season_id
 UNION SELECT s.series_id FROM episode_playback_progress p JOIN episodes e ON e.id=p.episode_id JOIN seasons s ON s.id=e.season_id
)";

pub(super) fn export(
    tx: &Transaction<'_>,
    exported_at: i64,
) -> Result<LibraryExport, CatalogError> {
    let mut sources = BTreeMap::<i64, ExportSource>::new();
    let mut stmt = tx.prepare(&format!(
        "{PERSONAL_TITLES} SELECT t.id,t.kind FROM titles t JOIN personal ON personal.id=t.id"
    ))?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (id, kind) = row?;
        let kind = match kind.as_str() {
            "movie" => MediaKind::Movie,
            "series" => MediaKind::Series,
            _ => return Err(CatalogError::InvalidCache),
        };
        sources.insert(
            id,
            ExportSource {
                kind,
                identifiers: Vec::new(),
                collections: Vec::new(),
                hidden_at: None,
                dismissed_at: None,
                watched: None,
                progress: None,
                episodes: Vec::new(),
            },
        );
    }
    let mut stmt = tx.prepare(&format!(
        "{PERSONAL_TITLES} SELECT i.title_id,i.namespace,i.external_id FROM title_identifiers i JOIN personal ON personal.id=i.title_id ORDER BY i.title_id,i.namespace,i.media_kind,i.external_id"
    ))?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            ExternalIdentifier {
                namespace: r.get(1)?,
                external_id: r.get(2)?,
            },
        ))
    })? {
        let (id, identifier) = row?;
        source(&mut sources, id)?.identifiers.push(identifier);
    }
    let mut names = BTreeMap::new();
    let mut custom = Vec::new();
    for collection in collections::all(tx)? {
        let reference = match collection.key {
            CollectionKey::Watchlist => ExportCollectionRef::Watchlist,
            CollectionKey::Favorites => ExportCollectionRef::Favorites,
            CollectionKey::Custom(_) => {
                let name = collection.name.ok_or(CatalogError::InvalidCache)?;
                custom.push(ExportCollection {
                    name: name.clone(),
                    created_at: collection.created_at,
                });
                ExportCollectionRef::Custom(name)
            }
        };
        names.insert(collection.id, reference);
    }
    let mut stmt = tx.prepare("SELECT title_id,collection_id,added_at FROM collection_items")?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (id, collection, added_at) = row?;
        let collection = names
            .get(&collection)
            .ok_or(CatalogError::InvalidCache)?
            .clone();
        source(&mut sources, id)?
            .collections
            .push(ExportMembership {
                collection,
                added_at,
            });
    }
    let mut stmt = tx.prepare("SELECT title_id,hidden_at FROM continue_hidden")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (id, hidden_at) = row?;
        source(&mut sources, id)?.hidden_at = Some(hidden_at);
    }
    let mut stmt = tx.prepare("SELECT title_id,dismissed_at FROM dismissed_titles")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (id, dismissed_at) = row?;
        source(&mut sources, id)?.dismissed_at = Some(dismissed_at);
    }
    let mut stmt = tx.prepare("SELECT title_id,watched,updated_at FROM movie_watch_state")?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            WatchState {
                watched: r.get(1)?,
                updated_at: r.get(2)?,
            },
        ))
    })? {
        let (id, state) = row?;
        source(&mut sources, id)?.watched = Some(state);
    }
    let mut stmt = tx.prepare(
        "SELECT title_id,position_ms,duration_ms,updated_at FROM movie_playback_progress",
    )?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, progress(r, 1)?)))? {
        let (id, progress) = row?;
        source(&mut sources, id)?.progress = Some(progress);
    }
    let mut stmt = tx.prepare(
        "SELECT s.series_id,s.season_number,e.episode_number,w.watched,w.updated_at,p.position_ms,p.duration_ms,p.updated_at
         FROM episodes e JOIN seasons s ON s.id=e.season_id
         LEFT JOIN episode_watch_state w ON w.episode_id=e.id
         LEFT JOIN episode_playback_progress p ON p.episode_id=e.id
         WHERE w.episode_id IS NOT NULL OR p.episode_id IS NOT NULL",
    )?;
    for row in stmt.query_map([], |r| {
        let watched = match (r.get::<_, Option<bool>>(3)?, r.get::<_, Option<i64>>(4)?) {
            (Some(watched), Some(updated_at)) => Some(ExportWatched {
                watched,
                updated_at,
            }),
            _ => None,
        };
        let progress = match r.get::<_, Option<i64>>(5)? {
            Some(_) => Some(progress(r, 5)?),
            None => None,
        };
        Ok((
            r.get::<_, i64>(0)?,
            ExportEpisode {
                season: r.get(1)?,
                episode: r.get(2)?,
                watched,
                progress,
            },
        ))
    })? {
        let (id, episode) = row?;
        source(&mut sources, id)?.episodes.push(episode);
    }
    Ok(LibraryExport::build(
        exported_at,
        custom,
        sources.into_values(),
    ))
}

fn progress(r: &rusqlite::Row<'_>, first: usize) -> rusqlite::Result<ExportProgress> {
    Ok(ExportProgress {
        position_ms: r.get(first)?,
        duration_ms: r.get(first + 1)?,
        updated_at: r.get(first + 2)?,
    })
}

/// Every personal row belongs to a title the first query found; anything else
/// is a storage inconsistency, reported rather than silently left out.
fn source(
    sources: &mut BTreeMap<i64, ExportSource>,
    id: i64,
) -> Result<&mut ExportSource, CatalogError> {
    sources.get_mut(&id).ok_or(CatalogError::InvalidCache)
}
