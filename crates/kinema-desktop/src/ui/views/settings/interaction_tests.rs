#![allow(clippy::unwrap_used)]
use super::*;
use ::core::prelude::v1::test;

#[gpui::test]
fn failed_save_reconciles_preview_without_a_settings_view(cx: &mut TestAppContext) {
    cx.update(theme::init);
    let coordinator = cx.new(|cx| {
        let mut state = AppCoordinator::fixture(Vec::new(), None, cx);
        state.settings = Some(Settings::default());
        state
    });
    cx.update(|cx| {
        install(&coordinator, cx);
        cx.global_mut::<SettingsState>().pending_save = Some(17);
        theme::apply_preferences(
            ThemeChoice::Light,
            MotionChoice::Always,
            Default::default(),
            cx,
        );
    });
    coordinator.update(cx, |_, cx| {
        cx.emit(CoordinatorEvent::App(crate::app::AppEvent {
            generation: 17,
            outcome: AppOutcome::Failed {
                message: "fixture save failure".into(),
            },
        }))
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(theme::theme(cx).mode, theme::Mode::Dark);
        assert!(!theme::theme(cx).reduce_motion);
        assert_eq!(cx.global::<SettingsState>().pending_save, None);
    });
}

fn fixture_window(section: Section, cx: &mut TestAppContext) -> WindowHandle<SettingsView> {
    cx.update(theme::init);
    let handle = cx.add_window(move |window, cx| {
        let coordinator = cx.new(|cx| {
            let mut state = AppCoordinator::fixture(Vec::new(), None, cx);
            state.settings = Some(Settings::default());
            state
        });
        SettingsView::fixture(coordinator, section, window, cx)
    });
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    handle
}

#[gpui::test]
fn sections_open_and_phone_back_returns_to_the_list(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Streaming, cx);
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.section, Section::Streaming);
            view.back_to_sections(window, cx);
            assert!(!view.page_open);
            view.select_section(Section::Storage, cx);
            assert_eq!(view.section, Section::Storage);
            assert!(view.page_open);
        })
        .unwrap();
    // Every section renders.
    for section in Section::ALL {
        handle
            .update(cx, |view, _, cx| view.select_section(section, cx))
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }
}

#[gpui::test]
fn limit_presets_apply_and_custom_keeps_the_field(cx: &mut TestAppContext) {
    const GB: u64 = 1024 * 1024 * 1024;
    let handle = fixture_window(Section::Storage, cx);
    handle
        .update(cx, |view, _, cx| {
            assert!(!view.custom_limit, "the default is a preset");
            view.choose_limit(Some(50), cx);
            assert_eq!(view.settings.media_limit_bytes, 50 * GB);
            assert_eq!(view.limit.read(cx).text(), "50");
            view.choose_limit(None, cx);
            assert!(view.custom_limit);
            assert_eq!(
                view.settings.media_limit_bytes,
                50 * GB,
                "Custom alone changes nothing"
            );
            view.limit.update(cx, |input, cx| input.set_text("35", cx));
            view.apply_limit(cx);
            assert_eq!(view.settings.media_limit_bytes, 35 * GB);
            view.limit.update(cx, |input, cx| input.set_text("0", cx));
            view.apply_limit(cx);
            assert!(view.errors.contains_key("Cache limit"));
            assert_eq!(view.settings.media_limit_bytes, 35 * GB);
            view.choose_limit(Some(10), cx);
            assert!(!view.custom_limit);
            assert!(!view.errors.contains_key("Cache limit"));
            assert_eq!(view.settings.media_limit_bytes, 10 * GB);
        })
        .unwrap();
}

#[gpui::test]
fn a_picked_player_is_stored_only_when_usable(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Playback, cx);
    handle
        .update(cx, |view, _, cx| {
            view.use_picked_player(std::path::Path::new("relative/mpv"), cx);
            assert_eq!(view.settings.player, PlayerChoice::Embedded);
            assert!(view.errors.contains_key("Player"));
            let program = std::env::temp_dir().join("mplayer.exe");
            view.use_picked_player(&program, cx);
            assert_eq!(view.settings.player, PlayerChoice::Custom(program));
            assert!(!view.errors.contains_key("Player"));
        })
        .unwrap();
}

