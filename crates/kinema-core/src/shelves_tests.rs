use super::*;

const NOW: i64 = 20_000 * DAY_MS + 12 * 60 * 60 * 1000;
const TODAY: i64 = 20_000;
const HOUR: i64 = 60 * 60 * 1000;
const FILM: i64 = 100 * 60 * 1000;

fn position(percent: i64, updated_at: i64) -> Option<Position> {
    Some(Position {
        at_ms: FILM * percent / 100,
        duration_ms: Some(FILM),
        updated_at,
    })
}
fn movie(watched_at: Option<i64>, position: Option<Position>) -> TitleFacts {
    TitleFacts {
        in_watchlist: true,
        hidden_at: None,
        history: History::Movie(ViewingFacts {
            watched_at,
            position,
        }),
    }
}
fn episode(
    season: u32,
    number: u32,
    air_day: Option<i64>,
    watched_at: Option<i64>,
) -> EpisodeFacts {
    EpisodeFacts {
        season,
        number,
        air_day,
        viewing: ViewingFacts {
            watched_at,
            position: None,
        },
    }
}
fn season(number: u32, episodes: u32) -> SeasonFacts {
    SeasonFacts {
        number,
        episodes,
        air_day: None,
    }
}
fn show(ended: bool, seasons: Vec<SeasonFacts>, episodes: Vec<EpisodeFacts>) -> TitleFacts {
    TitleFacts {
        in_watchlist: false,
        hidden_at: None,
        history: History::Series {
            ended,
            seasons,
            episodes,
        },
    }
}
fn shelf(facts: &TitleFacts) -> Option<Shelf> {
    place(facts, NOW).shelf
}
fn next_episode(facts: &TitleFacts) -> Option<(u32, u32)> {
    place(facts, NOW).next.and_then(|next| next.episode)
}

#[test]
fn dates_become_days() {
    assert_eq!(day_of("1970-01-01"), Some(0));
    assert_eq!(day_of("2000-03-01"), Some(11_017));
    assert_eq!(day_of("2026-12-24"), Some(20_811));
    assert_eq!(day_of("1969-12-31"), Some(-1));
    for bad in [
        "",
        "2026",
        "2026-13-01",
        "2026-00-10",
        "2026-01-32",
        "x-y-z",
    ] {
        assert_eq!(day_of(bad), None, "{bad}");
    }
}

#[test]
fn a_movie_moves_from_watchlist_to_continue_to_watched() {
    assert_eq!(shelf(&movie(None, None)), Some(Shelf::Watchlist));
    // A position of zero is no activity.
    assert_eq!(
        shelf(&movie(None, position(0, NOW))),
        Some(Shelf::Watchlist)
    );
    let started = movie(None, position(40, NOW - HOUR));
    assert_eq!(shelf(&started), Some(Shelf::Continue));
    assert_eq!(place(&started, NOW).fresh_at, NOW - HOUR);
    // Finishing leaves the last position behind.
    let watched = movie(Some(NOW - HOUR), position(95, NOW));
    assert_eq!(shelf(&watched), Some(Shelf::Watched));
    assert_eq!(place(&watched, NOW).last_activity, Some(NOW));
    let mut unsaved = movie(None, None);
    unsaved.in_watchlist = false;
    assert_eq!(shelf(&unsaved), None);
}

#[test]
fn a_rewatch_needs_a_later_viewing_stopped_partway() {
    let watched = NOW - 30 * DAY_MS;
    let at = |percent, updated_at| shelf(&movie(Some(watched), position(percent, updated_at)));
    assert_eq!(at(40, NOW - DAY_MS), Some(Shelf::Continue));
    // Sampled, finished, or part of the viewing that marked it watched.
    assert_eq!(at(4, NOW - DAY_MS), Some(Shelf::Watched));
    assert_eq!(at(5, NOW - DAY_MS), Some(Shelf::Continue));
    assert_eq!(at(90, NOW - DAY_MS), Some(Shelf::Watched));
    let same_viewing = movie(Some(NOW - 7 * HOUR), position(40, NOW - 2 * HOUR));
    assert_eq!(shelf(&same_viewing), Some(Shelf::Watched));
    let same_day = movie(Some(NOW - 8 * HOUR), position(40, NOW - 2 * HOUR));
    assert_eq!(shelf(&same_day), Some(Shelf::Continue));
    // It leaves by itself.
    assert_eq!(at(40, NOW - 14 * DAY_MS), Some(Shelf::Watched));
    let unknown_duration = Position {
        at_ms: 1,
        duration_ms: None,
        updated_at: NOW,
    };
    assert_eq!(
        shelf(&movie(Some(watched), Some(unknown_duration))),
        Some(Shelf::Watched)
    );
}

