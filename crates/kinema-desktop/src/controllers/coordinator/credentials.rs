//! Credential checks for the Services page: at most one check per credential and
//! credential generation per process. The coordinator owns the running checks
//! (issued on the application worker) and caches each target's last result until
//! that credential changes. Results from an older generation or a superseded
//! command are dropped.
use super::{AppCoordinator, CoordinatorEvent};
use crate::app::{
    AppAction, AppEvent, AppOutcome, CredentialFailure, CredentialState, CredentialTarget,
    VerifiedAccount,
};
use gpui::Context;
use kinema_core::sources::DebridKind;
use std::collections::HashMap;

/// What Settings shows for a saved credential.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CredentialCheck {
    /// A check of the saved credential is running.
    Checking,
    /// The service accepted the credential at this generation.
    Verified(VerifiedAccount),
    /// Stored with "Save without checking" and not checked since.
    NotChecked,
    /// The last check failed: refused, unreachable, missing, storage or other.
    /// Never `Cancelled`; a cancelled check leaves no result.
    Failed(CredentialFailure),
}

#[derive(Debug, Default)]
pub(crate) struct CredentialChecks {
    states: HashMap<CredentialTarget, CredentialCheck>,
    /// The running check command of each target in `Checking`.
    running: HashMap<u64, CredentialTarget>,
    /// The newest credential generation seen per target.
    generations: HashMap<CredentialTarget, u64>,
}
impl CredentialChecks {
    pub(crate) fn get(&self, target: CredentialTarget) -> Option<&CredentialCheck> {
        self.states.get(&target)
    }
    /// Whether to check `target` now: never while one runs; otherwise only when
    /// nothing is cached for the current generation, unless `force`.
    pub(crate) fn wants_check(&self, target: CredentialTarget, force: bool) -> bool {
        match self.states.get(&target) {
            Some(CredentialCheck::Checking) => false,
            Some(_) => force,
            None => true,
        }
    }
    pub(crate) fn started(&mut self, target: CredentialTarget, command: u64) {
        self.running.retain(|_, running| *running != target);
        self.running.insert(command, target);
        self.states.insert(target, CredentialCheck::Checking);
    }
    fn is_current(&mut self, target: CredentialTarget, generation: u64) -> bool {
        let known = self.generations.entry(target).or_default();
        if generation < *known {
            return false;
        }
        *known = generation;
        true
    }
    /// The credential changed: forget every cached or running check it affects.
    fn changed(&mut self, target: CredentialTarget, generation: u64) -> Vec<CredentialTarget> {
        let affected: Vec<_> = CredentialTarget::ALL
            .into_iter()
            .filter(|other| target.shares_generation(*other))
            .collect();
        for other in &affected {
            let known = self.generations.entry(*other).or_default();
            *known = (*known).max(generation);
            self.states.remove(other);
        }
        self.running
            .retain(|_, running| !affected.contains(running));
        affected
    }
    /// Applies one worker event; returns the targets whose state changed.
    pub(crate) fn apply(&mut self, event: &AppEvent) -> Vec<CredentialTarget> {
        match &event.outcome {
            AppOutcome::CredentialSaved {
                target,
                generation,
                account,
            } => {
                let changed = self.changed(*target, *generation);
                self.states.insert(
                    *target,
                    account
                        .clone()
                        .map_or(CredentialCheck::NotChecked, CredentialCheck::Verified),
                );
                changed
            }
            AppOutcome::CredentialRemoved { target, generation } => {
                self.changed(*target, *generation)
            }
            AppOutcome::CredentialChecked {
                target,
                generation,
                result,
            } => {
                if self.running.get(&event.generation) != Some(target) {
                    return Vec::new();
                }
                self.running.remove(&event.generation);
                if !self.is_current(*target, *generation) {
                    self.states.remove(target);
                    return vec![*target];
                }
                match result {
                    Ok(account) => {
                        self.states
                            .insert(*target, CredentialCheck::Verified(account.clone()));
                    }
                    Err(CredentialFailure::Cancelled) => {
                        self.states.remove(target);
                    }
                    Err(failure) => {
                        self.states
                            .insert(*target, CredentialCheck::Failed(*failure));
                        // An OpenSubtitles login check can find the key refused.
                        if let CredentialFailure::Rejected(refused) = failure
                            && refused != target
                            && !matches!(self.states.get(refused), Some(CredentialCheck::Checking))
                        {
                            self.states
                                .insert(*refused, CredentialCheck::Failed(*failure));
                            return vec![*target, *refused];
                        }
                    }
                }
                vec![*target]
            }
            // A check that never ran (superseded, worker stopped, busy) leaves no result.
            _ => match self.running.remove(&event.generation) {
                Some(target) => {
                    self.states.remove(&target);
                    vec![target]
                }
                None => Vec::new(),
            },
        }
    }
}

