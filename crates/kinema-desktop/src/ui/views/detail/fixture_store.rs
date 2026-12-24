//! Design-lab personal store. A throwaway SQLite catalog holds a Local fixture
//! title and its [`FixtureRecords`], behind the same catalog worker and
//! `CatalogService` personal operations the app uses, so a lab Refresh
//! re-reads Library membership, watched marks and progress from storage.
//! Only the personal (local) queue is served: metadata and search fail as
//! offline, so the lab never reaches the network.
use super::fixtures::{FixtureRecords, fixture_episode_id, local_fixture_episodes};
use crate::{
    catalog::{
        CatalogError, CatalogService,
        library::{EpisodeRef, LibraryOperation, LibraryResult, TitleRef},
        playback_progress::{PlaybackProgressOperation, PlaybackProgressResult},
    },
    catalog_worker::{Backend, CatalogWorker, Snapshot},
    controllers::coordinator::BrowseTitle,
};
use kinema_core::{
    MediaKind,
    catalog::SearchQuery,
    catalog_normalized::{CanonicalTitle, FieldValue},
    library::{EpisodeId, TitleId},
    watch_progress::{PlaybackObservation, PlaybackProgressTarget},
};
use std::collections::BTreeMap;

const OFFLINE: &str = "The design lab is offline.";
/// Fetch evidence row for the title's detail import (and its fields).
const TITLE_FETCH: i64 = 1;

/// Owns the catalog and its temporary directory (removed with the worker).
pub(crate) struct LabStore {
    service: CatalogService,
    _dir: tempfile::TempDir,
}

impl Backend for LabStore {
    fn local_work(&mut self, operation: &LibraryOperation) -> Result<LibraryResult, String> {
        self.service
            .library_operation(operation.clone())
            .map_err(crate::catalog::diagnostic_error)
    }
    fn read(&mut self, _: &SearchQuery) -> Result<Option<Snapshot>, String> {
        Err(OFFLINE.into())
    }
    fn refresh(&mut self, _: &SearchQuery) -> Result<Snapshot, String> {
        Err(OFFLINE.into())
    }
}

/// Start a catalog worker over a fresh lab store for `title` (Local only).
/// Opening and seeding run on the worker thread, never on the UI thread.
pub(crate) fn spawn(title: &BrowseTitle, records: FixtureRecords) -> Result<CatalogWorker, String> {
    let BrowseTitle::Local(local) = title else {
        return Err("Only saved (Local) fixture titles have a lab store.".into());
    };
    let metadata = local.metadata.clone();
    CatalogWorker::spawn(move || open(&metadata, &records)).map_err(|error| error.to_string())
}

/// Create the temporary catalog, write the title's canonical rows and then
/// its personal records through the production write operations.
pub(crate) fn open(
    metadata: &CanonicalTitle,
    records: &FixtureRecords,
) -> Result<LabStore, String> {
    let dir = tempfile::tempdir().map_err(|error| error.kind().to_string())?;
    let mut service = CatalogService::open(&dir.path().join("catalog.sqlite3"))
        .map_err(crate::catalog::diagnostic_error)?;
    seed(&mut service, metadata, records).map_err(crate::catalog::diagnostic_error)?;
    Ok(LabStore { service, _dir: dir })
}

fn seed(
    service: &mut CatalogService,
    metadata: &CanonicalTitle,
    records: &FixtureRecords,
) -> Result<(), CatalogError> {
    service.lab_seed(&canonical_sql(metadata)?)?;
    let id = TitleId::new(metadata.id).ok_or(CatalogError::InvalidCache)?;
    let title = TitleRef::Canonical(id);
    if let Some(added_at) = records.added_at {
        service.library_operation(LibraryOperation::SetCollected {
            collection: kinema_core::library::CollectionKey::Watchlist,
            title: title.clone(),
            saved: true,
            restore_added_at: Some(added_at),
        })?;
    }
    if let Some(watched) = records.movie_watched {
        service.library_operation(LibraryOperation::SetMovieWatched {
            title: title.clone(),
            watched,
        })?;
    }
    for &(season, number, watched) in &records.episode_watch {
        service.library_operation(LibraryOperation::SetEpisodeWatched {
            episode: EpisodeRef::Canonical(episode_id(season, number)?),
            watched,
        })?;
    }
    if let Some((position, duration)) = records.movie_checkpoint {
        checkpoint(
            service,
            PlaybackProgressTarget::Movie(id),
            position,
            duration,
        )?;
    }
    if let Some((season, number, position, duration)) = records.episode_checkpoint {
        checkpoint(
            service,
            PlaybackProgressTarget::Episode(episode_id(season, number)?),
            position,
            duration,
        )?;
    }
    Ok(())
}

fn episode_id(season: u32, number: u32) -> Result<EpisodeId, CatalogError> {
    EpisodeId::new(fixture_episode_id(season, number)).ok_or(CatalogError::InvalidCache)
}

/// A finished playback run that stopped at `position`: the same begin and
/// complete operations the player issues.
fn checkpoint(
    service: &mut CatalogService,
    target: PlaybackProgressTarget,
    position: i64,
    duration: Option<i64>,
) -> Result<(), CatalogError> {
    let run = match service.library_operation(LibraryOperation::PlaybackProgress(
        PlaybackProgressOperation::BeginRun {
            target,
            start_over: false,
        },
    ))? {
        LibraryResult::PlaybackProgress(PlaybackProgressResult::Applied(run)) => run,
        _ => return Err(CatalogError::InvalidCache),
    };
    let observation =
        PlaybackObservation::new(position, duration).ok_or(CatalogError::InvalidCache)?;
    service.library_operation(LibraryOperation::PlaybackProgress(
        PlaybackProgressOperation::CompleteRun {
            target,
            run: run.active_run,
            epoch: run.epoch,
            observation: Some(observation),
        },
    ))?;
    Ok(())
}