#[test]
fn hiding_lasts_until_newer_activity() {
    let mut facts = movie(None, position(40, NOW - HOUR));
    facts.hidden_at = Some(NOW - HOUR);
    assert_eq!(shelf(&facts), None);
    facts.hidden_at = Some(NOW - HOUR - 1);
    assert_eq!(shelf(&facts), Some(Shelf::Continue));
    // A new episode alone does not bring a show back.
    let mut facts = show(
        false,
        vec![season(1, 2)],
        vec![
            episode(1, 1, Some(TODAY - 20), Some(NOW - 10 * DAY_MS)),
            episode(1, 2, Some(TODAY - 1), None),
        ],
    );
    facts.hidden_at = Some(NOW - 5 * DAY_MS);
    assert_eq!(shelf(&facts), None);
}

#[test]
fn a_show_offers_its_next_aired_episode() {
    let watched = NOW - 5 * DAY_MS;
    let with_next = |air_day| {
        show(
            false,
            vec![season(1, 2)],
            vec![
                episode(1, 1, Some(TODAY - 12), Some(watched)),
                episode(1, 2, air_day, None),
            ],
        )
    };
    let new = with_next(Some(TODAY - 1));
    let placement = place(&new, NOW);
    assert_eq!(placement.shelf, Some(Shelf::Continue));
    assert_eq!(placement.fresh_at, (TODAY - 1) * DAY_MS);
    assert!(
        placement
            .next
            .is_some_and(|n| n.new_episode && n.episode == Some((1, 2)))
    );
    // It was already out when the user last watched.
    let old = place(&with_next(Some(TODAY - 9)), NOW);
    assert!(old.next.is_some_and(|next| !next.new_episode));
    assert_eq!(old.fresh_at, watched);
    // Airs today; airs tomorrow; no date.
    assert_eq!(shelf(&with_next(Some(TODAY))), Some(Shelf::Continue));
    let tomorrow = place(&with_next(Some(TODAY + 1)), NOW);
    assert_eq!(tomorrow.shelf, Some(Shelf::CaughtUp));
    assert_eq!(tomorrow.next_air_day, Some(TODAY + 1));
    assert_eq!(shelf(&with_next(None)), Some(Shelf::CaughtUp));
}

#[test]
fn an_undated_episode_aired_if_the_show_is_over_or_a_later_one_did() {
    let episodes = |last| {
        vec![
            episode(1, 1, None, Some(NOW - DAY_MS)),
            episode(1, 2, None, None),
            episode(1, 3, last, None),
        ]
    };
    let facts = show(true, vec![season(1, 3)], episodes(None));
    assert_eq!(next_episode(&facts), Some((1, 2)));
    let facts = show(false, vec![season(1, 3)], episodes(Some(TODAY - 30)));
    assert_eq!(next_episode(&facts), Some((1, 2)));
}

#[test]
fn a_new_season_without_rows_uses_the_season_date() {
    let facts = |day| {
        let mut next = season(2, 8);
        next.air_day = day;
        show(
            false,
            vec![season(1, 1), next],
            vec![episode(1, 1, Some(TODAY - 90), Some(NOW - 80 * DAY_MS))],
        )
    };
    let out = place(&facts(Some(TODAY - 2)), NOW);
    assert_eq!(out.shelf, Some(Shelf::Continue));
    // A new season brings back a show nobody touched for months.
    assert!(out.fresh_at == (TODAY - 2) * DAY_MS);
    assert_eq!(shelf(&facts(Some(TODAY + 9))), Some(Shelf::CaughtUp));
    assert_eq!(shelf(&facts(None)), Some(Shelf::CaughtUp));
}

#[test]
fn the_end_of_the_listing_is_watched_only_for_an_ended_show() {
    let facts = |ended, count| {
        show(
            ended,
            vec![season(1, count)],
            vec![
                episode(0, 1, None, None),
                episode(1, 1, Some(TODAY - 9), Some(NOW)),
            ],
        )
    };
    assert_eq!(shelf(&facts(true, 1)), Some(Shelf::Watched));
    assert_eq!(shelf(&facts(false, 1)), Some(Shelf::CaughtUp));
    // Episodes without rows, or an unknown count: never "finished".
    for count in [0, 3] {
        let placement = place(&facts(true, count), NOW);
        assert_eq!(placement.shelf, Some(Shelf::Continue));
        assert_eq!(placement.next, Some(NextUp::default()));
    }
}