impl AppCoordinator {
    /// The cached check of a saved credential, if any for its current generation.
    pub fn credential_check(&self, target: CredentialTarget) -> Option<&CredentialCheck> {
        self.credential_checks.get(target)
    }
    /// Checks the saved credential for `target` on the application worker, unless
    /// a check is running or, without `force` ("Check again"), a result is cached
    /// for its current generation. Call it only for credentials that are saved.
    /// True when a check is running afterwards. Changes are announced with
    /// [`CoordinatorEvent::CredentialCheck`].
    pub fn check_credential(
        &mut self,
        target: CredentialTarget,
        force: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.credential_checks.wants_check(target, force) {
            return matches!(
                self.credential_checks.get(target),
                Some(CredentialCheck::Checking)
            );
        }
        let Some(command) = self.command(AppAction::CheckCredential(target), cx) else {
            return false;
        };
        self.credential_checks.started(target, command);
        cx.emit(CoordinatorEvent::CredentialCheck(target));
        cx.notify();
        true
    }
    /// Keeps the credential snapshots and check cache in step with credential
    /// outcomes, whoever issued them.
    pub(super) fn apply_credential_outcome(&mut self, event: &AppEvent, cx: &mut Context<Self>) {
        for target in self.credential_checks.apply(event) {
            cx.emit(CoordinatorEvent::CredentialCheck(target));
        }
        let (target, state) = match &event.outcome {
            AppOutcome::CredentialSaved { target, .. } => (*target, CredentialState::Present),
            AppOutcome::CredentialRemoved { target, .. }
            | AppOutcome::CredentialChecked {
                target,
                result: Err(CredentialFailure::Missing),
                ..
            } => (*target, CredentialState::Missing),
            AppOutcome::CredentialFailed {
                target,
                failure: CredentialFailure::Storage(error),
            }
            | AppOutcome::CredentialChecked {
                target,
                result: Err(CredentialFailure::Storage(error)),
                ..
            } => (*target, CredentialState::Unavailable(error.to_string())),
            _ => return,
        };
        match target {
            CredentialTarget::Debrid(kind) => {
                let saved = state == CredentialState::Present;
                match self.credentials.iter_mut().find(|(k, _)| *k == kind) {
                    Some((_, existing)) => *existing = state,
                    None => self.credentials.push((kind, state)),
                }
                if saved {
                    self.use_first_connected_debrid(kind, cx);
                }
            }
            CredentialTarget::Tmdb => self.apply_credential_status(state, cx),
            CredentialTarget::OpenSubtitlesKey | CredentialTarget::OpenSubtitlesLogin => {}
        }
    }
    /// The first connected debrid service becomes the one in use: switch to `saved`
    /// when the service in use has no saved token.
    fn use_first_connected_debrid(&mut self, saved: DebridKind, cx: &mut Context<Self>) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let in_use = settings.debrid;
        let in_use_saved = self
            .credentials
            .iter()
            .any(|(kind, state)| *kind == in_use && *state == CredentialState::Present);
        if in_use == saved || in_use_saved {
            return;
        }
        let mut settings = settings.clone();
        settings.debrid = saved;
        self.settings = Some(settings.clone());
        tracing::debug!(provider = ?saved, "First connected debrid service put in use");
        self.command(AppAction::SaveSettings(settings), cx);
    }
}

