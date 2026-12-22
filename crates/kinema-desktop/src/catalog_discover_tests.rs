use super::*;
use crate::credentials::SecretString;
use std::{
    io::{Read, Write},
    net::TcpListener,
};
use url::Url;

type TestResult = Result<(), Box<dyn std::error::Error>>;
const MOVIES: Option<MediaKind> = Some(MediaKind::Movie);

fn request(kind: Option<MediaKind>) -> DiscoverRequest {
    DiscoverRequest {
        kind,
        personal: true,
        day: 0,
        force: Force::None,
    }
}
/// Movie 1 (TMDB 501) is watched, movie 2 (IMDb only) is in progress, movie 3
/// (TMDB 503) was marked unwatched again, series 4 has a watched episode.
fn open(dir: &tempfile::TempDir) -> Result<CatalogService, Box<dyn std::error::Error>> {
    let service = CatalogService::open(&dir.path().join("catalog"))?;
    service.connection.execute_batch(
        "INSERT INTO titles(id,kind,name,genres_json,locale,updated_at) VALUES
            (1,'movie','Seed','[\"Drama\"]','en-US',1),(2,'movie',NULL,NULL,'en-US',1),
            (3,'movie',NULL,NULL,'en-US',1),(4,'series',NULL,NULL,'en-US',1);
        INSERT INTO metadata_fetches(id,title_id,provider,resource_key,locale,fetched_at,success_kind,completeness) VALUES
            (901,1,'tmdb','a','en-US',1,'data','summary'),(902,2,'cinemeta','a','en-US',1,'data','summary'),
            (903,3,'tmdb','a','en-US',1,'data','summary'),(904,4,'tmdb','a','en-US',1,'data','summary');
        INSERT INTO field_provenance(title_id,field_name,supplied_by,quality,fetch_state_id,observed_at) VALUES
            (1,'name','tmdb','detail',901,1),(1,'genres_json','tmdb','detail',901,1);
        INSERT INTO title_identifiers(namespace,media_kind,external_id,title_id,fetch_state_id,observed_at) VALUES
            ('tmdb','movie','501',1,901,1),('imdb','movie','tt0000002',2,902,1),
            ('tmdb','movie','503',3,903,1),('tmdb','series','504',4,904,1);
        INSERT INTO movie_watch_state(title_id,watched,updated_at) VALUES (1,1,50),(3,0,60);
        INSERT INTO movie_playback_progress(title_id,position_ms,updated_at,revision) VALUES (2,1000,40,1);
        INSERT INTO seasons(id,series_id,series_kind,season_number,locale,updated_at) VALUES (10,4,'series',1,'en-US',1);
        INSERT INTO episodes(id,season_id,episode_number,locale,updated_at) VALUES (100,10,1,'en-US',1);
        INSERT INTO episode_watch_state(episode_id,watched,updated_at) VALUES (100,1,70);",
    )?;
    Ok(service)
}
fn answer(feed: Feed, ids: &[u64]) -> (Job, Result<Answer, TmdbError>) {
    let kind = feed.media_kind();
    let titles = ids
        .iter()
        .map(|id| TmdbTitle {
            id: *id,
            kind,
            name: format!("Title {id}"),
            overview: None,
            release_info: None,
            poster_url: None,
            display: Default::default(),
            imdb: None,
        })
        .collect();
    let page = crate::tmdb::TmdbPage {
        titles,
        page: 1,
        total_pages: 1,
    };
    (
        Job::Feed(feed),
        Ok(Answer::Feed(Box::new(TmdbData::Page(page)), Vec::new())),
    )
}
fn shown(page: &DiscoverPage, key: RowKey) -> Vec<u64> {
    page.rows
        .iter()
        .filter(|row| row.key == key)
        .flat_map(|row| row.titles.iter().map(|title| title.id))
        .collect()
}
fn map_job() -> Result<Job, Box<dyn std::error::Error>> {
    Ok(Job::Map {
        kind: MediaKind::Movie,
        imdb: ImdbId::new("tt0000002")?,
    })
}

