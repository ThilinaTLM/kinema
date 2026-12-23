use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn id(namespace: &str, external_id: &str) -> ExternalIdentifier {
    ExternalIdentifier {
        namespace: namespace.into(),
        external_id: external_id.into(),
    }
}
fn watched(watched: bool, updated_at: i64) -> Option<WatchState> {
    Some(WatchState {
        watched,
        updated_at,
    })
}
fn progress(position_ms: i64, updated_at: i64) -> Option<ExportProgress> {
    Some(ExportProgress {
        position_ms,
        duration_ms: Some(7_200_000),
        updated_at,
    })
}
fn movie(identifiers: Vec<ExternalIdentifier>) -> ExportSource {
    ExportSource {
        kind: MediaKind::Movie,
        identifiers,
        collections: watchlist(10),
        hidden_at: None,
        dismissed_at: None,
        watched: None,
        progress: None,
        episodes: Vec::new(),
    }
}
fn member(collection: ExportCollectionRef, added_at: i64) -> ExportMembership {
    ExportMembership {
        collection,
        added_at,
    }
}
fn watchlist(added_at: i64) -> Vec<ExportMembership> {
    vec![member(ExportCollectionRef::Watchlist, added_at)]
}
fn custom() -> Vec<ExportCollection> {
    ["Heist", "Empty"]
        .map(|name| ExportCollection {
            name: name.into(),
            created_at: 5,
        })
        .into()
}
fn episode(season: u32, number: u32) -> ExportEpisode {
    ExportEpisode {
        season,
        episode: number,
        watched: watched(true, 50).map(Into::into),
        progress: None,
    }
}
fn series(identifiers: Vec<ExternalIdentifier>, episodes: Vec<ExportEpisode>) -> ExportSource {
    ExportSource {
        kind: MediaKind::Series,
        identifiers,
        collections: Vec::new(),
        hidden_at: None,
        dismissed_at: None,
        watched: None,
        progress: None,
        episodes,
    }
}
fn sample() -> Vec<ExportSource> {
    vec![
        series(
            vec![id("imdb", "tt0903747"), id("tmdb", "1396")],
            vec![episode(2, 1), episode(1, 3), episode(0, 1), episode(1, 1)],
        ),
        ExportSource {
            watched: watched(true, 30),
            progress: progress(60_000, 31),
            hidden_at: Some(32),
            collections: vec![
                member(ExportCollectionRef::Custom("Heist".into()), 11),
                member(ExportCollectionRef::Watchlist, 10),
            ],
            ..movie(vec![id("tmdb", "603")])
        },
        movie(vec![id("imdb", "tt0133093")]),
        movie(vec![id("imdb", "tt0111161"), id("tmdb", "278")]),
    ]
}

#[test]
fn round_trip_preserves_every_record() -> TestResult {
    let document = LibraryExport::build(1_000, custom(), sample());
    let bytes = document.to_json()?;
    assert_eq!(bytes.last(), Some(&b'\n'));
    assert_eq!(LibraryExport::from_json(&bytes)?, document);
    Ok(())
}

#[test]
fn header_and_shape_are_stable() -> TestResult {
    let document = LibraryExport::build(1_000, custom(), sample());
    let value: serde_json::Value = serde_json::from_slice(&document.to_json()?)?;
    assert_eq!(value["format"], "kinema-library");
    assert_eq!(value["version"], 3);
    assert_eq!(value["exported_at"], 1_000);
    let tmdb_movie = &value["items"][0];
    assert_eq!(tmdb_movie["kind"], "movie");
    assert_eq!(tmdb_movie["ids"], serde_json::json!({"tmdb": "603"}));
    assert_eq!(
        tmdb_movie["collections"],
        serde_json::json!([
            {"collection": "watchlist", "added_at": 10},
            {"collection": {"custom": "Heist"}, "added_at": 11},
        ])
    );
    assert_eq!(tmdb_movie["continue_hidden"]["hidden_at"], 32);
    // Empty collections are the user's too.
    assert_eq!(
        value["collections"],
        serde_json::json!([
            {"name": "Empty", "created_at": 5},
            {"name": "Heist", "created_at": 5},
        ])
    );
    assert_eq!(
        tmdb_movie["watched"],
        serde_json::json!({"watched": true, "updated_at": 30})
    );
    assert_eq!(
        tmdb_movie["progress"],
        serde_json::json!({"position_ms": 60_000, "duration_ms": 7_200_000, "updated_at": 31})
    );
    // Absent facts are omitted, never written as zero or empty.
    assert!(value["items"][2].get("watched").is_none());
    assert!(value["items"][2].get("progress").is_none());
    assert!(value["items"][2].get("episodes").is_none());
    assert!(value["items"][3].get("collections").is_none());
    Ok(())
}

