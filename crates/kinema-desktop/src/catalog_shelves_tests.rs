use super::*;
use crate::catalog::playback_progress::{PlaybackProgressOperation, PlaybackProgressResult};
use kinema_core::{library::EpisodeId, watch_progress::PlaybackObservation};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn title(id: i64) -> TitleRef {
    match TitleId::new(id) {
        Some(id) => TitleRef::Canonical(id),
        None => panic!("title id"),
    }
}
/// Movies 1 and 2, and series 3 with two aired episodes and one next week.
fn open() -> Result<(tempfile::TempDir, CatalogService), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let service = CatalogService::open(&dir.path().join("catalog"))?;
    service.connection.execute_batch(
        "INSERT INTO titles(id,kind,name,status,genres_json,locale,updated_at) VALUES
          (1,'movie','Heat',NULL,'[\"Crime\"]','en-US',1),(2,'movie','Ran',NULL,'[\"Drama\"]','en-US',1),(3,'series','Severance','Returning Series',NULL,'en-US',1);
         INSERT INTO seasons(id,series_id,series_kind,season_number,episode_count,locale,updated_at) VALUES (10,3,'series',1,3,'en-US',1);
         INSERT INTO episodes(id,season_id,episode_number,air_date,locale,updated_at) VALUES
          (100,10,1,'2020-01-01','en-US',1),(101,10,2,'2020-01-08','en-US',1),(102,10,3,date('now','+7 days'),'en-US',1);",
    )?;
    for id in 1..=3 {
        record_origin(&service, id)?;
    }
    Ok((dir, service))
}
/// Stored facts name the fetch they came from.
fn record_origin(service: &CatalogService, id: i64) -> Result<(), rusqlite::Error> {
    service.connection.execute_batch(&format!(
        "INSERT INTO metadata_fetches(id,title_id,provider,resource_key,locale,fetched_at,success_kind,completeness) VALUES({id}000,{id},'cinemeta','origin','en-US',1,'data','detail');
         INSERT INTO field_provenance(title_id,field_name,supplied_by,quality,fetch_state_id,observed_at)
          SELECT {id},f.column1,'cinemeta','detail',{id}000,1 FROM (VALUES ('name'),('status'),('genres_json')) f
          JOIN titles t ON t.id={id} WHERE CASE f.column1 WHEN 'name' THEN t.name WHEN 'status' THEN t.status ELSE t.genres_json END IS NOT NULL;"
    ))
}
fn shelves(service: &mut CatalogService) -> Result<Vec<(Shelf, Vec<i64>)>, CatalogError> {
    let LibraryResult::Shelves(page) =
        service.library_operation(LibraryOperation::Shelves(ShelvesRequest {
            kind: LibraryKind::All,
            per_shelf: 10,
        }))?
    else {
        panic!("shelves")
    };
    Ok(page
        .rows
        .into_iter()
        .map(|row| {
            assert_eq!(row.total, row.entries.len());
            let ids = row.entries.iter().map(|entry| entry.metadata.id).collect();
            (row.shelf, ids)
        })
        .collect())
}
fn collect(
    service: &mut CatalogService,
    id: i64,
    collection: CollectionKey,
    at: i64,
) -> Result<(), CatalogError> {
    service
        .library_operation(LibraryOperation::SetCollected {
            title: title(id),
            collection,
            saved: true,
            restore_added_at: Some(at),
        })
        .map(|_| ())
}
fn stop_at(
    service: &mut CatalogService,
    target: PlaybackProgressTarget,
    minutes: i64,
) -> TestResult {
    let PlaybackProgressResult::Applied(begun) =
        service.playback_progress_operation(PlaybackProgressOperation::BeginRun {
            target,
            start_over: false,
        })?
    else {
        panic!("begin")
    };
    let Some(observation) = PlaybackObservation::new(minutes * 60_000, Some(120 * 60_000)) else {
        panic!("observation")
    };
    service.playback_progress_operation(PlaybackProgressOperation::Save {
        target,
        run: begun.active_run,
        epoch: begun.epoch,
        observation,
    })?;
    Ok(())
}
fn movie(id: i64) -> PlaybackProgressTarget {
    match TitleId::new(id) {
        Some(id) => PlaybackProgressTarget::Movie(id),
        None => panic!("title id"),
    }
}
fn watch_episode(service: &mut CatalogService, id: i64) -> Result<(), CatalogError> {
    let Some(id) = EpisodeId::new(id) else {
        panic!("episode id")
    };
    service
        .library_operation(LibraryOperation::SetEpisodeWatched {
            episode: EpisodeRef::Canonical(id),
            watched: true,
        })
        .map(|_| ())
}