#[gpui::test]
fn subtitle_moves_apply_and_the_list_redraws(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Subtitles, cx);
    handle
        .update(cx, |view, _, cx| {
            view.change("Subtitles", SettingChange::SubtitleAdd("es"), cx);
            view.change("Subtitles", SettingChange::SubtitleAdd("pt"), cx);
            view.change("Subtitles", SettingChange::SubtitleMove("pt", 0), cx);
            assert_eq!(view.settings.subtitle_languages.codes(), ["pt", "en", "es"]);
        })
        .unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

// ── Services ─────────────────────────────────────────────────────────────────
use crate::app::{AppEvent, CredentialFailure, CredentialTarget};
use services::{Presence, ServiceState};

const RD: CredentialTarget = CredentialTarget::Debrid(DebridKind::RealDebrid);

fn services_window(state: FixtureServices, cx: &mut TestAppContext) -> WindowHandle<SettingsView> {
    let handle = fixture_window(Section::Streaming, cx);
    handle
        .update(cx, |view, _, cx| view.fixture_services(state, cx))
        .unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    handle
}
/// Opens Real-Debrid's panel with a pasted value and a save "in flight".
fn pending_connect(view: &mut SettingsView, generation: u64, cx: &mut Context<SettingsView>) {
    view.open_connect(Service::RealDebrid, None, cx);
    view.secret
        .update(cx, |input, cx| input.set_text("fixture-token", cx));
    view.pending.insert(
        generation,
        Pending::Connect {
            service: Service::RealDebrid,
            target: RD,
        },
    );
    if let Some(panel) = &mut view.connect {
        panel.pending = Some((generation, RD));
    }
}
fn debrid_presence(view: &SettingsView, cx: &App) -> Presence {
    let state = view.coordinator.read(cx);
    Presence::of(
        state
            .credentials
            .iter()
            .find(|(kind, _)| *kind == DebridKind::RealDebrid)
            .map(|(_, s)| s),
    )
}

#[gpui::test]
fn a_rejected_or_unreachable_paste_keeps_the_field_and_saves_nothing(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Fresh, cx);
    for (generation, failure, line) in [
        (
            7,
            CredentialFailure::Rejected(RD),
            "Real-Debrid didn't accept this API token. Copy it again and check that nothing is missing.",
        ),
        (
            8,
            CredentialFailure::Unreachable,
            "Couldn't reach Real-Debrid. Check your connection, then try again.",
        ),
    ] {
        handle
            .update(cx, |view, _, cx| {
                pending_connect(view, generation, cx);
                view.outcome(
                    &AppEvent {
                        generation,
                        outcome: AppOutcome::CredentialFailed {
                            target: RD,
                            failure,
                        },
                    },
                    cx,
                );
                let panel = view.connect.clone().expect("the panel stays open");
                assert_eq!(panel.error.as_deref(), Some(line));
                assert_eq!(panel.pending, None);
                // Saving unchecked is offered only when nothing was learned.
                assert_eq!(
                    panel.offer_unchecked,
                    failure == CredentialFailure::Unreachable
                );
                assert_eq!(view.secret.read(cx).text(), "fixture-token");
                assert_eq!(debrid_presence(view, cx), Presence::Missing);
                assert_eq!(
                    view.service_state(Service::RealDebrid, cx),
                    ServiceState::Missing
                );
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }
    // A result for a panel that was cancelled meanwhile changes nothing.
    handle
        .update(cx, |view, _, cx| {
            pending_connect(view, 9, cx);
            view.close_connect(cx);
            assert_eq!(view.secret.read(cx).text(), "", "cancel drops the paste");
            view.outcome(
                &AppEvent {
                    generation: 9,
                    outcome: AppOutcome::CredentialFailed {
                        target: RD,
                        failure: CredentialFailure::Rejected(RD),
                    },
                },
                cx,
            );
            assert!(view.connect.is_none());
        })
        .unwrap();
}

#[gpui::test]
fn connect_and_save_without_checking_clear_the_field_and_set_the_status(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Fresh, cx);
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(view.attention(Section::Streaming, cx), Some(Tone::Warn));
            view.open_connect(Service::RealDebrid, None, cx);
            view.submit_connect(true, cx);
            // Nothing pasted: an error line, nothing sent.
            assert_eq!(
                view.connect.as_ref().and_then(|p| p.error.as_deref()),
                Some("Paste the API token first.")
            );
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-token", cx));
            view.submit_connect(true, cx);
        })
        .unwrap();
    cx.run_until_parked();
    handle
        .update(cx, |view, _, cx| {
            assert!(view.connect.is_none(), "success closes the panel");
            assert_eq!(view.secret.read(cx).text(), "");
            assert_eq!(debrid_presence(view, cx), Presence::Present);
            assert_eq!(
                view.service_state(Service::RealDebrid, cx),
                ServiceState::Connected(Some("tlm".into()))
            );
            assert_eq!(
                view.attention(Section::Streaming, cx),
                None,
                "a debrid is connected"
            );
            view.open_connect(Service::Tmdb, None, cx);
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-token", cx));
            view.submit_connect(false, cx);
        })
        .unwrap();
    cx.run_until_parked();
    handle
        .update(cx, |view, _, cx| {
            assert!(view.connect.is_none());
            assert_eq!(view.secret.read(cx).text(), "");
            let state = view.service_state(Service::Tmdb, cx);
            assert_eq!(state, ServiceState::NotChecked);
            assert_eq!(state.status(Service::Tmdb).text.as_ref(), "Not checked");
        })
        .unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

