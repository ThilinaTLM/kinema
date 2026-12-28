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
        cx.global_mut::<SettingsWindows>().pending_save = Some(17);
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
        assert_eq!(cx.global::<SettingsWindows>().pending_save, None);
    });
}

#[gpui::test]
fn settings_window_is_reused_and_closing_does_not_quit_main(cx: &mut TestAppContext) {
    cx.update(theme::init);
    let main = cx.add_window(TextInput::new);
    let coordinator = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
    cx.update(|cx| {
        install(&coordinator, cx);
        open(coordinator.clone(), Section::Services, cx);
        let first = cx.global::<SettingsWindows>().window.unwrap();
        open(coordinator.clone(), Section::About, cx);
        assert_eq!(first, cx.global::<SettingsWindows>().window.unwrap());
        first
            .update(cx, |view, window, cx| {
                assert_eq!(view.section, Section::About);
                window.remove_window();
                cx.notify();
            })
            .unwrap();
    });
    cx.run_until_parked();
    assert!(main.update(cx, |_, _, _| ()).is_ok());
    assert!(!coordinator.read_with(cx, |state, _| state.quit_requested));
    cx.update(|cx| {
        open(coordinator.clone(), Section::Storage, cx);
        cx.global::<SettingsWindows>()
            .window
            .unwrap()
            .update(cx, |view, _, _| {
                assert_eq!(view.section, Section::Storage);
            })
            .unwrap();
    });
}

fn fixture_window(section: Section, cx: &mut TestAppContext) -> WindowHandle<SettingsWindow> {
    cx.update(theme::init);
    let handle = cx.add_window(move |window, cx| {
        let coordinator = cx.new(|cx| {
            let mut state = AppCoordinator::fixture(Vec::new(), None, cx);
            state.settings = Some(Settings::default());
            state
        });
        SettingsWindow::fixture(coordinator, section, window, cx)
    });
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    handle
}

#[gpui::test]
fn sections_open_and_phone_back_returns_to_the_list(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Services, cx);
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.section, Section::Services);
            view.back_to_sections(window, cx);
            assert!(!view.page_open);
            view.select_section(Section::Storage, cx);
            assert_eq!(view.section, Section::Storage);
            assert!(view.page_open);
            // Only warn and error mark the sidebar.
            view.set_services_attention(Some(Tone::Ok), cx);
            assert_eq!(view.services_attention(), None);
            view.set_services_attention(Some(Tone::Error), cx);
            assert_eq!(view.services_attention(), Some(Tone::Error));
            view.set_services_attention(None, cx);
            assert_eq!(view.services_attention(), None);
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
    let handle = fixture_window(Section::Playback, cx);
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