#[test]
fn titles_move_through_the_shelves_as_they_are_watched() -> TestResult {
    let (_dir, mut service) = open()?;
    assert!(shelves(&mut service)?.is_empty());
    collect(&mut service, 1, CollectionKey::Watchlist, 5)?;
    collect(&mut service, 2, CollectionKey::Favorites, 6)?;
    // Favorites alone puts a title on no shelf.
    assert_eq!(shelves(&mut service)?, [(Shelf::Watchlist, vec![1])]);
    // Started titles appear whether they were saved or not.
    stop_at(&mut service, movie(2), 30)?;
    watch_episode(&mut service, 100)?;
    assert_eq!(
        shelves(&mut service)?,
        [(Shelf::Continue, vec![3, 2]), (Shelf::Watchlist, vec![1])]
    );
    watch_episode(&mut service, 101)?;
    service.library_operation(LibraryOperation::SetMovieWatched {
        title: title(2),
        watched: true,
    })?;
    assert_eq!(
        shelves(&mut service)?,
        [
            (Shelf::Watchlist, vec![1]),
            (Shelf::CaughtUp, vec![3]),
            (Shelf::Watched, vec![2])
        ]
    );
    Ok(())
}

#[test]
fn a_hidden_title_returns_only_after_newer_activity() -> TestResult {
    let (_dir, mut service) = open()?;
    stop_at(&mut service, movie(1), 30)?;
    let hide = |service: &mut CatalogService, hidden| {
        service.library_operation(LibraryOperation::SetContinueHidden {
            title: title(1),
            hidden,
        })
    };
    let LibraryResult::ContinueHidden(personal) = hide(&mut service, true)? else {
        panic!("hidden")
    };
    assert!(personal.has_resume, "the position stays");
    assert!(shelves(&mut service)?.is_empty());
    hide(&mut service, false)?;
    assert_eq!(shelves(&mut service)?, [(Shelf::Continue, vec![1])]);
    hide(&mut service, true)?;
    stop_at(&mut service, movie(1), 40)?;
    assert_eq!(shelves(&mut service)?, [(Shelf::Continue, vec![1])]);
    Ok(())
}

#[test]
fn collections_are_named_once_and_come_back_whole() -> TestResult {
    let (_dir, mut service) = open()?;
    let create = |service: &mut CatalogService, name: &str, first: Option<TitleRef>| {
        service.library_operation(LibraryOperation::CreateCollection {
            name: name.into(),
            title: first,
        })
    };
    let LibraryResult::CollectionCreated { id, personal } =
        create(&mut service, " Horror  night ", Some(title(1)))?
    else {
        panic!("created")
    };
    let key = CollectionKey::Custom(id);
    assert!(personal.is_some_and(|personal| personal.is_in(key)));
    for taken in ["horror NIGHT", "watchlist", "All"] {
        assert_eq!(
            create(&mut service, taken, None).err(),
            Some(CatalogError::CollectionExists),
            "{taken}"
        );
    }
    assert_eq!(
        create(&mut service, "  ", None).err(),
        Some(CatalogError::InvalidCollectionName)
    );
    collect(&mut service, 2, key, 9)?;
    let list = |service: &mut CatalogService| {
        let query = LibraryQuery {
            source: LibrarySource::Collection(key),
            sort: LibrarySort::Title,
            limit: 10,
            ..Default::default()
        };
        match service.library_operation(LibraryOperation::List(query))? {
            LibraryResult::Page(page) => Ok(page
                .entries
                .iter()
                .map(|e| e.metadata.id)
                .collect::<Vec<_>>()),
            _ => panic!("page"),
        }
    };
    assert_eq!(list(&mut service)?, [1, 2]);
    // Renaming only its case is not a clash with itself.
    service.library_operation(LibraryOperation::RenameCollection {
        id,
        name: "HORROR NIGHT".into(),
    })?;
    let LibraryResult::CollectionDeleted(deleted) =
        service.library_operation(LibraryOperation::DeleteCollection(id))?
    else {
        panic!("deleted")
    };
    assert_eq!(
        list(&mut service).err(),
        Some(CatalogError::MissingCollection)
    );
    let left: i64 =
        service
            .connection
            .query_row("SELECT count(*) FROM collection_items", [], |r| r.get(0))?;
    assert_eq!(left, 0);
    let LibraryResult::CollectionRestored(restored) =
        service.library_operation(LibraryOperation::RestoreCollection(deleted))?
    else {
        panic!("restored")
    };
    assert_eq!(restored, id);
    assert_eq!(list(&mut service)?, [1, 2]);
    let dates: Vec<i64> = service
        .connection
        .prepare("SELECT added_at FROM collection_items WHERE title_id=2")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    assert_eq!(dates, [9]);
    Ok(())
}

#[test]
fn suggested_order_prefers_genres_the_user_watches_now() -> TestResult {
    let (_dir, mut service) = open()?;
    service.connection.execute_batch(
        "INSERT INTO titles(id,kind,name,genres_json,locale,updated_at) VALUES (4,'movie','Thief','[\"Crime\"]','en-US',1);",
    )?;
    record_origin(&service, 4)?;
    collect(&mut service, 4, CollectionKey::Watchlist, 5)?;
    collect(&mut service, 2, CollectionKey::Watchlist, 6)?;
    // Without history the newest added comes first.
    assert_eq!(shelves(&mut service)?, [(Shelf::Watchlist, vec![2, 4])]);
    service.library_operation(LibraryOperation::SetMovieWatched {
        title: title(1),
        watched: true,
    })?;
    assert_eq!(
        shelves(&mut service)?,
        [(Shelf::Watchlist, vec![4, 2]), (Shelf::Watched, vec![1])]
    );
    Ok(())
}
