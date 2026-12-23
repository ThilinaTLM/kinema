//! Refresh reloads the whole Detail page, keeps what is shown until each
//! replacement or failure lands, and reports its own in-flight work.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test setup must succeed"
)]

use super::{BrowseTitle, Detail, Page, personal::SeasonConfirm};
use crate::{
    controllers::coordinator::AppCoordinator, tmdb::TmdbTitle,
    ui::blocks::state_toggle::ToggleStatus, ui::theme,
};
use ::core::prelude::v1::test;
use gpui::{prelude::*, *};
use kinema_core::{
    MediaKind,
    catalog::{CatalogTitle, ImdbId},
};

fn tmdb_series() -> BrowseTitle {
    BrowseTitle::Tmdb(TmdbTitle {
        id: 91,
        kind: MediaKind::Series,
        name: "Series".into(),
        overview: None,
        release_info: None,
        poster_url: None,
        display: Default::default(),
        imdb: ImdbId::new("tt1234567").ok(),
    })
}
fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        theme::init(cx);
        theme::set_reduce_motion(true, cx);
    });
}
fn open(
    title: BrowseTitle,
    cx: &mut TestAppContext,
) -> (WindowHandle<Detail>, Entity<AppCoordinator>) {
    let coordinator = cx.new(|cx| AppCoordinator::fixture(vec![title.clone()], None, cx));
    let c = coordinator.clone();
    let window = cx.add_window(|_, cx| Detail::fixture(c, title, false, None, cx));
    draw(window, cx);
    (window, coordinator)
}
fn draw(window: WindowHandle<Detail>, cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
    })
    .unwrap_or_else(|e| panic!("draw:{e}"));
}

/// The open season and similar titles are fetched again (bypassing cache
/// freshness), and what is shown follows the new replies.
#[gpui::test]
fn refresh_reloads_the_open_season_and_similar_titles(cx: &mut TestAppContext) {
    init(cx);
    let (window, coordinator) = open(tmdb_series(), cx);
    let before = window
        .read_with(cx, |d, cx| {
            assert_eq!(d.season, Some(2));
            assert_eq!(d.episodes(cx).len(), 8);
            assert_eq!(d.similar.loaded(), 20);
            let c = d.coordinator.read(cx);
            (c.tmdb_season.generation(), c.similar.generation())
        })
        .unwrap();
    // The providers now answer differently.
    coordinator.update(cx, |c, _| {
        let season = c.fixture_seasons.get_mut(&(91, 2)).unwrap();
        let mut extra = season.episodes[0].clone();
        extra.number = 9;
        season.episodes.push(extra);
        let page = c.fixture_similar.get_mut(&(91, 1)).unwrap();
        page.titles.truncate(5);
    });
    window.update(cx, |d, _, cx| d.refresh(cx)).unwrap();
    draw(window, cx);
    window
        .read_with(cx, |d, cx| {
            assert_eq!(d.season, Some(2), "refresh keeps the open season");
            assert_eq!(d.episodes(cx).len(), 9, "season episodes reloaded");
            assert_eq!(d.similar.loaded(), 5, "similar page 1 reloaded");
            let c = d.coordinator.read(cx);
            assert!(c.tmdb_season.generation() > before.0);
            assert!(c.similar.generation() > before.1);
            // The details reply failed (no worker offline): shown, not hidden,
            // and the last good details stay.
            let status = d.meta_status(cx);
            assert!(status.loaded && status.error.is_some());
        })
        .unwrap();
}