#[gpui::test]
fn opensubtitles_connects_the_key_then_the_login(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Fresh, cx);
    handle
        .update(cx, |view, _, cx| {
            view.open_connect(Service::OpenSubtitles, None, cx);
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-key", cx));
            view.username
                .update(cx, |input, cx| input.set_text("tlm", cx));
            view.submit_connect(true, cx);
            assert_eq!(
                view.connect.as_ref().and_then(|p| p.error.as_deref()),
                Some("Enter both a username and a password.")
            );
            view.password
                .update(cx, |input, cx| input.set_text("fixture-password", cx));
            view.submit_connect(true, cx);
        })
        .unwrap();
    cx.run_until_parked();
    handle
        .update(cx, |view, _, cx| {
            assert!(view.connect.is_none());
            assert_eq!(view.opensubtitles.key, Presence::Present);
            assert_eq!(view.opensubtitles.login, Presence::Present);
            for input in [&view.secret, &view.username, &view.password] {
                assert_eq!(input.read(cx).text(), "");
            }
        })
        .unwrap();
}

#[gpui::test]
fn a_busy_worker_is_said_and_the_paste_is_kept(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Fresh, cx);
    handle
        .update(cx, |view, _, cx| {
            // The workerless coordinator refuses every command.
            view.fixture = false;
            view.open_connect(Service::Tmdb, None, cx);
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-token", cx));
            view.submit_connect(true, cx);
            assert_eq!(
                view.connect.as_ref().and_then(|p| p.error.as_deref()),
                Some("Kinema is busy. Try again.")
            );
            assert_eq!(view.secret.read(cx).text(), "fixture-token");
            // Changing rows drops it.
            view.open_connect(Service::AllDebrid, None, cx);
            assert_eq!(view.secret.read(cx).text(), "");
        })
        .unwrap();
}

#[gpui::test]
fn use_for_streams_disconnect_and_banners(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Ready, cx);
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(view.attention(Section::Streaming, cx), None);
            assert_eq!(view.settings.debrid, DebridKind::RealDebrid);
            view.use_for_streams(Service::AllDebrid, cx);
            assert_eq!(view.settings.debrid, DebridKind::AllDebrid);
            view.use_for_streams(Service::Tmdb, cx);
            assert_eq!(view.settings.debrid, DebridKind::AllDebrid);
        })
        .unwrap();
    handle
        .update(cx, |view, _, cx| view.disconnect(Service::RealDebrid, cx))
        .unwrap();
    cx.run_until_parked();
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(debrid_presence(view, cx), Presence::Missing);
            assert_eq!(view.attention(Section::Streaming, cx), Some(Tone::Warn));
            view.fixture_services(FixtureServices::Rejected, cx);
            assert_eq!(view.attention(Section::Streaming, cx), Some(Tone::Error));
            assert_eq!(
                view.service_state(Service::RealDebrid, cx),
                ServiceState::Rejected(RD)
            );
            view.fixture_services(FixtureServices::Keyring, cx);
            assert_eq!(view.attention(Section::Streaming, cx), Some(Tone::Error));
        })
        .unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