/// Offline seams for the design lab and view tests: no worker runs.
#[cfg(feature = "ui-probe")]
impl AppCoordinator {
    /// Delivers `event` as if the application worker had answered it.
    pub(crate) fn fixture_app_event(&mut self, event: &AppEvent, cx: &mut Context<Self>) {
        self.apply_credential_outcome(event, cx);
        cx.emit(CoordinatorEvent::App(event.clone()));
        cx.notify();
    }
    /// Seeds (or with `None` forgets) the cached check of `target`.
    pub(crate) fn fixture_credential_check(
        &mut self,
        target: CredentialTarget,
        check: Option<CredentialCheck>,
    ) {
        match check {
            Some(check) => self.credential_checks.states.insert(target, check),
            None => self.credential_checks.states.remove(&target),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::CredentialError;

    const RD: CredentialTarget = CredentialTarget::Debrid(DebridKind::RealDebrid);
    fn event(generation: u64, outcome: AppOutcome) -> AppEvent {
        AppEvent {
            generation,
            outcome,
        }
    }
    fn checked(
        target: CredentialTarget,
        generation: u64,
        result: Result<VerifiedAccount, CredentialFailure>,
    ) -> AppOutcome {
        AppOutcome::CredentialChecked {
            target,
            generation,
            result,
        }
    }
    fn verified(name: &str) -> VerifiedAccount {
        VerifiedAccount {
            account: crate::providers::AccountInfo {
                username: Some(name.into()),
                premium_until: None,
            },
            allowance: None,
        }
    }

    #[test]
    fn checks_once_per_generation_and_only_force_repeats() {
        let mut checks = CredentialChecks::default();
        assert!(checks.wants_check(RD, false));
        checks.started(RD, 10);
        assert_eq!(checks.get(RD), Some(&CredentialCheck::Checking));
        assert!(!checks.wants_check(RD, false));
        assert!(!checks.wants_check(RD, true), "never two checks at once");
        assert_eq!(
            checks.apply(&event(10, checked(RD, 3, Ok(verified("tlm"))))),
            [RD]
        );
        assert_eq!(
            checks.get(RD),
            Some(&CredentialCheck::Verified(verified("tlm")))
        );
        assert!(!checks.wants_check(RD, false));
        assert!(checks.wants_check(RD, true));
    }

    #[test]
    fn a_credential_change_invalidates_its_cache_and_running_check() {
        let mut checks = CredentialChecks::default();
        checks.started(RD, 10);
        // Saved without checking while the old check ran: the old result is stale.
        let saved = AppOutcome::CredentialSaved {
            target: RD,
            generation: 4,
            account: None,
        };
        assert!(checks.apply(&event(11, saved)).contains(&RD));
        assert_eq!(checks.get(RD), Some(&CredentialCheck::NotChecked));
        assert!(
            checks
                .apply(&event(10, checked(RD, 3, Ok(verified("old")))))
                .is_empty()
        );
        assert_eq!(checks.get(RD), Some(&CredentialCheck::NotChecked));
        // A forced check at the new generation replaces it; removal forgets it.
        checks.started(RD, 12);
        checks.apply(&event(
            12,
            checked(RD, 4, Err(CredentialFailure::Rejected(RD))),
        ));
        assert_eq!(
            checks.get(RD),
            Some(&CredentialCheck::Failed(CredentialFailure::Rejected(RD)))
        );
        let removed = AppOutcome::CredentialRemoved {
            target: RD,
            generation: 5,
        };
        checks.apply(&event(13, removed));
        assert_eq!(checks.get(RD), None);
        // A check that read an older generation than one already seen is dropped.
        checks.started(RD, 14);
        assert_eq!(
            checks.apply(&event(14, checked(RD, 4, Ok(verified("x"))))),
            [RD]
        );
        assert_eq!(checks.get(RD), None);
    }

    #[test]
    fn other_targets_and_unrelated_commands_are_untouched() {
        let mut checks = CredentialChecks::default();
        let ad = CredentialTarget::Debrid(DebridKind::AllDebrid);
        checks.started(RD, 1);
        checks.started(ad, 2);
        checks.apply(&event(
            3,
            AppOutcome::CredentialSaved {
                target: CredentialTarget::Tmdb,
                generation: 9,
                account: Some(VerifiedAccount::default()),
            },
        ));
        assert_eq!(checks.get(RD), Some(&CredentialCheck::Checking));
        assert_eq!(checks.get(ad), Some(&CredentialCheck::Checking));
        // A result answering another command never lands on this target.
        assert!(
            checks
                .apply(&event(99, checked(RD, 0, Ok(verified("x")))))
                .is_empty()
        );
        assert_eq!(checks.get(RD), Some(&CredentialCheck::Checking));
    }

    #[test]
    fn cancelled_or_never_run_checks_leave_no_result() {
        let mut checks = CredentialChecks::default();
        checks.started(RD, 1);
        checks.apply(&event(1, checked(RD, 0, Err(CredentialFailure::Cancelled))));
        assert_eq!(checks.get(RD), None);
        checks.started(RD, 2);
        let superseded = AppOutcome::Failed {
            message: "Request superseded".into(),
        };
        assert_eq!(checks.apply(&event(2, superseded)), [RD]);
        assert_eq!(checks.get(RD), None);
        assert!(checks.wants_check(RD, false));
    }

    #[test]
    fn failures_keep_their_meaning_and_opensubtitles_parts_share_a_generation() {
        let key = CredentialTarget::OpenSubtitlesKey;
        let login = CredentialTarget::OpenSubtitlesLogin;
        let mut checks = CredentialChecks::default();
        for (command, failure) in [
            (1, CredentialFailure::Unreachable),
            (2, CredentialFailure::Storage(CredentialError::Unavailable)),
            (3, CredentialFailure::Missing),
        ] {
            checks.started(key, command);
            checks.apply(&event(command, checked(key, 0, Err(failure))));
            assert_eq!(checks.get(key), Some(&CredentialCheck::Failed(failure)));
        }
        // A login check that finds the key refused marks the key too.
        checks.started(login, 4);
        let refused = CredentialFailure::Rejected(key);
        assert_eq!(
            checks.apply(&event(4, checked(login, 0, Err(refused)))),
            [login, key]
        );
        assert_eq!(checks.get(key), Some(&CredentialCheck::Failed(refused)));
        // Saving a new key changes both parts' generation.
        checks.apply(&event(
            5,
            AppOutcome::CredentialSaved {
                target: key,
                generation: 1,
                account: Some(VerifiedAccount::default()),
            },
        ));
        assert_eq!(
            checks.get(key),
            Some(&CredentialCheck::Verified(VerifiedAccount::default()))
        );
        assert_eq!(checks.get(login), None);
    }
}