fn services_window(
    state: FixtureServices,
    cx: &mut TestAppContext,
) -> WindowHandle<SettingsWindow> {
    let handle = fixture_window(Section::Services, cx);
    handle
        .update(cx, |view, _, cx| view.fixture_services(state, cx))
        .unwrap();
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    handle
}
/// Opens Real-Debrid's panel with a pasted value and a save "in flight".
fn pending_connect(view: &mut SettingsWindow, generation: u64, cx: &mut Context<SettingsWindow>) {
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
fn debrid_presence(view: &SettingsWindow, cx: &App) -> Presence {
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
            "Real-Debrid didn't accept this API token.",
        ),
        (
            8,
            CredentialFailure::Unreachable,
            "Couldn't reach Real-Debrid.",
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
            assert_eq!(view.services_attention(), Some(Tone::Warn));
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
            assert_eq!(view.services_attention(), None, "a debrid is connected");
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
            assert_eq!(view.services_attention(), None);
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
            assert_eq!(view.services_attention(), Some(Tone::Warn));
            view.fixture_services(FixtureServices::Rejected, cx);
            assert_eq!(view.services_attention(), Some(Tone::Error));
            assert_eq!(
                view.service_state(Service::RealDebrid, cx),
                ServiceState::Rejected(RD)
            );
            view.fixture_services(FixtureServices::Keyring, cx);
            assert_eq!(view.services_attention(), Some(Tone::Error));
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

// ── Welcome sheet ────────────────────────────────────────────────────────────
use crate::settings::WelcomeState;
use std::{cell::RefCell, rc::Rc};

actions!(welcome_test, [HostEscape, HostTab]);
/// Stands in for the main window: host bindings that the sheet must outrank.
struct WelcomeHost {
    welcome: Entity<SettingsWindow>,
    host_actions: Rc<RefCell<u32>>,
    _subscription: Subscription,
}
impl Render for WelcomeHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (escape, tab) = (self.host_actions.clone(), self.host_actions.clone());
        div()
            .key_context("WelcomeTestHost")
            .on_action(move |_: &HostEscape, _, _| *escape.borrow_mut() += 1)
            .on_action(move |_: &HostTab, _, _| *tab.borrow_mut() += 1)
            .size_full()
            .relative()
            .child(self.welcome.clone())
    }
}
fn welcome_host(
    step: WelcomeStep,
    cx: &mut TestAppContext,
) -> (
    WindowHandle<WelcomeHost>,
    Rc<RefCell<Vec<WelcomeState>>>,
    Rc<RefCell<u32>>,
) {
    cx.update(|cx| {
        theme::init(cx);
        cx.bind_keys([
            KeyBinding::new("escape", HostEscape, Some("WelcomeTestHost")),
            KeyBinding::new("tab", HostTab, Some("WelcomeTestHost")),
        ]);
    });
    let closed = Rc::new(RefCell::new(Vec::new()));
    let host_actions = Rc::new(RefCell::new(0));
    let handle = cx.add_window({
        let (closed, host_actions) = (closed.clone(), host_actions.clone());
        move |window, cx| {
            let coordinator = cx.new(|cx| {
                let mut state = AppCoordinator::fixture(Vec::new(), None, cx);
                state.settings = Some(Settings::default());
                state
            });
            let welcome =
                cx.new(|cx| SettingsWindow::welcome_fixture(coordinator, step, window, cx));
            let sink = closed;
            let subscription = cx.subscribe(&welcome, move |_, _, event: &WelcomeClosed, _| {
                sink.borrow_mut().push(event.0)
            });
            WelcomeHost {
                welcome,
                host_actions,
                _subscription: subscription,
            }
        }
    });
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
    cx.run_until_parked();
    (handle, closed, host_actions)
}
fn key(handle: WindowHandle<WelcomeHost>, keystroke: &str, cx: &mut TestAppContext) {
    cx.update_window(handle.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        window.dispatch_event(
            KeyDownEvent {
                keystroke: Keystroke::parse(keystroke).unwrap(),
                is_held: false,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
        window.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();
}
fn welcome_of(
    handle: WindowHandle<WelcomeHost>,
    cx: &mut TestAppContext,
) -> Entity<SettingsWindow> {
    handle
        .read_with(cx, |host, _| host.welcome.clone())
        .unwrap()
}

#[gpui::test]
fn welcome_walks_the_steps_and_done_records_completed(cx: &mut TestAppContext) {
    let (handle, closed, _) = welcome_host(WelcomeStep::Metadata, cx);
    let welcome = welcome_of(handle, cx);
    welcome.update(cx, |view, cx| {
        assert_eq!(view.welcome_step(), Some(WelcomeStep::Metadata));
        // The Debrid step drives the same setting change as Settings › Accounts.
        view.welcome_go(WelcomeStep::Debrid, cx);
        view.change("Debrid", SettingChange::Debrid(DebridKind::AllDebrid), cx);
        view.welcome_go(WelcomeStep::Storage, cx);
        view.limit.update(cx, |input, cx| input.set_text("35", cx));
        view.finish_welcome(WelcomeState::Completed, cx);
        assert_eq!(view.settings.welcome, WelcomeState::Completed);
        assert_eq!(view.settings.debrid, DebridKind::AllDebrid);
        assert_eq!(view.settings.media_limit_bytes, 35 * 1024 * 1024 * 1024);
    });
    assert_eq!(*closed.borrow(), [WelcomeState::Completed]);
}

#[gpui::test]
fn welcome_done_with_an_invalid_limit_stays_open_and_skip_still_closes(cx: &mut TestAppContext) {
    let (handle, closed, _) = welcome_host(WelcomeStep::Storage, cx);
    let welcome = welcome_of(handle, cx);
    welcome.update(cx, |view, cx| {
        view.limit.update(cx, |input, cx| input.set_text("0", cx));
        view.finish_welcome(WelcomeState::Completed, cx);
        assert!(view.errors.contains_key("Cache limit"));
        assert_eq!(view.settings.welcome, WelcomeState::Pending);
    });
    assert!(closed.borrow().is_empty());
    welcome.update(cx, |view, cx| {
        view.finish_welcome(WelcomeState::Skipped, cx)
    });
    assert_eq!(*closed.borrow(), [WelcomeState::Skipped]);
    welcome.read_with(cx, |view, _| {
        assert_eq!(view.settings.welcome, WelcomeState::Skipped);
        assert_eq!(
            view.settings.media_limit_bytes,
            Settings::default().media_limit_bytes
        );
    });
}

#[gpui::test]
fn welcome_escape_skips_and_tab_stays_in_the_sheet(cx: &mut TestAppContext) {
    let (handle, closed, host_actions) = welcome_host(WelcomeStep::Debrid, cx);
    for _ in 0..4 {
        key(handle, "tab", cx);
    }
    assert!(closed.borrow().is_empty());
    key(handle, "escape", cx);
    assert_eq!(*closed.borrow(), [WelcomeState::Skipped]);
    assert_eq!(
        *host_actions.borrow(),
        0,
        "host Tab/Esc bindings were outranked"
    );
}

#[gpui::test]
fn welcome_step_change_drops_a_half_typed_secret(cx: &mut TestAppContext) {
    let (handle, _, _) = welcome_host(WelcomeStep::Metadata, cx);
    let welcome = welcome_of(handle, cx);
    welcome.update(cx, |view, cx| {
        view.open_connect(Service::Tmdb, None, cx);
        view.secret
            .update(cx, |input, cx| input.set_text("fixture-only-value", cx));
        view.welcome_go(WelcomeStep::Debrid, cx);
        assert!(view.connect.is_none());
        assert_eq!(view.secret.read(cx).text(), "");
        assert_eq!(view.service_state(Service::Tmdb, cx), ServiceState::Missing);
    });
}

#[gpui::test]
fn welcome_rows_are_the_services_rows(cx: &mut TestAppContext) {
    let (handle, _, _) = welcome_host(WelcomeStep::Debrid, cx);
    let welcome = welcome_of(handle, cx);
    welcome.update(cx, |view, cx| {
        // Same connect flow as Settings › Services.
        view.open_connect(Service::AllDebrid, None, cx);
        view.secret
            .update(cx, |input, cx| input.set_text("fixture-token", cx));
        view.submit_connect(false, cx);
    });
    cx.run_until_parked();
    welcome.update(cx, |view, cx| {
        assert!(view.connect.is_none());
        assert_eq!(
            view.service_state(Service::AllDebrid, cx),
            ServiceState::NotChecked
        );
        view.fixture_services(FixtureServices::Keyring, cx);
        assert_eq!(
            view.service_state(Service::RealDebrid, cx),
            ServiceState::Unavailable
        );
    });
    cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
        .unwrap();
}

/// A remote has arrows only: right enters a page of static rows, the arrows
/// scroll it, left returns to the sections.
#[gpui::test]
fn tv_remote_scrolls_a_static_page_and_returns(cx: &mut TestAppContext) {
    let handle = fixture_window(Section::Shortcuts, cx);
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
            assert_eq!(view.section, Section::Shortcuts);
        })
        .unwrap();
    visual.simulate_keystrokes("left");
    handle
        .update(&mut visual, |view, window, _| {
            assert!(view.sidebar.is_focused(window));
        })
        .unwrap();
}