/// Library membership, watched marks, tallies and progress are read again
/// from storage. The offline fixture has no storage worker, so the re-read
/// fails, and that failure replaces the earlier value instead of hiding.
/// The saved Local projection stays on screen meanwhile. Retry does the same.
#[gpui::test]
fn refresh_and_retry_reread_personal_state_and_keep_the_saved_projection(cx: &mut TestAppContext) {
    init(cx);
    for retry in [false, true] {
        let title = super::fixtures::local_fixture_title(true);
        let (window, _) = open(title, cx);
        window
            .update(cx, |d, _, cx| {
                d.seed_personal_fixture("detail-live-local-series", cx)
            })
            .unwrap();
        draw(window, cx);
        window
            .read_with(cx, |d, cx| {
                assert!(matches!(
                    d.membership_status(kinema_core::library::CollectionKey::Watchlist, cx),
                    ToggleStatus::Known { on: true, .. }
                ));
                assert!(matches!(
                    d.episode_status(1, 1, cx),
                    ToggleStatus::Known { on: true, .. }
                ));
                assert_eq!(d.episodes(cx).len(), 8);
            })
            .unwrap();
        window
            .update(cx, |d, _, cx| {
                if retry {
                    d.retry_metadata(cx)
                } else {
                    d.refresh(cx)
                }
            })
            .unwrap();
        draw(window, cx);
        window
            .read_with(cx, |d, cx| {
                assert_eq!(
                    d.membership_status(kinema_core::library::CollectionKey::Watchlist, cx),
                    ToggleStatus::Failed
                );
                assert_eq!(d.episode_status(1, 1, cx), ToggleStatus::Failed);
                assert_eq!(d.episodes(cx).len(), 8, "saved episodes stay shown");
                assert!(d.local_detail(cx).is_some());
            })
            .unwrap();
    }
}

/// Reloading details abandons a bulk season change's snapshot read; refresh
/// asks again so the change finishes or fails visibly instead of hanging.
#[gpui::test]
fn refresh_reissues_a_pending_season_change(cx: &mut TestAppContext) {
    init(cx);
    let title = super::fixtures::local_fixture_title(true);
    let (window, coordinator) = open(title, cx);
    window
        .update(cx, |d, _, cx| {
            d.seed_personal_fixture("detail-live-local-series", cx)
        })
        .unwrap();
    draw(window, cx);
    window
        .update(cx, |d, _, cx| {
            d.season_confirm = Some(SeasonConfirm {
                season: 1,
                watched: true,
                failure: None,
            });
            // The snapshot read is in flight.
            coordinator.update(cx, |c, _| {
                c.season_snapshot.begin(true);
            });
            assert!(d.season_request_busy());
            d.refresh(cx);
        })
        .unwrap();
    draw(window, cx);
    window
        .read_with(cx, |d, _| {
            let request = d.season_confirm.as_ref().expect("still reported");
            assert!(
                request.failure.is_some(),
                "the reissued read ended (offline: failed), not stuck busy"
            );
            assert!(!d.season_request_busy());
        })
        .unwrap();
}

/// The hero Refresh button is busy exactly while this page's loads run.
#[gpui::test]
fn refresh_busy_follows_this_pages_loads(cx: &mut TestAppContext) {
    init(cx);
    let (window, coordinator) = open(tmdb_series(), cx);
    let busy = |cx: &mut TestAppContext| window.read_with(cx, |d, cx| d.refresh_busy(cx)).unwrap();
    assert!(!busy(cx));
    for start in [
        |c: &mut AppCoordinator| c.tmdb_details.begin(false),
        |c: &mut AppCoordinator| c.tmdb_season.begin(false),
        |c: &mut AppCoordinator| c.similar.begin(false),
    ] {
        coordinator.update(cx, |c, _| start(c));
        assert!(busy(cx));
        coordinator.update(cx, |c, _| {
            c.tmdb_details.cancel();
            c.tmdb_season.cancel();
            c.similar.cancel();
        });
        assert!(!busy(cx));
    }
    // Stream lists count only while their page is open.
    coordinator.update(cx, |c, _| c.sources.begin(false));
    assert!(!busy(cx));
    window
        .update(cx, |d, _, _| {
            d.page = Page::Streams;
        })
        .unwrap();
    assert!(busy(cx));

    // Cinemeta has no similar-titles or season feed: those are not its loads.
    let cinemeta = BrowseTitle::Cinemeta(
        CatalogTitle::new(
            ImdbId::new("tt7654321").unwrap(),
            MediaKind::Series,
            "Other",
            None,
        )
        .unwrap(),
    );
    let (window, coordinator) = open(cinemeta, cx);
    coordinator.update(cx, |c, _| {
        c.similar.begin(false);
        c.tmdb_season.begin(false);
    });
    assert!(!window.read_with(cx, |d, cx| d.refresh_busy(cx)).unwrap());
    coordinator.update(cx, |c, _| c.details.begin(false));
    assert!(window.read_with(cx, |d, cx| d.refresh_busy(cx)).unwrap());
}
