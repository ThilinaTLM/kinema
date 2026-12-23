use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn request(only: Option<i64>) -> ShowRefreshRequest {
    ShowRefreshRequest {
        providers: vec![ProviderId::Tmdb, ProviderId::Cinemeta],
        only: only.and_then(EpisodeId::new),
    }
}
/// Series 1 (IMDb only), 2 (TMDB) and 3 (ended, with its next episode known),
/// each with its first episode watched.
fn open() -> Result<(tempfile::TempDir, CatalogService), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let service = CatalogService::open(&dir.path().join("catalog"))?;
    for (id, status, namespace, external) in [
        (1, "Continuing", "imdb", "tt0000001"),
        (2, "Returning Series", "tmdb", "22"),
        (3, "Ended", "imdb", "tt0000003"),
    ] {
        service.connection.execute_batch(&format!(
            "INSERT INTO titles(id,kind,name,status,locale,updated_at) VALUES ({id},'series','Show','{status}','en-US',1);
             INSERT INTO metadata_fetches(id,title_id,provider,resource_key,locale,fetched_at,success_kind,completeness) VALUES({id}000,{id},'cinemeta','anchor','en-US',1,'data','summary');
             INSERT INTO title_identifiers(namespace,media_kind,external_id,title_id,fetch_state_id,observed_at) VALUES('{namespace}','series','{external}',{id},{id}000,1);
             INSERT INTO seasons(id,series_id,series_kind,season_number,episode_count,locale,updated_at) VALUES ({id}0,{id},'series',1,2,'en-US',1);
             INSERT INTO episodes(id,season_id,episode_number,air_date,locale,updated_at) VALUES ({id}01,{id}0,1,'2020-01-01','en-US',1),({id}02,{id}0,2,'2020-01-08','en-US',1);
             INSERT INTO episode_watch_state(episode_id,watched,updated_at) VALUES ({id}01,1,{id});"
        ))?;
    }
    Ok((dir, service))
}
fn cinemeta(id: &str) -> Job {
    match ImdbId::new(id) {
        Ok(id) => Job::Cinemeta(id),
        Err(_) => panic!("IMDb ID"),
    }
}

#[test]
fn only_unfinished_shows_are_refreshed_latest_first() -> TestResult {
    let (_dir, mut service) = open()?;
    let tmdb = Job::Tmdb(TmdbQuery::Details {
        kind: MediaKind::Series,
        id: 22,
    });
    assert_eq!(
        service.show_refresh_jobs(&request(None))?,
        [tmdb.clone(), cinemeta("tt0000001")]
    );
    // An episode the user finished asks about its own show.
    assert_eq!(service.show_refresh_jobs(&request(Some(201)))?, [tmdb]);
    assert_eq!(service.show_refresh_jobs(&request(Some(9)))?, []);
    // The next episode of an ended show is unknown: its listing is needed.
    service
        .connection
        .execute("DELETE FROM episodes WHERE id=302", [])?;
    assert!(
        service
            .show_refresh_jobs(&request(None))?
            .contains(&cinemeta("tt0000003"))
    );
    // Not watched any more: nothing to follow.
    service
        .connection
        .execute("UPDATE episode_watch_state SET watched=0", [])?;
    assert_eq!(service.show_refresh_jobs(&request(None))?, []);
    Ok(())
}

#[test]
fn a_failed_attempt_waits_for_its_next_turn() -> TestResult {
    let (_dir, mut service) = open()?;
    let jobs = service.show_refresh_jobs(&request(None))?;
    let answers = jobs
        .into_iter()
        .map(|job| (job, Err(CatalogError::Network)))
        .collect();
    assert_eq!(service.save_show_refresh(&request(None), answers)?, 0);
    assert_eq!(service.show_refresh_jobs(&request(None))?, []);
    Ok(())
}
