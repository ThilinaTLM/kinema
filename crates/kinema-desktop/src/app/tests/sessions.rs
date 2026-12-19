//! Offline replay, dismissal, and lease-failure integration tests.
use super::*;

#[test]
fn replay_reuses_lease_and_released_sessions_cannot_replay_or_reveal()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("film ; literal.mkv");
    std::fs::write(&file, b"fixture")?;
    let trace = Arc::new(PlaybackTrace::default());
    let worker = composed_worker(root.path(), String::new(), trace.clone(), false, false)?;
    let AppOutcome::PlaybackStarted { session, .. } =
        command_result(&worker, 1, AppAction::PlayLocal { path: file })?
    else {
        return Err("local launch failed".into());
    };
    assert!(matches!(
        command_result(
            &worker,
            2,
            AppAction::ReplaySession {
                session_id: session.id.clone()
            }
        )?,
        AppOutcome::SessionRelaunched { .. }
    ));
    let urls = trace
        .launched
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    assert_eq!(urls, vec![session.url.clone(), session.url]);
    command_result(&worker, 3, AppAction::ReleaseSession(session.id.clone()))?;
    assert!(matches!(
        command_result(
            &worker,
            4,
            AppAction::ReplaySession {
                session_id: session.id.clone()
            }
        )?,
        AppOutcome::Failed { .. }
    ));
    assert!(matches!(
        command_result(
            &worker,
            5,
            AppAction::RevealSession {
                session_id: session.id
            }
        )?,
        AppOutcome::Failed { .. }
    ));
    assert_eq!(
        trace
            .launched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len(),
        2
    );
    Ok(())
}
#[test]
fn dismissed_completed_preparation_is_not_launchable() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let trace = Arc::new(PlaybackTrace::default());
    let worker = composed_worker(root.path(), String::new(), trace.clone(), false, false)?;
    assert!(matches!(
        command_result(
            &worker,
            1,
            AppAction::Prepare {
                target: episode(1)?,
                candidate: fixture_candidate()?
            }
        )?,
        AppOutcome::Prepared { .. }
    ));
    assert!(worker.cancel_request(1));
    assert!(matches!(
        command_result(
            &worker,
            2,
            AppAction::PlayFile {
                preparation: 1,
                file_id: "episode-1".into(),
                keep: false
            }
        )?,
        AppOutcome::Failed { .. }
    ));
    assert!(
        trace
            .launched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    );
    Ok(())
}
#[test]
fn dismissal_cancels_only_the_matching_queued_generation() {
    let worker = unstarted_worker();
    assert!(worker.submit(AppCommand {
        generation: 1,
        action: AppAction::PlayLocal {
            path: "first".into()
        }
    }));
    assert!(worker.submit(AppCommand {
        generation: 2,
        action: AppAction::LoadSettings
    }));
    assert!(worker.cancel_request(1));
    let mail = worker
        .shared
        .mailbox
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    assert!(mail.requests[0].cancel.load(Ordering::Acquire));
    assert!(!mail.requests[1].cancel.load(Ordering::Acquire));
}
#[test]
fn replay_launch_failure_does_not_release_or_duplicate_existing_session()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("fixture.mkv");
    std::fs::write(&file, b"fixture")?;
    let fail = Arc::new(AtomicBool::new(false));
    let launch_fail = fail.clone();
    let mut app = Application {
        paths: Some(AppPaths {
            config: root.path().into(),
            data: root.path().into(),
            cache: root.path().into(),
            logs: root.path().join("logs"),
        }),
        settings: Some(Settings {
            player: player::PlayerChoice::Mpv,
            ..Settings::default()
        }),
        io: PlaybackIo {
            launch: Box::new(move |_, _| {
                if launch_fail.load(Ordering::Acquire) {
                    Err(player::PlayerError::SpawnFailed)
                } else {
                    Ok(None)
                }
            }),
            ..PlaybackIo::default()
        },
        ..Application::default()
    };
    let AppOutcome::PlaybackStarted { session, .. } = app.execute(
        AppCommand {
            generation: 1,
            action: AppAction::PlayLocal { path: file },
        },
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )?
    else {
        return Err("fixture launch failed".into());
    };
    fail.store(true, Ordering::Release);
    assert!(
        app.execute(
            AppCommand {
                generation: 2,
                action: AppAction::ReplaySession {
                    session_id: session.id.clone()
                }
            },
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false))
        )
        .is_err()
    );
    assert_eq!(app.sessions.len(), 1);
    assert_eq!(app.media()?.session_updates().len(), 1);
    assert_eq!(app.media()?.session(&session.id)?.url, session.url);
    Ok(())
}