#[gpui::test]
fn search_with_changes_the_primary_provider(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Ready, cx);
    handle
        .update(cx, |view, _, cx| {
            view.change("Search with", SettingChange::Primary(ProviderId::Tmdb), cx);
            assert_eq!(
                services::search_with(&view.settings.metadata_priority, true),
                ProviderId::Tmdb
            );
        })
        .unwrap();
}

// ── Welcome page ────────────────────────────────────────────────────────────
use crate::settings::WelcomeState;
use std::{cell::RefCell, rc::Rc};

/// Stands in for the main window.
struct WelcomeHost {
    welcome: Entity<SettingsView>,
    _subscription: Subscription,
}
impl Render for WelcomeHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.welcome.clone())
    }
}
fn welcome_host(
    services: FixtureServices,
    cx: &mut TestAppContext,
) -> (Entity<SettingsView>, VisualTestContext, Closed) {
    cx.update(|cx| {
        theme::init(cx);
        crate::ui::primitives::text_input::bind_keys(cx);
    });
    let closed = Closed::default();
    let sink = closed.clone();
    let handle = cx.add_window(move |window, cx| {
        let coordinator = cx.new(|cx| {
            let mut state = AppCoordinator::fixture(Vec::new(), None, cx);
            state.settings = Some(Settings::default());
            state
        });
        let welcome = cx.new(|cx| {
            let mut view =
                SettingsView::welcome_fixture(coordinator, WelcomeStep::Choose, window, cx);
            view.fixture_services(services, cx);
            view
        });
        let subscription = cx.subscribe(&welcome, move |_, _, event: &WelcomeClosed, _| {
            sink.borrow_mut().push(event.0)
        });
        WelcomeHost {
            welcome,
            _subscription: subscription,
        }
    });
    let welcome = handle
        .read_with(cx, |host, _| host.welcome.clone())
        .unwrap();
    let visual = VisualTestContext::from_window(handle.into(), cx);
    visual.run_until_parked();
    (welcome, visual, closed)
}
type Closed = Rc<RefCell<Vec<WelcomeState>>>;
const CONNECT_RD: WelcomeStep = WelcomeStep::Connect(DebridKind::RealDebrid);
const CONNECT_AD: WelcomeStep = WelcomeStep::Connect(DebridKind::AllDebrid);

