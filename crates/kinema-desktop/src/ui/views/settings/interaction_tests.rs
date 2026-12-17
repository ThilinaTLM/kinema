#![allow(clippy::unwrap_used)]
use super::*;
use ::core::prelude::v1::test;

#[gpui::test]
fn secret_is_cleared_on_submission_and_backpressure(cx: &mut TestAppContext) {
    cx.update(theme::init);
    let handle = cx.add_window(|window, cx| {
        let coordinator = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
        SettingsWindow::fixture(coordinator, Section::Services, window, cx)
    });
    handle
        .update(cx, |view, _, cx| {
            view.editing = Some(Account::Tmdb);
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-only-value", cx));
            view.submit_secret(cx);
            assert_eq!(view.secret.read(cx).text(), "");
            assert!(view.editing.is_none());
            assert_eq!(view.status.get(&Account::Tmdb), Some(&AccountStatus::Saved));
            // The workerless coordinator rejects this command, yet text must
            // already be gone. A retry requires re-entering the token.
            view.fixture = false;
            view.editing = Some(Account::RealDebrid);
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-only-value", cx));
            view.submit_secret(cx);
            assert_eq!(view.secret.read(cx).text(), "");
            assert!(view.errors.contains_key(Account::RealDebrid.label()));
        })
        .unwrap();
}

#[gpui::test]
fn stale_credential_results_are_ignored(cx: &mut TestAppContext) {
    cx.update(theme::init);
    let handle = cx.add_window(|window, cx| {
        let coordinator = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
        SettingsWindow::fixture(coordinator, Section::Services, window, cx)
    });
    handle
        .update(cx, |view, _, cx| {
            for generation in [10, 11] {
                view.pending.insert(
                    generation,
                    Pending::Credential(Account::Tmdb, CredentialOperation::Test),
                );
            }
            view.latest_account.insert(Account::Tmdb, 11);
            view.outcome(
                &crate::app::AppEvent {
                    generation: 10,
                    outcome: AppOutcome::Failed {
                        message: crate::tmdb::TmdbError::RejectedCredential.to_string(),
                    },
                },
                cx,
            );
            assert_eq!(view.status.get(&Account::Tmdb), Some(&AccountStatus::Saved));
            view.outcome(
                &crate::app::AppEvent {
                    generation: 11,
                    outcome: AppOutcome::CredentialChecked {
                        target: crate::app::CredentialTarget::Tmdb,
                        generation: 0,
                        result: Ok(Default::default()),
                    },
                },
                cx,
            );
            assert_eq!(
                view.status.get(&Account::Tmdb),
                Some(&AccountStatus::Verified)
            );
        })
        .unwrap();
}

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
        theme::apply_preferences(ThemeChoice::Light, MotionChoice::Always, cx);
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

fn os_event(generation: u64, outcome: AppOutcome) -> crate::app::AppEvent {
    crate::app::AppEvent {
        generation,
        outcome,
    }
}
fn os_failed(error: impl ToString) -> AppOutcome {
    AppOutcome::Failed {
        message: error.to_string(),
    }
}