#[test]
fn unknown_replay_and_reveal_fail_before_initializing_any_services() {
    let mut app = Application::default();
    for action in [
        AppAction::ReplaySession {
            session_id: "unknown".into(),
        },
        AppAction::RevealSession {
            session_id: "unknown".into(),
        },
    ] {
        assert!(
            app.execute(
                AppCommand {
                    generation: 1,
                    action
                },
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false))
            )
            .is_err()
        );
        assert!(app.media.is_none());
        assert!(app.paths.is_none());
        assert!(app.settings.is_none());
    }
}

#[test]
fn matching_active_generation_is_canceled_without_stopping_worker() {
    let worker = unstarted_worker();
    let active = Arc::new(AtomicBool::new(false));
    {
        let mut mail = worker
            .shared
            .mailbox
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        mail.active_generation = Some(7);
        mail.active = Some(active.clone());
    }
    assert!(worker.cancel_request(7));
    assert!(active.load(Ordering::Acquire));
    assert!(!worker.is_stopped());
}

#[test]
fn unknown_cancellations_do_not_allocate_unbounded_control_work() {
    let worker = unstarted_worker();
    for generation in 1..1000 {
        assert!(!worker.cancel_request(generation));
    }
    let mail = worker
        .shared
        .mailbox
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    assert!(mail.discarded_preparations.is_empty());
}

#[test]
fn replay_preserves_original_player_across_preference_changes()
-> Result<(), Box<dyn std::error::Error>> {
    for original in [
        player::PlayerChoice::Embedded,
        player::PlayerChoice::Mpv,
        player::PlayerChoice::Vlc,
    ] {
        let root = tempfile::tempdir()?;
        let file = root.path().join("fixture.mkv");
        std::fs::write(&file, b"fixture")?;
        let launches = Arc::new(std::sync::Mutex::new(Vec::new()));
        let recorded = launches.clone();
        let mut app = Application {
            paths: Some(AppPaths {
                config: root.path().into(),
                data: root.path().into(),
                cache: root.path().into(),
                logs: root.path().join("logs"),
            }),
            settings: Some(Settings {
                player: original.clone(),
                ..Settings::default()
            }),
            io: PlaybackIo {
                launch: Box::new(move |choice, _| {
                    recorded
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(choice.clone());
                    Ok(None)
                }),
                ..PlaybackIo::default()
            },
            ..Application::default()
        };
        let execute = |app: &mut Application, generation, action| {
            app.execute(
                AppCommand { generation, action },
                Arc::new(AtomicBool::new(false)),
                Arc::new(AtomicBool::new(false)),
            )
        };
        let initial = execute(&mut app, 1, AppAction::PlayLocal { path: file })?;
        let embedded = original.is_managed();
        let session = match initial {
            AppOutcome::EmbeddedPlaybackStarted {
                session,
                file_name,
                mode,
                hash_windows,
            } if embedded => {
                assert!(
                    hash_windows.is_some(),
                    "embedded start carries the hash lookup"
                );
                assert_eq!(mode, original);
                assert_eq!(file_name, "fixture.mkv");
                session
            }
            AppOutcome::PlaybackStarted { session, .. } if !embedded => session,
            _ => return Err("wrong initial launch backend".into()),
        };
        assert_eq!(app.sessions.len(), 1);
        assert_eq!(app.sessions[0].player, original);
        // Simulate an accepted preference save without involving disk I/O.
        app.settings.as_mut().ok_or("settings missing")?.player = if embedded {
            player::PlayerChoice::Vlc
        } else {
            player::PlayerChoice::Embedded
        };
        let replay = execute(
            &mut app,
            2,
            AppAction::ReplaySession {
                session_id: session.id.clone(),
            },
        )?;
        if embedded {
            let AppOutcome::EmbeddedPlaybackStarted {
                session: replay,
                file_name,
                mode,
                ..
            } = replay
            else {
                return Err("embedded replay changed backend".into());
            };
            assert_eq!(mode, original);
            assert_eq!(replay.id, session.id);
            assert_eq!(replay.url, session.url);
            assert_eq!(file_name, "fixture.mkv");
            assert!(
                launches
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_empty()
            );
            assert!(app.children.is_empty());
        } else {
            assert!(matches!(replay, AppOutcome::SessionRelaunched { .. }));
            assert_eq!(
                *launches.lock().unwrap_or_else(|e| e.into_inner()),
                vec![original.clone(), original]
            );
        }
        assert_eq!(app.sessions.len(), 1);
        execute(&mut app, 3, AppAction::ReleaseSession(session.id.clone()))?;
        assert!(app.sessions.is_empty());
        assert!(app.media()?.session(&session.id).is_err());
    }
    Ok(())
}