#[test]
fn activity_picks_seeds_and_lists_the_due_feeds() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut service = open(&dir)?;
    let movie = MediaKind::Movie;
    assert_eq!(
        service.discover_jobs(&request(MOVIES))?,
        [
            Job::Feed(Feed::Trending(movie)),
            Job::Feed(Feed::NewInGenre(movie, 18)),
            Job::Feed(Feed::Recommendations(movie, 501)),
            map_job()?,
        ]
    );
    let jobs = service.discover_jobs(&request(None))?;
    assert!(jobs.contains(&Job::Feed(Feed::Recommendations(MediaKind::Series, 504))));
    let page = service.read_discover(&request(MOVIES))?;
    assert!(page.has_seeds && page.remaining == 4);
    assert!(page.rows.iter().all(|row| row.state == RowState::Loading));

    // Personal rows off: only trending, and nothing about seeds.
    let off = DiscoverRequest {
        personal: false,
        ..request(MOVIES)
    };
    assert_eq!(
        service.discover_jobs(&off)?,
        [Job::Feed(Feed::Trending(movie))]
    );
    assert!(!service.read_discover(&off)?.has_seeds);
    Ok(())
}

#[test]
fn answers_fill_the_page_and_a_mapped_seed_gets_its_feed() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut service = open(&dir)?;
    let movie = MediaKind::Movie;
    let recommended: Vec<u64> = (600..610).chain([503]).collect();
    let page = service.save_discover(
        &request(MOVIES),
        vec![
            answer(Feed::Trending(movie), &[700, 501, 503]),
            answer(Feed::NewInGenre(movie, 18), &[700, 701]),
            answer(Feed::Recommendations(movie, 501), &recommended),
            (map_job()?, Ok(Answer::Mapped(Some(502)))),
        ],
    )?;
    assert_eq!(page.remaining, 1);
    assert_eq!(
        service.discover_jobs(&request(MOVIES))?,
        [Job::Feed(Feed::Recommendations(movie, 502))]
    );
    let page = service.save_discover(
        &request(MOVIES),
        vec![answer(Feed::Recommendations(movie, 502), &[600, 800])],
    )?;
    assert_eq!((page.remaining, page.stale), (0, false));
    assert_eq!(shown(&page, RowKey::TopPicks)[0], 600);
    // The watched movie is hidden; the one marked unwatched is not.
    assert_eq!(shown(&page, RowKey::Trending), [700]);
    assert_eq!(shown(&page, RowKey::NewInGenre(movie, 18)), [701]);
    let because = page.rows.iter().find(|row| row.key == RowKey::Because(1));
    assert_eq!(
        because.and_then(|row| row.seed.clone()),
        Some(("Seed".to_owned(), Activity::Watched))
    );
    let all: Vec<u64> = page
        .rows
        .iter()
        .flat_map(|r| &r.titles)
        .map(|t| t.id)
        .collect();
    assert!(all.contains(&503) && !all.contains(&501));
    Ok(())
}

