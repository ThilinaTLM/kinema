//! Verify-before-save, saved-credential checks and their failure paths.
use super::*;
use crate::{
    credentials::{GENERATION_TEST_LOCK, credential_generation},
    providers::{AccountInfo, opensubtitles::OpenSubtitlesClient},
    tmdb::TmdbError,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;
const RD: CredentialTarget = CredentialTarget::Debrid(DebridKind::RealDebrid);
const AD: CredentialTarget = CredentialTarget::Debrid(DebridKind::AllDebrid);

fn secret(value: &str) -> SecretString {
    SecretString::new(value.into())
}
fn pasted(target: CredentialTarget, value: &str) -> CredentialSecret {
    match target {
        CredentialTarget::Debrid(provider) => CredentialSecret::Debrid {
            provider,
            token: secret(value),
        },
        CredentialTarget::Tmdb => CredentialSecret::Tmdb(secret(value)),
        CredentialTarget::OpenSubtitlesKey => CredentialSecret::OpenSubtitlesKey(secret(value)),
        CredentialTarget::OpenSubtitlesLogin => CredentialSecret::OpenSubtitlesLogin {
            username: secret("alice"),
            password: secret(value),
        },
    }
}
fn debrid_answers(app: &mut Application, answer: Result<AccountInfo, DebridError>) {
    app.io.client = Box::new(move |_, _| Ok(Arc::new(AccountFixture(answer.clone()))));
}
fn opensubtitles_at(app: &mut Application, base: reqwest::Url) {
    app.credential_io.opensubtitles =
        Box::new(move |_| OpenSubtitlesClient::for_test(base.clone(), base.clone()));
}
fn save(app: &mut Application, secret: CredentialSecret, verify: bool) -> AppOutcome {
    app.save_credential(secret, verify, &AtomicBool::new(false))
}
fn stored(app: &Application, target: CredentialTarget) -> bool {
    app.credential_io.vault.read(target).is_ok()
}
fn failure(outcome: &AppOutcome) -> Option<CredentialFailure> {
    match outcome {
        AppOutcome::CredentialFailed { failure, .. }
        | AppOutcome::CredentialChecked {
            result: Err(failure),
            ..
        } => Some(*failure),
        _ => None,
    }
}

#[test]
fn a_rejected_key_is_never_stored() -> TestResult {
    let mut app = credential_app(None);
    for target in [RD, AD] {
        debrid_answers(&mut app, Err(DebridError::CredentialRejected));
        let outcome = save(&mut app, pasted(target, "refused-token"), true);
        assert_eq!(failure(&outcome), Some(CredentialFailure::Rejected(target)));
        assert!(!stored(&app, target));
    }
    app.credential_io.tmdb = Box::new(|_| Err(TmdbError::RejectedCredential));
    let outcome = save(&mut app, pasted(CredentialTarget::Tmdb, "refused"), true);
    assert_eq!(
        failure(&outcome),
        Some(CredentialFailure::Rejected(CredentialTarget::Tmdb))
    );
    assert!(!stored(&app, CredentialTarget::Tmdb));

    let (url, server) = serve_replies(vec![(401, "{}")])?;
    opensubtitles_at(&mut app, url);
    let key = CredentialTarget::OpenSubtitlesKey;
    let outcome = save(&mut app, pasted(key, "refused-key"), true);
    assert_eq!(failure(&outcome), Some(CredentialFailure::Rejected(key)));
    assert!(!stored(&app, key));
    let seen = server.join().map_err(|_| "server panicked")?;
    assert!(seen[0].starts_with("GET /api/v1/subtitles?"));

    // The login is checked with the saved key; a refused login stores nothing.
    app.credential_io
        .vault
        .store(pasted(key, "saved-key"))
        .map_err(|e| e.to_string())?;
    let (url, server) = serve_replies(vec![(401, "{}")])?;
    opensubtitles_at(&mut app, url);
    let login = CredentialTarget::OpenSubtitlesLogin;
    let outcome = save(&mut app, pasted(login, "wrong-password"), true);
    assert_eq!(failure(&outcome), Some(CredentialFailure::Rejected(login)));
    assert!(!stored(&app, login));
    let seen = server.join().map_err(|_| "server panicked")?;
    assert!(seen[0].starts_with("POST /api/v1/login"));
    Ok(())
}

#[test]
fn an_unreachable_service_stores_nothing() -> TestResult {
    let mut app = credential_app(None);
    for error in [
        DebridError::Transport,
        DebridError::Service,
        DebridError::RateLimited,
    ] {
        debrid_answers(&mut app, Err(error));
        let outcome = save(&mut app, pasted(RD, "token"), true);
        assert_eq!(failure(&outcome), Some(CredentialFailure::Unreachable));
        assert!(!stored(&app, RD));
    }
    // A garbled answer is neither a refusal nor proof.
    debrid_answers(&mut app, Err(DebridError::Malformed));
    assert_eq!(
        failure(&save(&mut app, pasted(RD, "token"), true)),
        Some(CredentialFailure::Other)
    );
    assert!(!stored(&app, RD));
    for error in [
        TmdbError::Network,
        TmdbError::HttpStatus,
        TmdbError::RateLimited,
    ] {
        app.credential_io.tmdb = Box::new(move |_| Err(error));
        let outcome = save(&mut app, pasted(CredentialTarget::Tmdb, "token"), true);
        assert_eq!(failure(&outcome), Some(CredentialFailure::Unreachable));
        assert!(!stored(&app, CredentialTarget::Tmdb));
    }
    for status in [500, 503, 429] {
        let (url, _server) = serve_replies(vec![(status, "{}")])?;
        opensubtitles_at(&mut app, url);
        let key = CredentialTarget::OpenSubtitlesKey;
        let outcome = save(&mut app, pasted(key, "key"), true);
        assert_eq!(
            failure(&outcome),
            Some(CredentialFailure::Unreachable),
            "{status}"
        );
        assert!(!stored(&app, key));
    }
    Ok(())
}

#[test]
fn an_accepted_key_is_stored_trimmed_with_its_account() -> TestResult {
    let _guard = GENERATION_TEST_LOCK.lock().map_err(|_| "generation lock")?;
    let mut app = credential_app(None);
    app.credential_io.generation = Box::new(credential_generation);
    let account = AccountInfo {
        username: Some("tlm".into()),
        premium_until: Some(1_900_000_000),
    };
    debrid_answers(&mut app, Ok(account.clone()));
    let before = credential_generation(AD);
    let outcome = save(&mut app, pasted(AD, "  pasted-token\n"), true);
    let AppOutcome::CredentialSaved {
        target,
        generation,
        account: Some(verified),
    } = outcome
    else {
        return Err("verified save failed".into());
    };
    assert_eq!(target, AD);
    assert_eq!(generation, credential_generation(AD));
    assert!(generation > before);
    assert_eq!(verified.account, account);
    let CredentialSecret::Debrid { token, .. } = app
        .credential_io
        .vault
        .read(AD)
        .map_err(|e| e.to_string())?
    else {
        return Err("wrong credential kind".into());
    };
    assert_eq!(token.expose(), "pasted-token");

    // A check of the saved token reports the same account at the same generation.
    let checked = app.check_credential(AD, &AtomicBool::new(false));
    let AppOutcome::CredentialChecked {
        generation: checked_at,
        result: Ok(verified),
        ..
    } = checked
    else {
        return Err("check failed".into());
    };
    assert_eq!(checked_at, generation);
    assert_eq!(verified.account, account);
    assert!(matches!(
        app.delete_credential(AD),
        AppOutcome::CredentialRemoved { generation: removed, .. } if removed > generation
    ));
    Ok(())
}

#[test]
fn save_without_checking_contacts_no_service() {
    // Every service seam of `credential_app` panics when called.
    let mut app = credential_app(None);
    app.credential_io
        .vault
        .store(pasted(CredentialTarget::OpenSubtitlesKey, "key"))
        .unwrap_or_else(|_| unreachable!());
    for target in CredentialTarget::ALL {
        let outcome = save(&mut app, pasted(target, "unchecked"), false);
        assert!(
            matches!(
                outcome,
                AppOutcome::CredentialSaved { target: saved, account: None, .. } if saved == target
            ),
            "{target:?}"
        );
        assert!(stored(&app, target));
    }
}

#[test]
fn a_blank_paste_is_refused_without_network_or_storage() {
    let mut app = credential_app(None);
    for verify in [true, false] {
        for target in CredentialTarget::ALL {
            let outcome = save(&mut app, pasted(target, " \n\t"), verify);
            let expected = if target == CredentialTarget::OpenSubtitlesLogin {
                // Passwords are kept exactly; only an empty one is blank.
                None
            } else {
                Some(CredentialFailure::Rejected(target))
            };
            if let Some(expected) = expected {
                assert_eq!(failure(&outcome), Some(expected), "{target:?}");
                assert!(!stored(&app, target));
            }
        }
        let login = CredentialSecret::OpenSubtitlesLogin {
            username: secret("  "),
            password: secret("pw"),
        };
        assert_eq!(
            failure(&save(&mut app, login, verify)),
            Some(CredentialFailure::Rejected(
                CredentialTarget::OpenSubtitlesLogin
            ))
        );
        let login = CredentialSecret::OpenSubtitlesLogin {
            username: secret("alice"),
            password: secret(""),
        };
        assert_eq!(
            failure(&save(&mut app, login, verify)),
            Some(CredentialFailure::Rejected(
                CredentialTarget::OpenSubtitlesLogin
            ))
        );
    }
}

#[test]
fn storage_failures_are_distinct_from_refusals_and_absence() {
    for category in [CredentialError::Unavailable, CredentialError::AccessDenied] {
        let storage = Some(CredentialFailure::Storage(category));
        let mut app = credential_app(Some(category));
        assert_eq!(failure(&save(&mut app, pasted(RD, "t"), false)), storage);
        // Verified first, then the write fails: still a storage failure.
        debrid_answers(&mut app, Ok(AccountInfo::default()));
        assert_eq!(failure(&save(&mut app, pasted(RD, "t"), true)), storage);
        // Checks and removals never reach the service without a readable key.
        debrid_answers(&mut app, Err(DebridError::CredentialRejected));
        for target in CredentialTarget::ALL {
            assert_eq!(
                failure(&app.check_credential(target, &AtomicBool::new(false))),
                storage
            );
            assert_eq!(failure(&app.delete_credential(target)), storage);
        }
        // The login needs the key: an unreadable store fails before any request.
        assert_eq!(
            failure(&save(
                &mut app,
                pasted(CredentialTarget::OpenSubtitlesLogin, "pw"),
                true
            )),
            storage
        );
    }
    // Nothing saved: a check is Missing (no request); a removal already holds.
    let mut app = credential_app(None);
    for target in CredentialTarget::ALL {
        assert_eq!(
            failure(&app.check_credential(target, &AtomicBool::new(false))),
            Some(CredentialFailure::Missing)
        );
        assert!(matches!(
            app.delete_credential(target),
            AppOutcome::CredentialRemoved { .. }
        ));
    }
    assert_eq!(
        failure(&save(
            &mut app,
            pasted(CredentialTarget::OpenSubtitlesLogin, "pw"),
            true
        )),
        Some(CredentialFailure::Missing),
        "a login cannot be checked without a saved key"
    );
}

#[test]
fn a_cancelled_save_or_check_stores_and_reports_nothing() {
    let mut app = credential_app(None);
    let cancel = Arc::new(AtomicBool::new(true));
    for verify in [true, false] {
        let outcome = app.save_credential(pasted(RD, "token"), verify, &cancel);
        assert_eq!(failure(&outcome), Some(CredentialFailure::Cancelled));
        assert!(!stored(&app, RD));
    }
    // Cancelled while the service answered: the accepted key is still not stored.
    let flag = Arc::new(AtomicBool::new(false));
    let raised = flag.clone();
    app.io.client = Box::new(move |_, _| {
        raised.store(true, Ordering::Release);
        Ok(Arc::new(AccountFixture(Ok(AccountInfo::default()))))
    });
    let outcome = app.save_credential(pasted(RD, "token"), true, &flag);
    assert_eq!(failure(&outcome), Some(CredentialFailure::Cancelled));
    assert!(!stored(&app, RD));
    app.credential_io
        .vault
        .store(pasted(RD, "token"))
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        failure(&app.check_credential(RD, &cancel)),
        Some(CredentialFailure::Cancelled)
    );
}

