//! The lab store re-reads exactly what the lab seeds into the coordinator, so
//! a Refresh in the design lab shows the same title and personal state.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test setup must succeed"
)]
use super::super::fixtures::{fixture_records, local_fixture_title};
use super::*;
use crate::catalog::library::{LocalDetail, PersonalEpisode, PersonalTitle};
use ::core::prelude::v1::test;

const SCENES: [&str; 12] = [
    "detail-live-local-movie",
    "detail-live-local-movie-failed",
    "detail-live-local-movie-resume",
    "detail-live-local-movie-resume-clear",
    "detail-live-local-movie-resume-streams",
    "detail-live-local-movie-unsaved",
    "detail-live-local-series",
    "detail-live-local-series-resume",
    "detail-live-local-series-resume-clear",
    "detail-live-local-series-resume-playing",
    "detail-live-local-series-resume-streams",
    "detail-live-local-series-unsaved",
];

fn run(store: &mut LabStore, operation: LibraryOperation) -> LibraryResult {
    store.service.library_operation(operation).unwrap()
}
fn checkpoint_of(
    progress: Option<crate::catalog::playback_progress::PlaybackProgressSnapshot>,
) -> Option<(i64, Option<i64>)> {
    progress
        .and_then(|p| p.checkpoint)
        .map(|c| (c.observation.position_ms(), c.observation.duration_ms()))
}

#[test]
fn lab_store_reads_back_each_scenes_title_and_personal_records() {
    for scene in SCENES {
        let series = scene.contains("series");
        let BrowseTitle::Local(local) = local_fixture_title(series) else {
            unreachable!()
        };
        let Some(records) = fixture_records(series, scene) else {
            assert!(scene.ends_with("-failed"), "{scene}");
            continue;
        };
        let mut store = open(&local.metadata, &records).unwrap();
        // The reference the app's reads use for this saved title (its IMDb id).
        let title = BrowseTitle::Local(local.clone()).personal_ref();
        assert!(matches!(title, TitleRef::External { .. }), "{scene}");

        let LibraryResult::Detail(detail) =
            run(&mut store, LibraryOperation::Detail(title.clone()))
        else {
            panic!("detail")
        };
        let LocalDetail {
            metadata, episodes, ..
        } = *detail;
        assert_eq!(metadata.id, local.metadata.id, "{scene}");
        assert_eq!(
            metadata.fields, local.metadata.fields,
            "{scene}: title fields"
        );
        assert_eq!(metadata.identifiers.len(), 1, "{scene}");
        let fixture = if series {
            local_fixture_episodes()
        } else {
            Vec::new()
        };
        assert_eq!(episodes.len(), fixture.len(), "{scene}");
        for (stored, fixture) in episodes.iter().zip(&fixture) {
            assert_eq!(stored.season, fixture.season, "{scene}");
            assert_eq!(stored.metadata.id, fixture.metadata.id, "{scene}");
            assert_eq!(stored.metadata.number, fixture.metadata.number, "{scene}");
            assert_eq!(stored.metadata.fields, fixture.metadata.fields, "{scene}");
        }

        let LibraryResult::Titles(titles) = run(
            &mut store,
            LibraryOperation::ReadTitles(vec![title.clone()]),
        ) else {
            panic!("titles")
        };
        let PersonalTitle {
            collections,
            has_resume,
            playback_progress,
            movie_watch,
            show_summary,
            ..
        } = titles.into_iter().next().unwrap().unwrap();
        assert_eq!(
            collections,
            crate::catalog::library::watchlisted(records.added_at),
            "{scene}: Watchlist"
        );
        assert_eq!(
            movie_watch.map(|w| w.watched),
            records.movie_watched,
            "{scene}: movie watched"
        );
        assert_eq!(
            checkpoint_of(playback_progress),
            records.movie_checkpoint,
            "{scene}: movie progress"
        );
        assert_eq!(
            has_resume,
            records.episode_checkpoint.is_some()
                || (records.movie_checkpoint.is_some() && records.movie_watched != Some(true)),
            "{scene}"
        );
        if series {
            let summary = show_summary.unwrap();
            assert!(summary.complete, "{scene}: the tally is known");
            assert_eq!(summary.total, 12, "{scene}");
            assert_eq!(
                summary.watched,
                records.episode_watch.iter().filter(|e| e.2).count(),
                "{scene}"
            );
        }

        let refs: Vec<_> = records
            .episode_watch
            .iter()
            .map(|(season, episode, _)| EpisodeRef::Coordinates {
                title: title.clone(),
                season: *season,
                episode: *episode,
            })
            .collect();
        let LibraryResult::Episodes(states) = run(&mut store, LibraryOperation::ReadEpisodes(refs))
        else {
            panic!("episodes")
        };
        for ((season, number, on), state) in records.episode_watch.iter().zip(states) {
            let PersonalEpisode {
                episode_id,
                watch,
                playback_progress,
            } = state.unwrap();
            assert_eq!(episode_id.get(), fixture_episode_id(*season, *number));
            assert_eq!(
                watch.map(|w| w.watched),
                Some(*on),
                "{scene} S{season}E{number}"
            );
            let expected = records
                .episode_checkpoint
                .filter(|(s, n, ..)| (s, n) == (season, number))
                .map(|(.., position, duration)| (position, duration));
            assert_eq!(
                checkpoint_of(Some(playback_progress)),
                expected,
                "{scene} S{season}E{number} progress"
            );
        }
    }
}

#[test]
fn lab_store_serves_no_search_or_metadata() {
    let BrowseTitle::Local(local) = local_fixture_title(true) else {
        unreachable!()
    };
    let records = fixture_records(true, "detail-live-local-series").unwrap();
    let mut store = open(&local.metadata, &records).unwrap();
    let query = SearchQuery::new(MediaKind::Series, "harbor").unwrap();
    assert!(store.read(&query).is_err());
    assert!(store.refresh(&query).is_err());
    assert!(
        store
            .read_metadata(&crate::catalog_worker::MetadataAction::Details {
                kind: MediaKind::Series,
                id: kinema_core::catalog::ImdbId::new("tt1234567").unwrap(),
            })
            .is_err()
    );
}