fn sql_value(value: &FieldValue) -> Result<String, CatalogError> {
    let text = |s: &str| format!("'{}'", s.replace('\'', "''"));
    Ok(match value {
        FieldValue::Text(s) => text(s),
        FieldValue::Integer(n) => n.to_string(),
        FieldValue::Labels(labels) => {
            text(&serde_json::to_string(labels).map_err(|_| CatalogError::InvalidCache)?)
        }
    })
}

/// `INSERT` of one row whose columns are the record's field names, and,
/// separately, of the provenance every stored field carries (`owner` =
/// `title_id`/`episode_id`; it cites the title fetch, written in between).
fn insert(
    table: &str,
    owner: (&str, i64),
    fixed: &[(&str, String)],
    fields: &BTreeMap<String, FieldValue>,
) -> Result<(String, String), CatalogError> {
    let mut columns = Vec::new();
    let mut values = Vec::new();
    for (column, value) in fixed {
        columns.push((*column).to_owned());
        values.push(value.clone());
    }
    for (name, value) in fields {
        // Field names come from the fixture's own canonical record, never input.
        if !name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            return Err(CatalogError::InvalidCache);
        }
        columns.push(name.clone());
        values.push(sql_value(value)?);
    }
    let row = format!(
        "INSERT INTO {table}({}) VALUES ({});\n",
        columns.join(","),
        values.join(",")
    );
    let (column, id) = owner;
    let mut provenance = String::new();
    for name in fields.keys() {
        provenance += &format!(
            "INSERT INTO field_provenance({column},field_name,supplied_by,quality,fetch_state_id,observed_at) VALUES ({id},'{name}','cinemeta','detail',{TITLE_FETCH},1);\n"
        );
    }
    Ok((row, provenance))
}

/// The fixture title as canonical rows, with detail-complete fetch evidence
/// for the title and each season (so show and season tallies are known), and
/// its external identifiers.
fn canonical_sql(metadata: &CanonicalTitle) -> Result<String, CatalogError> {
    let kind = match metadata.kind {
        MediaKind::Movie => "movie",
        MediaKind::Series => "series",
    };
    let id = metadata.id;
    let common = |id: i64| {
        vec![
            ("id", id.to_string()),
            ("locale", "'en-US'".to_owned()),
            ("updated_at", "1".to_owned()),
        ]
    };
    let fetch = |fetch: i64, owner: &str, owner_id: i64, key: &str| {
        format!(
            "INSERT INTO metadata_fetches(id,{owner},provider,resource_key,locale,fetched_at,success_kind,completeness) VALUES ({fetch},{owner_id},'cinemeta','{key}','en-US',1,'data','detail');\n"
        )
    };
    let mut fixed = common(id);
    fixed.push(("kind", format!("'{kind}'")));
    let (mut sql, provenance) = insert("titles", ("title_id", id), &fixed, &metadata.fields)?;
    sql += &fetch(TITLE_FETCH, "title_id", id, "lab-title");
    sql += &provenance;
    for identifier in &metadata.identifiers {
        sql += &format!(
            "INSERT INTO title_identifiers(namespace,media_kind,external_id,title_id,fetch_state_id,observed_at) VALUES ({},'{kind}',{},{id},{TITLE_FETCH},1);\n",
            sql_value(&FieldValue::Text(identifier.namespace.clone()))?,
            sql_value(&FieldValue::Text(identifier.external_id.clone()))?,
        );
    }
    if metadata.kind == MediaKind::Series {
        let episodes = local_fixture_episodes();
        let mut counts = BTreeMap::<u32, i64>::new();
        for episode in &episodes {
            *counts.entry(episode.season).or_default() += 1;
        }
        let season_id = |season: u32| 900 + i64::from(season);
        for (season, count) in &counts {
            let row = season_id(*season);
            let fixed = [
                ("id", row.to_string()),
                ("series_id", id.to_string()),
                ("series_kind", "'series'".to_owned()),
                ("season_number", season.to_string()),
                ("locale", "'en-US'".to_owned()),
                ("updated_at", "1".to_owned()),
            ];
            let fields =
                BTreeMap::from([("episode_count".to_owned(), FieldValue::Integer(*count))]);
            let (insert_row, provenance) = insert("seasons", ("season_id", row), &fixed, &fields)?;
            sql += &insert_row;
            sql += &provenance;
            sql += &fetch(row, "season_id", row, &format!("lab-season-{season}"));
        }
        for episode in &episodes {
            let mut fixed = common(episode.metadata.id);
            fixed.push(("season_id", season_id(episode.season).to_string()));
            fixed.push(("episode_number", episode.metadata.number.to_string()));
            let (row, provenance) = insert(
                "episodes",
                ("episode_id", episode.metadata.id),
                &fixed,
                &episode.metadata.fields,
            )?;
            sql += &row;
            sql += &provenance;
        }
    }
    Ok(sql)
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[path = "fixture_store_tests.rs"]
mod tests;