#[test]
fn checks_of_saved_credentials_keep_each_failure_meaning() {
    let mut app = credential_app(None);
    app.credential_io
        .vault
        .store(pasted(RD, "saved"))
        .unwrap_or_else(|_| unreachable!());
    for (error, expected) in [
        (
            DebridError::CredentialRejected,
            CredentialFailure::Rejected(RD),
        ),
        (DebridError::Transport, CredentialFailure::Unreachable),
        (DebridError::PendingTimeout, CredentialFailure::Unreachable),
        (DebridError::TooLarge, CredentialFailure::Other),
        (DebridError::Canceled, CredentialFailure::Cancelled),
    ] {
        debrid_answers(&mut app, Err(error));
        assert_eq!(
            failure(&app.check_credential(RD, &AtomicBool::new(false))),
            Some(expected)
        );
        // A failed check never removes or replaces the saved credential.
        assert!(stored(&app, RD));
    }
    app.credential_io
        .vault
        .store(pasted(CredentialTarget::Tmdb, "saved"))
        .unwrap_or_else(|_| unreachable!());
    for (error, expected) in [
        (
            TmdbError::RejectedCredential,
            CredentialFailure::Rejected(CredentialTarget::Tmdb),
        ),
        (TmdbError::Network, CredentialFailure::Unreachable),
        (TmdbError::Malformed, CredentialFailure::Other),
    ] {
        app.credential_io.tmdb = Box::new(move |_| Err(error));
        assert_eq!(
            failure(&app.check_credential(CredentialTarget::Tmdb, &AtomicBool::new(false))),
            Some(expected)
        );
    }
    app.credential_io.tmdb = Box::new(|token| {
        assert_eq!(token.expose(), "saved");
        Ok(())
    });
    assert!(matches!(
        app.check_credential(CredentialTarget::Tmdb, &AtomicBool::new(false)),
        AppOutcome::CredentialChecked {
            result: Ok(VerifiedAccount {
                allowance: None,
                ..
            }),
            ..
        }
    ));
}