#[gpui::test]
fn opensubtitles_test_results_set_each_rows_status(cx: &mut TestAppContext) {
    use crate::app::{
        CredentialFailure as F, CredentialTarget as T, OpenSubtitlesAllowance, VerifiedAccount,
    };
    use crate::credentials::CredentialError;
    cx.update(theme::init);
    let handle = cx.add_window(|window, cx| {
        let coordinator = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
        SettingsWindow::fixture(coordinator, Section::Services, window, cx)
    });
    handle
        .update(cx, |view, _, cx| {
            let key = Account::OpenSubtitlesKey;
            let login = Account::OpenSubtitlesLogin;
            let mut generation = 100;
            let mut run = |view: &mut SettingsWindow,
                           account,
                           operation,
                           outcome: AppOutcome,
                           cx: &mut Context<SettingsWindow>| {
                generation += 1;
                view.pending
                    .insert(generation, Pending::Credential(account, operation));
                view.latest_account.insert(account, generation);
                view.outcome(&os_event(generation, outcome), cx);
                assert!(!view.latest_account.contains_key(&account));
            };
            let checked = |target, allowance| AppOutcome::CredentialChecked {
                target,
                generation: 0,
                result: Ok(VerifiedAccount {
                    allowance,
                    ..Default::default()
                }),
            };
            let os_failed = |failure| AppOutcome::CredentialChecked {
                target: T::OpenSubtitlesKey,
                generation: 0,
                result: Err(failure),
            };
            view.status.insert(key, AccountStatus::Saved);
            view.status.insert(login, AccountStatus::Saved);

            run(
                view,
                key,
                CredentialOperation::Test,
                checked(T::OpenSubtitlesKey, None),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::Verified);
            assert!(view.os_note.is_none());

            let allowance = OpenSubtitlesAllowance {
                remaining: Some(17),
                allowed: Some(20),
            };
            run(
                view,
                login,
                CredentialOperation::Test,
                checked(T::OpenSubtitlesLogin, Some(allowance)),
                cx,
            );
            assert_eq!(view.status[&login], AccountStatus::Verified);
            assert_eq!(
                view.os_note.as_deref(),
                Some("Signed in. 17 of 20 downloads left today.")
            );

            // Each failure keeps its own meaning.
            run(
                view,
                key,
                CredentialOperation::Test,
                os_failed(F::Rejected(T::OpenSubtitlesKey)),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::Rejected);
            run(
                view,
                login,
                CredentialOperation::Test,
                os_failed(F::Rejected(T::OpenSubtitlesLogin)),
                cx,
            );
            assert_eq!(view.status[&login], AccountStatus::Rejected);
            assert!(view.os_note.is_none());
            run(
                view,
                key,
                CredentialOperation::Test,
                os_failed(F::Other),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::ServiceFailure);
            run(
                view,
                key,
                CredentialOperation::Test,
                os_failed(F::Unreachable),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::ServiceFailure);
            run(
                view,
                key,
                CredentialOperation::Test,
                os_failed(F::Missing),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::Missing);
            run(
                view,
                key,
                CredentialOperation::Test,
                os_failed(F::Storage(CredentialError::Unavailable)),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::Unavailable);
            assert!(view.errors.contains_key(key.label()));

            // A bad key found while testing the login marks the key, not the login.
            view.status.insert(key, AccountStatus::Saved);
            run(
                view,
                login,
                CredentialOperation::Test,
                os_failed(F::Rejected(T::OpenSubtitlesKey)),
                cx,
            );
            assert_eq!(view.status[&key], AccountStatus::Rejected);
            assert_eq!(view.status[&login], AccountStatus::Saved);
        })
        .unwrap();
}