/// A key press and its release: buttons act on the release.
fn press(keystroke: &str, cx: &mut VisualTestContext) {
    let keystroke = Keystroke::parse(keystroke).unwrap();
    cx.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(KeyUpEvent { keystroke });
}
fn step(welcome: &Entity<SettingsView>, cx: &VisualTestContext) -> WelcomeStep {
    welcome.read_with(cx, |view, _| view.welcome_step().unwrap())
}
fn title(welcome: &Entity<SettingsView>, cx: &VisualTestContext) -> String {
    welcome.read_with(cx, |view, cx| {
        view.welcome_heading(view.welcome_step().unwrap(), cx)
            .0
            .to_string()
    })
}
/// Pastes a token into the open panel and submits it.
fn paste(welcome: &Entity<SettingsView>, verify: bool, cx: &mut VisualTestContext) {
    welcome.update(cx, |view, cx| {
        view.secret
            .update(cx, |input, cx| input.set_text("fixture-token", cx));
        view.submit_connect(verify, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn welcome_connects_the_chosen_service_and_uses_it_for_streams(cx: &mut TestAppContext) {
    let (welcome, mut cx, closed) = welcome_host(FixtureServices::Fresh, cx);
    let cx = &mut cx;
    assert_eq!(title(&welcome, cx), "How do you want to watch?");
    // By keyboard: the first answer has focus, down moves to the second.
    press("down", cx);
    press("enter", cx);
    assert_eq!(step(&welcome, cx), CONNECT_AD);
    cx.update(|window, cx| {
        let secret = welcome.read(cx).secret.read(cx).focus_handle(cx);
        assert!(secret.is_focused(window), "ready to paste");
    });
    paste(&welcome, true, cx);
    assert_eq!(step(&welcome, cx), WelcomeStep::Extras);
    assert_eq!(title(&welcome, cx), "You're ready to watch");
    welcome.update(cx, |view, cx| {
        assert_eq!(view.settings.debrid, DebridKind::AllDebrid);
        assert_eq!(view.secret.read(cx).text(), "");
        view.finish_welcome(WelcomeState::Completed, cx);
        assert_eq!(view.settings.welcome, WelcomeState::Completed);
    });
    assert_eq!(*closed.borrow(), [WelcomeState::Completed]);
}

#[gpui::test]
fn welcome_asks_about_the_player_only_when_it_cannot_start(cx: &mut TestAppContext) {
    let (welcome, mut cx, _) = welcome_host(FixtureServices::Fresh, cx);
    let cx = &mut cx;
    let missing = Err(kinema_mpv::PlaybackFailure::LibmpvUnavailable);
    welcome.update(cx, |view, cx| {
        view.fixture_environment(missing);
        view.welcome_go(CONNECT_RD, cx);
    });
    paste(&welcome, true, cx);
    assert_eq!(step(&welcome, cx), WelcomeStep::Player);
    assert_eq!(title(&welcome, cx), "One thing is missing");
    // Going on without a player never claims that watching works.
    welcome.update(cx, |view, cx| view.welcome_go(WelcomeStep::Extras, cx));
    assert_eq!(title(&welcome, cx), "Ready to browse");
    // An installed player instead.
    welcome.update(cx, |view, cx| {
        view.apply_player(crate::player::ExternalPlayer::Mpv.choice(), cx)
    });
    assert_eq!(title(&welcome, cx), "You're ready to watch");
    welcome.update(cx, |view, cx| {
        view.apply_player(crate::player::ExternalPlayer::Vlc.choice(), cx)
    });
    assert_eq!(title(&welcome, cx), "Ready to browse", "VLC was not found");
}

#[gpui::test]
fn welcome_does_not_claim_ready_for_an_unchecked_or_missing_account(cx: &mut TestAppContext) {
    let (welcome, mut cx, _) = welcome_host(FixtureServices::Fresh, cx);
    let cx = &mut cx;
    welcome.update(cx, |view, cx| view.welcome_go(WelcomeStep::Extras, cx));
    assert_eq!(title(&welcome, cx), "Ready to browse", "just browse");
    welcome.update(cx, |view, cx| view.welcome_go(CONNECT_RD, cx));
    paste(&welcome, false, cx);
    assert_eq!(step(&welcome, cx), WelcomeStep::Extras);
    assert_eq!(title(&welcome, cx), "Ready to browse", "saved unchecked");
}

#[gpui::test]
fn welcome_back_returns_to_the_question_and_never_skips(cx: &mut TestAppContext) {
    let (welcome, mut cx, closed) = welcome_host(FixtureServices::Fresh, cx);
    let cx = &mut cx;
    welcome.update(cx, |view, cx| {
        view.welcome_go(CONNECT_RD, cx);
        view.secret
            .update(cx, |input, cx| input.set_text("fixture-only-value", cx));
    });
    cx.run_until_parked();
    // Esc in the field.
    press("escape", cx);
    assert_eq!(step(&welcome, cx), WelcomeStep::Choose);
    welcome.update(cx, |view, cx| {
        assert!(view.connect.is_none());
        assert_eq!(view.secret.read(cx).text(), "", "Back drops the paste");
        view.welcome_back(cx);
        // An open extra closes before the step is left.
        view.welcome_go(WelcomeStep::Extras, cx);
        view.open_connect(Service::Tmdb, None, cx);
        view.welcome_back(cx);
        assert!(view.connect.is_none());
    });
    assert_eq!(step(&welcome, cx), WelcomeStep::Extras);
    assert!(closed.borrow().is_empty());
}

#[gpui::test]
fn welcome_extras_stay_on_the_page_and_a_connected_service_is_not_asked_again(
    cx: &mut TestAppContext,
) {
    let (welcome, mut cx, _) = welcome_host(FixtureServices::Ready, cx);
    let cx = &mut cx;
    press("enter", cx);
    assert_eq!(step(&welcome, cx), WelcomeStep::Extras);
    welcome.update(cx, |view, cx| view.open_connect(Service::Tmdb, None, cx));
    paste(&welcome, true, cx);
    assert_eq!(step(&welcome, cx), WelcomeStep::Extras);
}

#[gpui::test]
fn welcome_offers_a_recheck_when_the_keyring_is_unavailable(cx: &mut TestAppContext) {
    let (welcome, mut cx, _) = welcome_host(FixtureServices::Keyring, cx);
    let cx = &mut cx;
    press("enter", cx);
    assert_eq!(step(&welcome, cx), CONNECT_RD);
    cx.update(|window, cx| {
        let secret = welcome.read(cx).secret.read(cx).focus_handle(cx);
        assert!(!secret.is_focused(window), "there is nothing to paste into");
    });
}

#[gpui::test]
fn each_section_marks_only_its_own_problem(cx: &mut TestAppContext) {
    let handle = services_window(FixtureServices::Fresh, cx);
    handle
        .update(cx, |view, _, cx| {
            let marked = |view: &SettingsView, cx: &App| -> Vec<_> {
                Section::ALL
                    .into_iter()
                    .filter(|section| view.attention(*section, cx).is_some())
                    .collect()
            };
            // Only a missing debrid account needs anything of a new user.
            assert_eq!(marked(view, cx), [Section::Streaming]);
            assert_eq!(
                view.summary(Section::Streaming, cx),
                "Connect an account to play"
            );
            assert_eq!(view.summary(Section::Catalog, cx), "Cinemeta");
            view.fixture_services(FixtureServices::Ready, cx);
            assert!(marked(view, cx).is_empty());
            view.fixture_services(FixtureServices::Keyring, cx);
            assert_eq!(
                marked(view, cx),
                [Section::Streaming, Section::Catalog, Section::Subtitles]
            );
        })
        .unwrap();
}

/// Down walks a page's controls without changing any of them, and the page
/// follows the focus.
#[gpui::test]
fn tv_remote_walks_the_controls_and_the_page_follows(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Storage, cx);
    cx.update(|cx| theme::set_density(theme::Density::Tv, cx));
    let mut visual = VisualTestContext::from_window(handle.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(960.), gpui::px(400.)));
    let before = handle
        .update(&mut visual, |view, window, cx| {
            view.sidebar.focus(window, cx);
            view.settings.media_limit_bytes
        })
        .unwrap();
    visual.run_until_parked();
    visual.simulate_keystrokes("right down down down down down down down");
    visual.run_until_parked();
    handle
        .update(&mut visual, |view, _, _| {
            assert!(view.scroll.offset().y < gpui::Pixels::ZERO);
            assert_eq!(view.settings.media_limit_bytes, before);
        })
        .unwrap();
}

/// A remote has arrows only: right enters a page of static content, the
/// arrows scroll it, left returns to the sections.
#[gpui::test]
fn tv_remote_scrolls_a_static_page_and_returns(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Playback, cx);
    handle
        .update(cx, |view, _, cx| {
            view.shortcuts_open = true;
            cx.notify();
        })
        .unwrap();
    cx.update(|cx| theme::set_density(theme::Density::Tv, cx));
    let mut visual = VisualTestContext::from_window(handle.into(), cx);
    visual.simulate_resize(gpui::size(gpui::px(960.), gpui::px(540.)));
    handle
        .update(&mut visual, |view, window, cx| {
            view.sidebar.focus(window, cx)
        })
        .unwrap();
    visual.run_until_parked();
    visual.simulate_keystrokes("right");
    handle
        .update(&mut visual, |view, window, _| {
            assert!(view.page_focus.is_focused(window));
        })
        .unwrap();
    visual.simulate_keystrokes("down down");
    handle
        .update(&mut visual, |view, _, _| {
            assert!(view.scroll.offset().y < gpui::Pixels::ZERO);
            assert_eq!(view.section, Section::Playback);
        })
        .unwrap();
    visual.simulate_keystrokes("left");
    handle
        .update(&mut visual, |view, window, _| {
            assert!(view.sidebar.is_focused(window));
        })
        .unwrap();
}