/// An app whose launcher answers per player choice and records each attempt.
fn handoff_app(
    root: &std::path::Path,
    configured: player::PlayerChoice,
    answer: fn(&player::PlayerChoice) -> Result<(), player::PlayerError>,
) -> (
    Application,
    Arc<std::sync::Mutex<Vec<player::PlayerChoice>>>,
) {
    let launches = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = launches.clone();
    let app = Application {
        paths: Some(AppPaths {
            config: root.into(),
            data: root.into(),
            cache: root.into(),
            logs: root.join("logs"),
        }),
        settings: Some(Settings {
            player: configured,
            ..Settings::default()
        }),
        io: PlaybackIo {
            launch: Box::new(move |choice, _| {
                recorded
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(choice.clone());
                answer(choice).map(|()| None)
            }),
            ..PlaybackIo::default()
        },
        ..Application::default()
    };
    (app, launches)
}

fn run(app: &mut Application, generation: u64, action: AppAction) -> Result<AppOutcome, String> {
    app.execute(
        AppCommand { generation, action },
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    )
}

fn embedded_session(
    app: &mut Application,
    root: &std::path::Path,
) -> Result<PlaybackSession, Box<dyn std::error::Error>> {
    let file = root.join("hdr film.mkv");
    std::fs::write(&file, b"fixture")?;
    match run(app, 1, AppAction::PlayLocal { path: file })? {
        AppOutcome::EmbeddedPlaybackStarted { session, .. } => Ok(session),
        _ => Err("expected an embedded start".into()),
    }
}