#[test]
fn an_unknown_seed_is_settled_and_a_failure_keeps_saved_titles() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut service = open(&dir)?;
    let movie = MediaKind::Movie;
    let failed = |job| (job, Err(TmdbError::Network));
    let page = service.save_discover(
        &request(MOVIES),
        vec![
            answer(Feed::Trending(movie), &[700]),
            failed(Job::Feed(Feed::NewInGenre(movie, 18))),
            failed(Job::Feed(Feed::Recommendations(movie, 501))),
            (map_job()?, Ok(Answer::Mapped(None))),
        ],
    )?;
    assert_eq!((page.remaining, page.stale), (0, false));
    let state =
        |page: &DiscoverPage, key| page.rows.iter().find(|row| row.key == key).map(|r| r.state);
    assert_eq!(state(&page, RowKey::TopPicks), Some(RowState::Failed));
    assert_eq!(shown(&page, RowKey::Trending), [700]);

    // Retry asks again only for what failed.
    service.connection.execute(
        "UPDATE metadata_fetches SET last_attempt_at=1 WHERE last_error_code IS NOT NULL",
        [],
    )?;
    let retry = DiscoverRequest {
        force: Force::Failed(metadata::timestamp_now()?.0),
        ..request(MOVIES)
    };
    assert_eq!(service.discover_jobs(&retry)?.len(), 2);

    // A failed refresh of saved titles keeps them and says so.
    let refreshed = service.save_discover(
        &request(MOVIES),
        vec![failed(Job::Feed(Feed::Trending(movie)))],
    )?;
    assert!(refreshed.stale);
    assert_eq!(shown(&refreshed, RowKey::Trending), [700]);
    Ok(())
}

#[test]
fn a_round_is_bounded_and_an_outage_costs_one_request() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let endpoint = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
    let server = std::thread::spawn(move || -> std::io::Result<Vec<String>> {
        let mut paths = Vec::new();
        for status in [200; BATCH].into_iter().chain([429]) {
            let (mut stream, _) = listener.accept()?;
            let mut buffer = [0; 4096];
            let length = stream.read(&mut buffer)?;
            let text = String::from_utf8_lossy(&buffer[..length]).into_owned();
            paths.push(text.lines().next().unwrap_or_default().to_owned());
            let body = r#"{"page":1,"results":[],"total_pages":1,"total_results":0}"#;
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )?;
        }
        Ok(paths)
    });
    let client = TmdbClient::at(SecretString::new("token".into()), endpoint)?;
    let jobs = |n: u64| -> Vec<Job> {
        (1..=n)
            .map(|id| Job::Feed(Feed::Recommendations(MediaKind::Movie, id)))
            .collect()
    };
    let cancel = AtomicBool::new(false);
    let answers = run(&client, jobs(BATCH as u64 + 3), &cancel)?;
    assert_eq!(answers.len(), BATCH);
    assert!(answers.iter().all(|(_, answer)| answer.is_ok()));
    let answers = run(&client, jobs(BATCH as u64 + 3), &cancel)?;
    assert_eq!(answers.len(), BATCH + 3);
    assert!(
        answers
            .iter()
            .all(|(_, answer)| matches!(answer, Err(TmdbError::RateLimited)))
    );
    let paths = server.join().map_err(|_| "server")??;
    assert!(paths[0].contains("/movie/1/recommendations?"), "{paths:?}");
    cancel.store(true, std::sync::atomic::Ordering::Release);
    assert!(matches!(
        run(&client, jobs(1), &cancel),
        Err(CatalogError::Canceled)
    ));
    Ok(())
}

#[test]
fn a_dismissed_title_is_hidden_and_is_no_seed() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut service = open(&dir)?;
    let movie = MediaKind::Movie;
    service.save_discover(
        &request(MOVIES),
        vec![answer(Feed::Trending(movie), &[503, 700, 701])],
    )?;
    let reference = |id: &str| library::TitleRef::External {
        kind: movie,
        identifier: ExternalIdentifier {
            namespace: "tmdb".into(),
            external_id: id.into(),
        },
    };
    let mut dismiss = |id: &str, dismissed| {
        service.library_operation(library::LibraryOperation::SetDismissed {
            title: reference(id),
            dismissed,
        })
    };
    dismiss("700", true)?;
    dismiss("501", true)?;
    dismiss("503", true)?;
    let library::LibraryResult::Dismissed(state) = dismiss("503", false)? else {
        panic!("dismissal result");
    };
    assert!(!state.dismissed);
    let page = service.read_discover(&request(MOVIES))?;
    assert_eq!(shown(&page, RowKey::Trending), [503, 701]);
    let jobs = service.discover_jobs(&request(MOVIES))?;
    assert!(!jobs.contains(&Job::Feed(Feed::Recommendations(movie, 501))));
    Ok(())
}