#[test]
fn ordering_is_deterministic_and_independent_of_input_order() -> TestResult {
    let forward = LibraryExport::build(1, custom(), sample());
    let reversed = LibraryExport::build(1, custom(), sample().into_iter().rev());
    assert_eq!(forward.to_json()?, reversed.to_json()?);
    let keys = forward
        .items
        .iter()
        .map(|i| (i.kind, i.ids.imdb.clone(), i.ids.tmdb.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        vec![
            (ExportKind::Movie, None, Some("603".into())),
            (
                ExportKind::Movie,
                Some("tt0111161".into()),
                Some("278".into())
            ),
            (ExportKind::Movie, Some("tt0133093".into()), None),
            (
                ExportKind::Series,
                Some("tt0903747".into()),
                Some("1396".into())
            ),
        ]
    );
    let episodes = forward.items[3]
        .episodes
        .iter()
        .map(|e| (e.season, e.episode))
        .collect::<Vec<_>>();
    assert_eq!(episodes, vec![(0, 1), (1, 1), (1, 3), (2, 1)]);
    Ok(())
}

#[test]
fn tmdb_ids_order_numerically() {
    let document = LibraryExport::build(
        1,
        custom(),
        vec![
            movie(vec![id("tmdb", "1000")]),
            movie(vec![id("tmdb", "99")]),
        ],
    );
    let ids = document
        .items
        .iter()
        .filter_map(|i| i.ids.tmdb.as_deref())
        .collect::<Vec<_>>();
    assert_eq!(ids, vec!["99", "1000"]);
}

#[test]
fn titles_without_a_valid_external_id_are_counted_not_dropped() {
    let document = LibraryExport::build(
        1,
        custom(),
        vec![
            movie(Vec::new()),
            movie(vec![id("imdb", "not-an-id"), id("tmdb", "007")]),
            series(Vec::new(), vec![episode(1, 1), episode(1, 2)]),
            movie(vec![id("imdb", "tt0133093")]),
        ],
    );
    assert_eq!(
        document.skipped,
        SkippedCounts {
            titles: 3,
            episodes: 2
        }
    );
    assert_eq!(
        document.summary(),
        ExportSummary {
            titles: 1,
            episodes: 0,
            skipped: document.skipped
        }
    );
}

#[test]
fn invalid_identifiers_are_dropped_but_valid_siblings_kept() {
    let document = LibraryExport::build(
        1,
        custom(),
        vec![movie(vec![
            id("imdb", "garbage"),
            id("tmdb", "603"),
            id("trakt", "1"),
        ])],
    );
    assert_eq!(
        document.items[0].ids,
        ExportIds {
            imdb: None,
            tmdb: Some("603".into())
        }
    );
    assert_eq!(document.skipped, SkippedCounts::default());
}

#[test]
fn titles_without_personal_records_are_not_exported_or_skipped() {
    let empty = ExportSource {
        collections: Vec::new(),
        hidden_at: None,
        dismissed_at: None,
        ..movie(vec![id("imdb", "tt0133093")])
    };
    let bare = ExportSource {
        collections: Vec::new(),
        hidden_at: None,
        dismissed_at: None,
        ..movie(Vec::new())
    };
    let hollow_episodes = series(
        vec![id("imdb", "tt0903747")],
        vec![ExportEpisode {
            season: 1,
            episode: 1,
            watched: None,
            progress: None,
        }],
    );
    let document = LibraryExport::build(1, custom(), vec![empty, bare, hollow_episodes]);
    assert!(document.items.is_empty());
    assert_eq!(document.skipped, SkippedCounts::default());
}

#[test]
fn a_dismissed_title_is_a_personal_record() {
    let dismissed = ExportSource {
        collections: Vec::new(),
        hidden_at: None,
        dismissed_at: Some(7),
        watched: None,
        progress: None,
        ..movie(vec![id("imdb", "tt0133093")])
    };
    let document = LibraryExport::build(1, custom(), [dismissed]);
    assert_eq!(
        document.items.first().and_then(|item| item.dismissed),
        Some(ExportDismissal { dismissed_at: 7 })
    );
}

#[test]
fn kind_specific_records_never_cross_kinds() {
    let odd_series = ExportSource {
        watched: watched(true, 1),
        progress: progress(5, 1),
        collections: watchlist(1),
        dismissed_at: None,
        ..series(vec![id("imdb", "tt0903747")], Vec::new())
    };
    let odd_movie = ExportSource {
        episodes: vec![episode(1, 1)],
        ..movie(vec![id("imdb", "tt0133093")])
    };
    let document = LibraryExport::build(1, custom(), vec![odd_series, odd_movie]);
    assert!(document.items.iter().all(|i| match i.kind {
        ExportKind::Series => i.watched.is_none() && i.progress.is_none(),
        ExportKind::Movie => i.episodes.is_empty(),
    }));
}

#[test]
fn unwatched_mutations_keep_their_timestamp() -> TestResult {
    let document = LibraryExport::build(
        1,
        custom(),
        vec![ExportSource {
            collections: Vec::new(),
            hidden_at: None,
            dismissed_at: None,
            watched: watched(false, 77),
            ..movie(vec![id("imdb", "tt0133093")])
        }],
    );
    let value: serde_json::Value = serde_json::from_slice(&document.to_json()?)?;
    assert_eq!(
        value["items"][0]["watched"],
        serde_json::json!({"watched": false, "updated_at": 77})
    );
    Ok(())
}

#[test]
fn document_has_no_local_row_ids_or_locations() -> TestResult {
    let text = String::from_utf8(LibraryExport::build(1, custom(), sample()).to_json()?)?;
    for forbidden in [
        "\"id\"",
        "title_id",
        "episode_id",
        "season_id",
        "revision",
        "epoch",
        "http",
        "path",
        "url",
        "token",
    ] {
        assert!(!text.contains(forbidden), "document contains {forbidden}");
    }
    Ok(())
}

#[test]
fn parse_rejects_foreign_or_future_documents() {
    assert_eq!(
        LibraryExport::from_json(b"not json"),
        Err(ExportParseError::Malformed)
    );
    assert_eq!(
        LibraryExport::from_json(br#"{"format":"other","version":1}"#),
        Err(ExportParseError::WrongFormat)
    );
    assert_eq!(
        LibraryExport::from_json(br#"{"format":"kinema-library","version":2}"#),
        Err(ExportParseError::UnsupportedVersion)
    );
    assert_eq!(
        LibraryExport::from_json(
            br#"{"format":"kinema-library","version":3,"exported_at":1,"collections":[],"items":[{"kind":"movie","ids":{}}],"skipped":{"titles":0,"episodes":0}}"#
        ),
        Err(ExportParseError::InvalidIdentity)
    );
    assert_eq!(
        LibraryExport::from_json(
            br#"{"format":"kinema-library","version":3,"exported_at":1,"collections":[],"items":[],"skipped":{"titles":0,"episodes":0},"extra":1}"#
        ),
        Err(ExportParseError::Malformed)
    );
}

#[test]
fn file_name_uses_the_utc_date() {
    assert_eq!(export_file_name(0), "kinema-library-1970-01-01.json");
    // 2024-02-29T23:59:59.999Z, a leap day.
    assert_eq!(
        export_file_name(1_709_251_199_999),
        "kinema-library-2024-02-29.json"
    );
    assert_eq!(
        export_file_name(1_796_083_200_000),
        "kinema-library-2026-12-01.json"
    );
    assert_eq!(export_file_name(-5), "kinema-library-1970-01-01.json");
}

#[test]
fn several_ids_in_one_namespace_resolve_independently_of_order() -> TestResult {
    let ids = vec![
        id("tmdb", "1000"),
        id("imdb", "tt0133093"),
        id("tmdb", "99"),
        id("imdb", "tt0111161"),
    ];
    let forward = LibraryExport::build(1, custom(), vec![movie(ids.clone())]);
    let reversed = LibraryExport::build(1, custom(), vec![movie(ids.into_iter().rev().collect())]);
    assert_eq!(forward.to_json()?, reversed.to_json()?);
    assert_eq!(
        forward.items[0].ids,
        ExportIds {
            imdb: Some("tt0111161".into()),
            tmdb: Some("99".into())
        }
    );
    Ok(())
}