#[test]
fn handoff_starts_the_next_available_player_on_a_new_lease()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let (mut app, launches) =
        handoff_app(root.path(), player::PlayerChoice::Embedded, |c| match c {
            player::PlayerChoice::Mpv => Err(player::PlayerError::NotFound),
            _ => Ok(()),
        });
    let embedded = embedded_session(&mut app, root.path())?;
    let AppOutcome::ExternalHandoff {
        from,
        session,
        file_name,
    } = run(
        &mut app,
        2,
        AppAction::OpenExternally {
            session_id: embedded.id.clone(),
        },
    )?
    else {
        return Err("expected a handoff".into());
    };
    assert_eq!(from, embedded.id);
    assert_ne!(
        session.id, embedded.id,
        "a lease never moves between players"
    );
    assert_eq!(file_name, "hdr film.mkv");
    assert_eq!(
        *launches.lock().unwrap_or_else(|e| e.into_inner()),
        vec![player::PlayerChoice::Mpv, player::PlayerChoice::Vlc]
    );
    // Both leases are live; the window releases its own.
    assert_eq!(app.media()?.session_updates().len(), 2);
    assert!(
        app.sessions
            .iter()
            .any(|r| r.id == embedded.id && r.player.is_managed())
    );
    assert!(
        app.sessions
            .iter()
            .any(|r| r.id == session.id && r.player == player::PlayerChoice::Vlc)
    );
    run(&mut app, 3, AppAction::ReleaseSession(embedded.id))?;
    assert_eq!(app.media()?.session(&session.id)?.url, session.url);
    // The external lease is external: it cannot be handed off again.
    assert!(
        run(
            &mut app,
            4,
            AppAction::OpenExternally {
                session_id: session.id
            }
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn handoff_without_a_player_says_so_and_keeps_only_the_window_lease()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let (mut app, launches) = handoff_app(root.path(), player::PlayerChoice::Embedded, |_| {
        Err(player::PlayerError::NotFound)
    });
    let embedded = embedded_session(&mut app, root.path())?;
    let outcome = run(
        &mut app,
        2,
        AppAction::OpenExternally {
            session_id: embedded.id.clone(),
        },
    )?;
    assert!(matches!(
        outcome,
        AppOutcome::ExternalHandoffFailed { ref from, error: kinema_core::external_handoff::HandoffError::NoPlayer }
            if *from == embedded.id
    ));
    assert_eq!(launches.lock().unwrap_or_else(|e| e.into_inner()).len(), 2);
    assert_eq!(app.sessions.len(), 1);
    let updates = app.media()?.session_updates();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, embedded.id);
    Ok(())
}

#[test]
fn handoff_uses_only_the_configured_player_and_stops_on_spawn_failure()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    // Configured external, while this lease was started embedded earlier.
    let (mut app, launches) = handoff_app(root.path(), player::PlayerChoice::Embedded, |_| {
        Err(player::PlayerError::SpawnFailed)
    });
    let embedded = embedded_session(&mut app, root.path())?;
    app.settings.as_mut().ok_or("settings")?.player = player::PlayerChoice::Mpv;
    let outcome = run(
        &mut app,
        2,
        AppAction::OpenExternally {
            session_id: embedded.id.clone(),
        },
    )?;
    assert!(matches!(
        outcome,
        AppOutcome::ExternalHandoffFailed {
            error: kinema_core::external_handoff::HandoffError::Failed,
            ..
        }
    ));
    assert_eq!(
        *launches.lock().unwrap_or_else(|e| e.into_inner()),
        vec![player::PlayerChoice::Mpv]
    );
    assert_eq!(app.media()?.session_updates().len(), 1);
    Ok(())
}

#[test]
fn handoff_of_an_unknown_session_fails_without_launching() {
    let root = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let (mut app, launches) = handoff_app(root.path(), player::PlayerChoice::Mpv, |_| Ok(()));
    assert!(
        run(
            &mut app,
            1,
            AppAction::OpenExternally {
                session_id: "unknown".into()
            }
        )
        .is_err()
    );
    assert!(
        launches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    );
}

#[test]
fn canceled_handoff_after_share_releases_the_new_lease_and_launches_nothing()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let (mut app, launches) = handoff_app(root.path(), player::PlayerChoice::Embedded, |_| Ok(()));
    let embedded = embedded_session(&mut app, root.path())?;
    let shared = app.media()?.share(&embedded.id)?;
    let cancel = AtomicBool::new(true);
    let result = app.launch_shared(
        embedded.id.clone(),
        shared.clone(),
        "hdr film.mkv".into(),
        false,
        player::handoff_choices(&player::PlayerChoice::Embedded),
        &cancel,
    );
    assert_eq!(result.err().as_deref(), Some("Operation canceled"));
    assert!(
        launches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    );
    assert_eq!(app.sessions.len(), 1, "no session is recorded");
    assert_eq!(
        app.media()?.session(&shared.id).err(),
        Some(MediaError::Canceled)
    );
    assert_eq!(app.media()?.session(&embedded.id)?.url, embedded.url);
    Ok(())
}