/// The whole path: worker, saved page, due feeds, storage and the next round.
#[test]
fn worker_rounds_fill_the_page_and_then_need_no_network() -> TestResult {
    use crate::catalog_worker::{
        CatalogWorker, MetadataAction, MetadataRequest, MetadataSnapshot, Mode,
    };
    use std::time::{Duration, Instant};
    let _guard = crate::credentials::METADATA_TEST_LOCK
        .lock()
        .map_err(|_| "metadata test lock")?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let endpoint = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
    // Trending, the genre, one seed and the other seed's ID; then its feed.
    const REQUESTS: usize = 5;
    let server = std::thread::spawn(move || -> std::io::Result<()> {
        for _ in 0..REQUESTS {
            let (mut stream, _) = listener.accept()?;
            let mut buffer = [0; 4096];
            let length = stream.read(&mut buffer)?;
            let text = String::from_utf8_lossy(&buffer[..length]).into_owned();
            let path = text.split_whitespace().nth(1).unwrap_or_default();
            let page = |ids: &[u64]| {
                let results: Vec<_> = ids
                    .iter()
                    .map(|id| serde_json::json!({"id": id, "title": format!("Title {id}")}))
                    .collect();
                serde_json::json!({"page": 1, "results": results, "total_pages": 1})
            };
            let body = if path.starts_with("/find/") {
                serde_json::json!({"movie_results": [{"id": 502}], "tv_results": []})
            } else if path.contains("/501/") {
                page(&[600, 601])
            } else if path.contains("/502/") {
                page(&[601, 602])
            } else if path.starts_with("/trending/") {
                page(&[700, 501])
            } else {
                page(&[800])
            }
            .to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )?;
        }
        Ok(())
    });
    let dir = tempfile::tempdir()?;
    drop(open(&dir)?);
    let path = dir.path().join("catalog");
    let worker = CatalogWorker::spawn(move || {
        let mut service = CatalogService::open(&path).map_err(|e| e.to_string())?;
        service.tmdb = Some((
            crate::credentials::metadata_generation(),
            Arc::new(
                TmdbClient::at(SecretString::new("token".into()), endpoint.clone())
                    .map_err(|e| e.to_string())?,
            ),
        ));
        Ok(service)
    })?;
    let round = |generation: u64| -> Result<Vec<(bool, bool, DiscoverPage)>, String> {
        let _ = worker.submit_metadata(MetadataRequest {
            generation,
            action: MetadataAction::Discover(request(MOVIES)),
            mode: Mode::Load,
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut pages = Vec::new();
        loop {
            if let Some(event) = worker.poll_metadata() {
                let MetadataSnapshot::Discover(page) = event.result? else {
                    return Err("snapshot".into());
                };
                pages.push((event.saved, event.refreshing, page));
                if !event.refreshing {
                    return Ok(pages);
                }
            }
            if Instant::now() > deadline {
                return Err("timed out".into());
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let first = round(1)?;
    assert_eq!(first.len(), 2);
    assert!(first[0].0 && first[0].1 && first[0].2.remaining == 4);
    assert_eq!(first[1].2.remaining, 1);
    let second = round(2)?;
    let page = &second[1].2;
    assert_eq!((page.remaining, page.stale), (0, false));
    assert_eq!(shown(page, RowKey::TopPicks), [601, 600, 602]);
    assert_eq!(shown(page, RowKey::Trending), [700]);
    server.join().map_err(|_| "server")??;
    // Everything is fresh: the saved page is the only answer.
    let third = round(3)?;
    assert_eq!(third.len(), 1);
    assert!(third[0].0 && !third[0].1);
    assert_eq!(third[0].2, *page);
    Ok(())
}