#[test]
fn opensubtitles_checks_report_allowance_and_which_part_was_refused() -> TestResult {
    let mut app = credential_app(None);
    let key = CredentialTarget::OpenSubtitlesKey;
    let login = CredentialTarget::OpenSubtitlesLogin;
    app.credential_io
        .vault
        .store(pasted(key, "fixture-key"))
        .map_err(|e| e.to_string())?;
    // An empty search result is still a working key.
    let (url, server) = serve_replies(vec![(200, r#"{"data": []}"#)])?;
    opensubtitles_at(&mut app, url);
    assert!(matches!(
        app.check_credential(key, &AtomicBool::new(false)),
        AppOutcome::CredentialChecked { result: Ok(_), .. }
    ));
    assert!(server.join().map_err(|_| "server panicked")?[0].starts_with("GET /api/v1/subtitles?"));
    // A key without a saved login cannot check the login: no request.
    let (url, _server) = serve_replies(vec![])?;
    opensubtitles_at(&mut app, url);
    assert_eq!(
        failure(&app.check_credential(login, &AtomicBool::new(false))),
        Some(CredentialFailure::Missing)
    );

    let sign_in = r#"{"token": "t", "base_url": "api.opensubtitles.com", "user": {"allowed_downloads": 20, "remaining_downloads": 18}}"#;
    let info = r#"{"data": {"allowed_downloads": 20, "remaining_downloads": 17, "vip": false}}"#;
    let (url, server) = serve_replies(vec![(200, sign_in), (200, info)])?;
    opensubtitles_at(&mut app, url);
    let AppOutcome::CredentialSaved {
        account: Some(verified),
        ..
    } = save(&mut app, pasted(login, "pw"), true)
    else {
        return Err("verified login save failed".into());
    };
    assert_eq!(verified.account.username.as_deref(), Some("alice"));
    assert_eq!(
        verified.allowance,
        Some(OpenSubtitlesAllowance {
            remaining: Some(17),
            allowed: Some(20)
        })
    );
    let seen = server.join().map_err(|_| "server panicked")?;
    assert!(seen[0].starts_with("POST /api/v1/login"));
    assert!(seen[1].starts_with("GET /api/v1/infos/user"));
    assert!(stored(&app, login));

    // The saved login was fine but the key behind it is refused.
    let (url, _server) = serve_replies(vec![(403, "{}")])?;
    opensubtitles_at(&mut app, url);
    let outcome = app.check_credential(login, &AtomicBool::new(false));
    assert!(matches!(
        failure(&outcome),
        Some(CredentialFailure::Rejected(_))
    ));
    let (url, _server) = serve_replies(vec![(503, "{}")])?;
    opensubtitles_at(&mut app, url);
    assert_eq!(
        failure(&app.check_credential(login, &AtomicBool::new(false))),
        Some(CredentialFailure::Unreachable)
    );
    Ok(())
}

/// Polls every event until `generation` answers, keeping the unsolicited ones.
fn events_until(worker: &AppWorker, generation: u64) -> Result<Vec<AppEvent>, String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut events = Vec::new();
    while Instant::now() < deadline {
        if let Some(event) = worker.poll() {
            let done = event.generation == generation;
            events.push(event);
            if done {
                return Ok(events);
            }
        } else {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    Err("fixture worker timed out".into())
}

#[test]
fn the_worker_ends_the_active_account_only_for_an_accepted_token() -> TestResult {
    let _guard = GENERATION_TEST_LOCK.lock().map_err(|_| "generation lock")?;
    let mut app = credential_app(None);
    app.io.client = Box::new(|_, token| {
        Ok(Arc::new(AccountFixture(match token.expose() {
            "good" => Ok(AccountInfo::default()),
            _ => Err(DebridError::CredentialRejected),
        })))
    });
    let worker = AppWorker::spawn_task(move |shared| run_application(shared, app))?;
    worker
        .shared
        .mailbox
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .scope_provider = Some(DebridKind::AllDebrid);
    let submit = |generation, token: &str| {
        worker.submit(AppCommand {
            generation,
            action: AppAction::SaveCredential {
                secret: pasted(AD, token),
                verify: true,
            },
        })
    };
    assert!(submit(1, "bad"));
    let events = events_until(&worker, 1)?;
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.outcome, AppOutcome::Invalidated { .. }))
    );
    assert!(matches!(
        events.last().map(|e| &e.outcome),
        Some(AppOutcome::CredentialFailed {
            failure: CredentialFailure::Rejected(AD),
            ..
        })
    ));
    let (epoch, revisions) = {
        let mail = worker
            .shared
            .mailbox
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        (mail.account_epoch, mail.credential_revisions)
    };
    assert_eq!(revisions, [0, 0], "a refused paste changes no credential");
    assert!(submit(2, "good"));
    let events = events_until(&worker, 2)?;
    assert!(matches!(events[0].outcome, AppOutcome::Invalidated { .. }));
    assert!(matches!(
        events.last().map(|e| &e.outcome),
        Some(AppOutcome::CredentialSaved { target: AD, .. })
    ));
    let mail = worker
        .shared
        .mailbox
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    assert_eq!(mail.account_epoch, epoch + 1);
    assert_eq!(mail.credential_revisions, [0, 1]);
    Ok(())
}