#[test]
fn cancel_between_launch_attempts_stops_before_the_next_player()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let launches = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = launches.clone();
    let (mut app, _) = handoff_app(root.path(), player::PlayerChoice::Embedded, |_| Ok(()));
    app.io.launch = Box::new(move |choice, _| {
        recorded
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(choice.clone());
        // The user cancels while mpv is being looked up; mpv is missing.
        flag.store(true, Ordering::Release);
        Err(player::PlayerError::NotFound)
    });
    let embedded = embedded_session(&mut app, root.path())?;
    let result = app.execute(
        AppCommand {
            generation: 2,
            action: AppAction::OpenExternally {
                session_id: embedded.id.clone(),
            },
        },
        cancel,
        Arc::new(AtomicBool::new(false)),
    );
    assert!(result.is_err());
    assert_eq!(
        *launches.lock().unwrap_or_else(|e| e.into_inner()),
        vec![player::PlayerChoice::Mpv],
        "VLC is never tried after the cancel"
    );
    assert_eq!(app.sessions.len(), 1);
    let updates = app.media()?.session_updates();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].id, embedded.id);
    Ok(())
}

#[test]
fn handoff_at_the_session_cap_reports_busy_and_launches_nothing()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let (mut app, launches) = handoff_app(root.path(), player::PlayerChoice::Mpv, |_| Ok(()));
    app.settings.as_mut().ok_or("settings")?.player = player::PlayerChoice::Embedded;
    let embedded = embedded_session(&mut app, root.path())?;
    app.settings.as_mut().ok_or("settings")?.player = player::PlayerChoice::Mpv;
    let file = root.path().join("filler.mkv");
    std::fs::write(&file, b"fixture")?;
    let mut fillers = 0;
    while app.media()?.register_local(&file).is_ok() {
        fillers += 1;
        assert!(fillers < 1000, "the media service has a session cap");
    }
    let count = app.media()?.session_updates().len();
    let outcome = run(
        &mut app,
        2,
        AppAction::OpenExternally {
            session_id: embedded.id.clone(),
        },
    )?;
    assert!(matches!(
        outcome,
        AppOutcome::ExternalHandoffFailed {
            error: kinema_core::external_handoff::HandoffError::Busy,
            ..
        }
    ));
    assert!(
        launches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    );
    assert_eq!(app.media()?.session_updates().len(), count);
    Ok(())
}

#[test]
fn handoff_of_a_released_window_lease_reports_ended() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let (mut app, launches) = handoff_app(root.path(), player::PlayerChoice::Embedded, |_| Ok(()));
    let embedded = embedded_session(&mut app, root.path())?;
    // The lease is gone from the media service while the record still exists.
    app.media()?.release(&embedded.id)?;
    let outcome = run(
        &mut app,
        2,
        AppAction::OpenExternally {
            session_id: embedded.id,
        },
    )?;
    assert!(matches!(
        outcome,
        AppOutcome::ExternalHandoffFailed {
            error: kinema_core::external_handoff::HandoffError::Ended,
            ..
        }
    ));
    assert!(
        launches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    );
    Ok(())
}

#[test]
fn share_errors_map_to_what_the_panel_can_act_on() {
    use kinema_core::external_handoff::HandoffError;
    assert_eq!(share_error(&MediaError::Busy), HandoffError::Busy);
    assert_eq!(share_error(&MediaError::Canceled), HandoffError::Ended);
    for error in [
        MediaError::Storage,
        MediaError::CacheFull,
        MediaError::Upstream,
    ] {
        assert_eq!(share_error(&error), HandoffError::Failed);
    }
}