#[gpui::test]
fn opensubtitles_save_remove_and_load_results_follow_stored_parts(cx: &mut TestAppContext) {
    use crate::credentials::{CredentialError, OpenSubtitlesStatus};
    cx.update(theme::init);
    let handle = cx.add_window(|window, cx| {
        let coordinator = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
        SettingsWindow::fixture(coordinator, Section::Services, window, cx)
    });
    handle
        .update(cx, |view, _, cx| {
            let key = Account::OpenSubtitlesKey;
            let login = Account::OpenSubtitlesLogin;
            let stored = |api_key, login| AppOutcome::OpenSubtitles {
                status: OpenSubtitlesStatus { api_key, login },
            };
            for (account, operation, outcome, expected) in [
                (
                    login,
                    CredentialOperation::Save,
                    stored(true, true),
                    AccountStatus::Saved,
                ),
                (
                    key,
                    CredentialOperation::Remove,
                    stored(false, true),
                    AccountStatus::Missing,
                ),
                (
                    login,
                    CredentialOperation::Remove,
                    stored(false, false),
                    AccountStatus::Missing,
                ),
                (
                    key,
                    CredentialOperation::Save,
                    os_failed(CredentialError::AccessDenied),
                    AccountStatus::Unavailable,
                ),
            ] {
                view.pending
                    .insert(7, Pending::Credential(account, operation));
                view.latest_account.insert(account, 7);
                view.outcome(&os_event(7, outcome), cx);
                assert_eq!(view.status[&account], expected);
            }
            // Load sets both rows, but never overwrites a row with an operation in flight.
            view.latest_account.insert(login, 9);
            view.pending.insert(8, Pending::OpenSubtitlesLoad);
            view.outcome(&os_event(8, stored(true, true)), cx);
            assert_eq!(view.status[&key], AccountStatus::Saved);
            assert_eq!(view.status[&login], AccountStatus::Missing);
            view.latest_account.clear();
            view.pending.insert(10, Pending::OpenSubtitlesLoad);
            view.outcome(&os_event(10, os_failed(CredentialError::Unavailable)), cx);
            for account in Account::OPENSUBTITLES {
                assert_eq!(view.status[&account], AccountStatus::Unavailable);
            }
        })
        .unwrap();
}

#[gpui::test]
fn opensubtitles_login_entry_needs_both_fields_and_clears_them(cx: &mut TestAppContext) {
    cx.update(theme::init);
    let handle = cx.add_window(|window, cx| {
        let coordinator = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
        SettingsWindow::fixture(coordinator, Section::Services, window, cx)
    });
    handle
        .update(cx, |view, _, cx| {
            let login = Account::OpenSubtitlesLogin;
            view.editing = Some(login);
            view.secret_user
                .update(cx, |input, cx| input.set_text("someone", cx));
            view.submit_secret(cx);
            assert!(view.errors.contains_key(login.label()), "password missing");
            assert_eq!(view.secret_user.read(cx).text(), "");
            assert_eq!(view.status[&login], AccountStatus::Missing);

            view.errors.clear();
            view.editing = Some(login);
            view.secret_user
                .update(cx, |input, cx| input.set_text("someone", cx));
            view.secret
                .update(cx, |input, cx| input.set_text("fixture-password", cx));
            view.submit_secret(cx);
            assert!(view.errors.is_empty());
            assert_eq!(view.secret.read(cx).text(), "");
            assert_eq!(view.secret_user.read(cx).text(), "");
            assert_eq!(view.status[&login], AccountStatus::Saved);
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
        view.editing = Some(Account::Tmdb);
        view.secret
            .update(cx, |input, cx| input.set_text("fixture-only-value", cx));
        view.welcome_go(WelcomeStep::Debrid, cx);
        assert!(view.editing.is_none());
        assert_eq!(view.secret.read(cx).text(), "");
        assert_eq!(
            view.status.get(&Account::Tmdb),
            Some(&AccountStatus::Missing)
        );
    });
}

#[gpui::test]
fn keyring_unavailable_shows_the_settings_guidance_on_welcome_rows(cx: &mut TestAppContext) {
    let (handle, _, _) = welcome_host(WelcomeStep::Debrid, cx);
    let welcome = welcome_of(handle, cx);
    welcome.update(cx, |view, _| {
        view.fixture_keyring_unavailable();
        let guidance = view
            .unavailable_guidance(Account::RealDebrid, AccountStatus::Unavailable)
            .unwrap();
        assert!(guidance.starts_with("Secure credential storage is unavailable"));
        assert!(guidance.contains("OS keyring"));
        // A field error already explains it; the row does not repeat it.
        view.errors
            .insert(Account::RealDebrid.label(), "fixture error".into());
        assert!(
            view.unavailable_guidance(Account::RealDebrid, AccountStatus::Unavailable)
                .is_none()
        );
        assert!(
            view.unavailable_guidance(Account::Tmdb, AccountStatus::Missing)
                .is_none()
        );
    });
}
