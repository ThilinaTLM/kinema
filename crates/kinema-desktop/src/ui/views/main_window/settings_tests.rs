//! Settings as a page of the main window: opening, Back and what it leaves alone.
use super::*;
use crate::controllers::coordinator::SettingsDestination;
use crate::ui::views::settings::{Section, SettingsView};
use ::core::prelude::v1::test;

fn window(cx: &mut TestAppContext) -> (Entity<AppCoordinator>, WindowHandle<MainWindow>) {
    cx.update(|cx| {
        theme::init(cx);
        theme::set_reduce_motion(true, cx);
        bind_keys(cx);
        crate::ui::primitives::text_input::bind_keys(cx);
    });
    let coordinator = cx.new(|cx| {
        let mut c = AppCoordinator::fixture(Vec::new(), None, cx);
        c.settings = Some(Default::default());
        c
    });
    cx.update(|cx| crate::ui::views::settings::install(&coordinator, cx));
    let main =
        cx.add_window(|window, cx| MainWindow::with_coordinator(coordinator.clone(), window, cx));
    draw(main, cx);
    (coordinator, main)
}
fn draw(main: WindowHandle<MainWindow>, cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.update_window(main.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}
fn keys(main: WindowHandle<MainWindow>, keys: &str, cx: &mut TestAppContext) {
    cx.simulate_keystrokes(main.into(), keys);
    draw(main, cx);
}
fn page(main: WindowHandle<MainWindow>, cx: &mut TestAppContext) -> Option<Entity<SettingsView>> {
    main.read_with(cx, |v, _| v.settings.clone()).unwrap()
}
fn title() -> BrowseTitle {
    BrowseTitle::Tmdb(crate::tmdb::TmdbTitle {
        id: 7,
        kind: MediaKind::Movie,
        name: "Movie seven".into(),
        overview: None,
        release_info: None,
        poster_url: None,
        display: Default::default(),
        imdb: None,
    })
}
fn detail(main: WindowHandle<MainWindow>, cx: &mut TestAppContext) -> Option<EntityId> {
    main.read_with(cx, |v, _| match &v.route {
        Route::Detail(detail) => Some(detail.entity_id()),
        Route::Browse => None,
    })
    .unwrap()
}

#[gpui::test]
fn settings_opens_in_the_main_window_and_typing_does_not_search(cx: &mut TestAppContext) {
    let (_, main) = window(cx);
    keys(main, "secondary-,", cx);
    let first = page(main, cx).expect("the shortcut opens Settings");
    assert_eq!(cx.windows().len(), 1);
    keys(main, "z", cx);
    main.read_with(cx, |v, cx| assert_eq!(v.search.read(cx).text(cx), ""))
        .unwrap();
    // Asked for again, the open page stays.
    keys(main, "secondary-,", cx);
    assert_eq!(page(main, cx), Some(first));
    keys(main, "escape", cx);
    assert!(page(main, cx).is_none());
    keys(main, "z", cx);
    main.read_with(cx, |v, cx| assert_eq!(v.search.read(cx).text(cx), "z"))
        .unwrap();
}

#[gpui::test]
fn back_returns_to_the_same_title_with_its_focus(cx: &mut TestAppContext) {
    let (_, main) = window(cx);
    main.update(cx, |v, window, cx| v.open_title(title(), window, cx))
        .unwrap();
    draw(main, cx);
    keys(main, "tab tab", cx);
    let before = detail(main, cx).expect("a title is open");
    let focused = main
        .update(cx, |_, window, cx| window.focused(cx))
        .unwrap()
        .expect("something on the title has focus");
    keys(main, "secondary-,", cx);
    assert!(page(main, cx).is_some());
    keys(main, "alt-left", cx);
    assert!(page(main, cx).is_none());
    assert_eq!(detail(main, cx), Some(before), "the title was not rebuilt");
    main.update(cx, |_, window, _| assert!(focused.is_focused(window)))
        .unwrap();
    // The next Back leaves the title.
    keys(main, "escape", cx);
    assert!(detail(main, cx).is_none());
}

#[gpui::test]
fn phone_back_goes_section_then_list_then_out(cx: &mut TestAppContext) {
    let (coordinator, main) = window(cx);
    let mut visual = VisualTestContext::from_window(main.into(), cx);
    visual.simulate_resize(size(px(360.), px(780.)));
    draw(main, cx);
    coordinator.update(cx, |c, cx| {
        c.open_settings_at(SettingsDestination::Storage, cx)
    });
    draw(main, cx);
    let view = page(main, cx).unwrap();
    let heading = |cx: &mut TestAppContext| {
        main.update(cx, |_, window, cx| view.read(cx).title(window))
            .unwrap()
    };
    assert_eq!(heading(cx), "Storage");
    let back = visual.debug_bounds("settings-back").expect("Back");
    visual.simulate_click(back.center(), Modifiers::default());
    draw(main, cx);
    assert_eq!(heading(cx), "Settings");
    keys(main, "escape", cx);
    assert!(page(main, cx).is_none());
}

#[gpui::test]
fn escape_closes_the_connect_panel_before_the_page(cx: &mut TestAppContext) {
    let (_, main) = window(cx);
    main.update(cx, |v, window, cx| {
        let coordinator = v.coordinator.clone();
        let view = cx.new(|cx| {
            let mut view = SettingsView::fixture(coordinator, Section::Streaming, window, cx);
            view.fixture_services(crate::ui::views::settings::FixtureServices::Fresh, cx);
            view.fixture_connect("rd", false, cx);
            view
        });
        v.show_settings_fixture(view, cx);
    })
    .unwrap();
    draw(main, cx);
    let view = page(main, cx).unwrap();
    main.update(cx, |_, window, cx| {
        view.update(cx, |v, cx| v.focus_secret(window, cx))
    })
    .unwrap();
    draw(main, cx);
    assert!(view.read_with(cx, |v, _| v.connect_open()));
    keys(main, "escape", cx);
    assert!(!view.read_with(cx, |v, _| v.connect_open()));
    assert!(page(main, cx).is_some(), "one Esc closes one thing");
    keys(main, "escape", cx);
    assert!(page(main, cx).is_none());
}

#[gpui::test]
fn opening_a_title_leaves_settings(cx: &mut TestAppContext) {
    let (coordinator, main) = window(cx);
    coordinator.update(cx, |c, cx| c.about(cx));
    draw(main, cx);
    assert!(page(main, cx).is_some());
    main.update(cx, |v, window, cx| v.open_title(title(), window, cx))
        .unwrap();
    draw(main, cx);
    assert!(page(main, cx).is_none());
    assert!(detail(main, cx).is_some());
}

#[gpui::test]
fn a_request_from_elsewhere_restores_a_hidden_main_window(cx: &mut TestAppContext) {
    let (_, main) = window(cx);
    let restores = Rc::new(std::cell::Cell::new(0));
    let seen = restores.clone();
    cx.update(|cx| {
        crate::controllers::lifecycle::set_main_restorer(
            Rc::new(move |_| {
                seen.set(seen.get() + 1);
                true
            }),
            cx,
        )
    });
    let other = cx.add_window(|_, _| gpui::Empty);
    other
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.update(crate::controllers::lifecycle::show_settings);
    draw(main, cx);
    assert!(page(main, cx).is_some());
    assert_eq!(restores.get(), 1);
    cx.update(|cx| assert_eq!(cx.active_window(), Some(main.into())));
}

#[gpui::test]
fn settings_waits_while_the_welcome_is_open(cx: &mut TestAppContext) {
    let (coordinator, main) = window(cx);
    coordinator.update(cx, |c, cx| c.open_welcome(cx));
    draw(main, cx);
    coordinator.update(cx, |c, cx| c.open_settings(cx));
    draw(main, cx);
    assert!(page(main, cx).is_none());
    assert!(main.read_with(cx, |v, _| v.welcome_open()).unwrap());
}

#[gpui::test]
fn the_welcome_covers_settings_and_back_steps_inside_it(cx: &mut TestAppContext) {
    use crate::settings::WelcomeState;
    use crate::ui::views::settings::WelcomeStep;
    use kinema_core::sources::DebridKind;
    let (coordinator, main) = window(cx);
    let open = |cx: &mut TestAppContext| {
        coordinator.update(cx, |c, cx| c.about(cx));
        draw(main, cx);
        coordinator.update(cx, |c, cx| c.open_welcome(cx));
        draw(main, cx);
        main.read_with(cx, |v, _| v.welcome.clone().unwrap())
            .unwrap()
    };
    let welcome = open(cx);
    welcome.update(cx, |v, cx| {
        v.welcome_go(WelcomeStep::Connect(DebridKind::RealDebrid), cx)
    });
    draw(main, cx);
    keys(main, "escape", cx);
    let step = welcome.read_with(cx, |v, _| v.welcome_step());
    assert_eq!(step, Some(WelcomeStep::Choose));
    keys(main, "escape", cx);
    assert!(main.read_with(cx, |v, _| v.welcome_open()).unwrap());
    // Skipping returns to Settings; finishing goes to the titles.
    welcome.update(cx, |v, cx| v.finish_welcome(WelcomeState::Skipped, cx));
    draw(main, cx);
    assert!(page(main, cx).is_some());
    let welcome = open(cx);
    // Without a worker the save cannot be sent, so the page stays to say so.
    welcome.update(cx, |v, cx| v.finish_welcome(WelcomeState::Completed, cx));
    draw(main, cx);
    assert!(main.read_with(cx, |v, _| v.welcome_open()).unwrap());
    welcome.update(cx, |_, cx| {
        cx.emit(crate::ui::views::settings::WelcomeClosed(
            WelcomeState::Completed,
        ))
    });
    draw(main, cx);
    assert!(!main.read_with(cx, |v, _| v.welcome_open()).unwrap());
    assert!(page(main, cx).is_none());
}

/// Opens a fixture player window and puts it in full screen.
fn fullscreen_player(
    coordinator: &Entity<AppCoordinator>,
    cx: &mut TestAppContext,
) -> AnyWindowHandle {
    let player = cx
        .update(|cx| {
            crate::ui::views::player::open_fixture(
                "fixture",
                kinema_core::media::playback_title("The Show", Some((1, 1, None))),
                Default::default(),
                coordinator.clone(),
                cx,
            )
        })
        .expect("fixture player");
    player
        .update(cx, |_, window, _| {
            window.toggle_fullscreen();
            window.activate_window();
        })
        .unwrap();
    cx.run_until_parked();
    player.into()
}

#[gpui::test]
fn settings_asked_for_in_a_full_screen_player_is_not_covered_by_it(cx: &mut TestAppContext) {
    let (coordinator, main) = window(cx);
    let player = fullscreen_player(&coordinator, cx);
    let fullscreen =
        |cx: &mut TestAppContext| player.update(cx, |_, w, _| w.is_fullscreen()).unwrap();
    assert!(fullscreen(cx));
    coordinator.update(cx, |c, cx| {
        c.open_settings_at(SettingsDestination::Subtitles, cx)
    });
    draw(main, cx);
    assert!(page(main, cx).is_some());
    assert!(!fullscreen(cx));
    cx.update(|cx| assert_eq!(cx.active_window(), Some(main.into())));

    // Opened from the main window, a player on another screen is left alone.
    keys(main, "escape", cx);
    player
        .update(cx, |_, window, _| window.toggle_fullscreen())
        .unwrap();
    main.update(cx, |_, window, _| window.activate_window())
        .unwrap();
    keys(main, "secondary-,", cx);
    assert!(page(main, cx).is_some());
    assert!(fullscreen(cx));
}