#[test]
fn a_started_episode_comes_before_the_next_one_and_a_rewatch_only_while_latest() {
    let mut half = episode(1, 1, Some(TODAY - 9), None);
    half.viewing.position = position(50, NOW - DAY_MS);
    let mut again = episode(1, 2, Some(TODAY - 9), Some(NOW - 9 * DAY_MS));
    again.viewing.position = position(50, NOW - 2 * DAY_MS);
    let seasons = vec![season(1, 3)];
    let last = episode(1, 3, Some(TODAY - 9), None);
    let facts = show(false, seasons.clone(), vec![half, again, last]);
    assert_eq!(next_episode(&facts), Some((1, 1)));
    let facts = show(
        false,
        seasons,
        vec![episode(1, 1, Some(TODAY - 9), None), again, last],
    );
    let next = place(&facts, NOW).next;
    assert_eq!(next.and_then(|n| n.episode), Some((1, 2)));
    assert!(next.is_some_and(|n| n.position.is_some()));
}

#[test]
fn specials_count_as_activity_but_decide_nothing() {
    let facts = show(
        false,
        vec![season(0, 1), season(1, 2)],
        vec![
            episode(0, 1, None, Some(NOW - DAY_MS)),
            episode(1, 1, Some(TODAY - 9), None),
        ],
    );
    let placement = place(&facts, NOW);
    assert_eq!(placement.shelf, Some(Shelf::Continue));
    assert_eq!(placement.next, Some(NextUp::default()));
}

#[test]
fn continue_is_newest_first_and_stalled_titles_leave_it() {
    let at = |id, fresh_at| {
        let facts = movie(None, position(40, fresh_at));
        (id, place(&facts, NOW))
    };
    let mut titles = vec![
        at(1, NOW - 60 * DAY_MS),
        at(2, NOW - 3 * DAY_MS),
        at(3, NOW - DAY_MS),
        at(4, NOW - 60 * DAY_MS + 1),
    ];
    sort_shelf(Shelf::Continue, &mut titles);
    let order: Vec<_> = titles.iter().map(|(id, p)| (*id, p.shelf)).collect();
    let on = Some(Shelf::Continue);
    let stalled = Some(Shelf::PickUpAgain);
    assert_eq!(order, [(3, on), (2, on), (4, on), (1, stalled)]);
}

#[test]
fn caught_up_orders_by_air_date_with_unknown_dates_last() {
    let at = |id, next_air_day, last_activity| {
        let placement = Placement {
            next_air_day,
            last_activity: Some(last_activity),
            ..Default::default()
        };
        (id, placement)
    };
    let mut titles = vec![
        at(1, None, 5),
        at(2, Some(9), 1),
        at(3, Some(4), 1),
        at(4, None, 8),
    ];
    sort_shelf(Shelf::CaughtUp, &mut titles);
    let order: Vec<_> = titles.iter().map(|(id, _)| *id).collect();
    assert_eq!(order, [3, 2, 4, 1]);
}

#[test]
fn suggested_follows_current_interest() {
    let base = |id| Candidate {
        id,
        added_at: NOW - 100 * DAY_MS,
        release_day: Some(TODAY - 900),
        ..Default::default()
    };
    let mut titles = vec![
        Candidate {
            finished: true,
            recommended: true,
            ..base(1)
        },
        Candidate {
            release_day: Some(TODAY + 1),
            recommended: true,
            ..base(2)
        },
        base(3),
        Candidate {
            shared_genres: 5,
            ..base(4)
        },
        Candidate {
            recommended: true,
            ..base(5)
        },
        Candidate {
            release_day: Some(TODAY),
            shared_genres: 2,
            ..base(6)
        },
        Candidate {
            added_at: NOW - 99 * DAY_MS,
            ..base(7)
        },
    ];
    suggested(&mut titles, NOW);
    let order: Vec<_> = titles.iter().map(|title| title.id).collect();
    assert_eq!(order, [6, 5, 4, 7, 3, 2, 1]);
}

#[test]
fn only_known_endings_count() {
    for ended in ["Ended", "canceled", "Cancelled "] {
        assert!(has_ended(Some(ended)), "{ended}");
    }
    for running in [None, Some(""), Some("Returning Series"), Some("Continuing")] {
        assert!(!has_ended(running));
    }
}
