//! **Open in external player** on the failure panel, for HDR sources the
//! SDR-only embedded renderer rejects. Offered, never launched by itself: only
//! the user's click sends the request (`kinema_core::external_handoff`).
use super::*;
use kinema_core::external_handoff::{EmbeddedFailure, Handoff, HandoffError};

pub(super) fn embedded_failure(reason: PlaybackFailure) -> EmbeddedFailure {
    match reason {
        PlaybackFailure::HdrUnsupported => EmbeddedFailure::HdrUnsupported,
        _ => EmbeddedFailure::Other,
    }
}

/// What the failure panel says for each state, replacing the generic help.
pub(super) fn handoff_message(handoff: Handoff) -> Option<&'static str> {
    Some(match handoff {
        Handoff::Hidden => return None,
        Handoff::Offered => {
            "This video is HDR, and the embedded player shows SDR only. You can open it in mpv or VLC instead."
        }
        Handoff::Opening => "Opening the external player…",
        Handoff::Opened => "Opened in the external player.",
        Handoff::NoPlayer => {
            "No external player was found. Install mpv or VLC, or choose a player in Settings → Playback, then try again."
        }
        Handoff::Busy => "Too many media sessions are open. Close another player, then try again.",
        Handoff::Ended => "This media is no longer open. Close this window and play it again.",
        Handoff::Failed => "The external player could not be started. Try again.",
    })
}

/// The action button's label: the first offer reads as the action, later
/// ones as a retry.
pub(super) fn handoff_button(handoff: Handoff) -> Option<&'static str> {
    match handoff {
        Handoff::Offered | Handoff::Opening => Some("Open in external player"),
        Handoff::NoPlayer | Handoff::Busy | Handoff::Failed => Some("Try again"),
        Handoff::Hidden | Handoff::Opened | Handoff::Ended => None,
    }
}

impl PlayerWindow {
    /// Decides once, when the window first fails, whether it offers the
    /// handoff. Only then does it keep its lease; otherwise it releases it now.
    /// Called again if the handoff later ends (the media is gone): the
    /// decision is not re-made, and the lease is then released.
    pub(super) fn settle_failure_lease(&mut self, cx: &mut Context<Self>) {
        if self.handoff == Handoff::Hidden {
            let reason = failure_reason(&self.state, self.failure_reason);
            self.handoff = Handoff::after_failure(
                embedded_failure(reason),
                self.mode == PlayerChoice::Embedded && self.lease.is_some(),
            );
        }
        if !self.handoff.keeps_lease()
            && let Some((session, generation)) = self.lease.take()
        {
            // Fatal startup/runtime errors release the download/serve lease once,
            // while keeping actionable error chrome visible for the user.
            release_window(&session, generation, true, cx);
        }
    }

    /// The user's click: the only way a launch is requested.
    pub(super) fn request_handoff(&mut self, cx: &mut Context<Self>) {
        let Some((session, _)) = self.lease.clone() else {
            return;
        };
        if !self.handoff.request() {
            return;
        }
        tracing::info!(
            reason = "hdr-unsupported",
            "External player handoff requested"
        );
        let sent = self
            .coordinator(cx)
            .is_some_and(|c| c.update(cx, |c, cx| c.open_externally(session, cx)));
        if !sent {
            self.handoff.finish(Err(HandoffError::Failed));
        }
        cx.notify();
    }

    pub(super) fn finish_handoff(
        &mut self,
        result: Result<(), HandoffError>,
        cx: &mut Context<Self>,
    ) {
        self.handoff.finish(result);
        cx.notify();
    }

    pub(super) fn open_playback_settings(&mut self, cx: &mut Context<Self>) {
        if let Some(coordinator) = self.coordinator(cx) {
            coordinator.update(cx, |c, cx| {
                c.open_settings_at(
                    crate::controllers::coordinator::SettingsDestination::Playback,
                    cx,
                )
            });
        }
    }

    /// The panel's action row, when the handoff is offered.
    pub(super) fn handoff_actions(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let label = handoff_button(self.handoff);
        let settings = self.handoff.offers_settings();
        if label.is_none() && !settings {
            return None;
        }
        let opening = self.handoff == Handoff::Opening;
        Some(
            div()
                .flex()
                .flex_row()
                .gap(s::S8)
                .when_some(label, |row, label| {
                    row.child(
                        Button::new("player-open-external", label)
                            .variant(ButtonVariant::Primary)
                            .busy(opening)
                            .disabled(opening)
                            .on_click(cx.listener(|view, _, _, cx| view.request_handoff(cx))),
                    )
                })
                .when(settings, |row| {
                    row.child(
                        Button::new("player-open-settings", "Open Settings").on_click(
                            cx.listener(|view, _, _, cx| view.open_playback_settings(cx)),
                        ),
                    )
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn only_the_hdr_failure_maps_to_the_handoff() {
        assert_eq!(
            embedded_failure(PlaybackFailure::HdrUnsupported),
            EmbeddedFailure::HdrUnsupported
        );
        for reason in [
            PlaybackFailure::ColorTransferUnqualified,
            PlaybackFailure::LibmpvUnavailable,
            PlaybackFailure::GpuDeviceUnsupported,
            PlaybackFailure::MediaLoadFailed,
            PlaybackFailure::Unknown,
        ] {
            assert_eq!(embedded_failure(reason), EmbeddedFailure::Other);
        }
    }

    #[test]
    fn every_visible_state_explains_itself() {
        assert_eq!(handoff_message(Handoff::Hidden), None);
        assert_eq!(handoff_button(Handoff::Hidden), None);
        for state in [
            Handoff::Offered,
            Handoff::Opening,
            Handoff::Opened,
            Handoff::NoPlayer,
            Handoff::Busy,
            Handoff::Ended,
            Handoff::Failed,
        ] {
            assert!(handoff_message(state).is_some(), "{state:?}");
            assert_eq!(
                handoff_button(state).is_some(),
                state.can_request() || state == Handoff::Opening,
                "{state:?}"
            );
        }
        assert_eq!(handoff_button(Handoff::Opened), None);
        assert_eq!(handoff_button(Handoff::NoPlayer), Some("Try again"));
        assert!(
            handoff_message(Handoff::NoPlayer).is_some_and(|text| text.contains("Settings")),
            "no player says so and points to Settings"
        );
    }
}

/// The failed window, its lease and the click, through the real registry and
/// coordinator with an in-memory mailbox.
#[cfg(all(test, feature = "ui-probe-test"))]
mod window_tests {
    use super::*;
    use crate::app::{AppAction, AppEvent, AppOutcome};
    use crate::media::PlaybackSession;
    use ::core::prelude::v1::test;
    use gpui::TestAppContext;

    const LEASE: &str = "hdr-lease";

    fn failed_window(
        reason: PlaybackFailure,
    ) -> (
        TestAppContext,
        Entity<AppCoordinator>,
        WindowHandle<PlayerWindow>,
    ) {
        let mut cx = TestAppContext::single();
        cx.update(crate::ui::theme::init);
        let coordinator = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
        coordinator.update(&mut cx, |c, _| {
            c.fixture_attach_mailbox();
            c.fixture_embedded(LEASE, "http://127.0.0.1:1/media/hdr");
        });
        let window = cx
            .update(|cx| {
                open_fixture(
                    LEASE,
                    kinema_core::media::file_playback_title("film.mkv"),
                    SessionContext::default(),
                    coordinator.clone(),
                    cx,
                )
            })
            .unwrap_or_else(|| panic!("fixture window did not open"));
        window
            .update(&mut cx, |view, window, cx| {
                view.state.stopped = true;
                view.state.fatal_error = Some("fixture".into());
                view.state.failure_reason = Some(reason);
                view.sample(window, cx);
            })
            .unwrap_or_else(|_| panic!("window gone"));
        cx.run_until_parked();
        (cx, coordinator, window)
    }

    fn requests(
        cx: &mut TestAppContext,
        coordinator: &Entity<AppCoordinator>,
    ) -> Vec<crate::app::AppCommand> {
        coordinator.update(cx, |c, _| c.fixture_drain_requests())
    }

    #[test]
    fn hdr_failure_offers_without_launching_and_keeps_the_lease() {
        let (mut cx, coordinator, window) = failed_window(PlaybackFailure::HdrUnsupported);
        let (handoff, lease) = window
            .update(&mut cx, |view, _, _| (view.handoff, view.lease.clone()))
            .unwrap_or_else(|_| panic!("window gone"));
        assert_eq!(handoff, Handoff::Offered);
        assert!(lease.is_some(), "the offer keeps the lease to share");
        assert!(
            requests(&mut cx, &coordinator).is_empty(),
            "neither a launch nor a release is sent by itself"
        );
        // The click sends exactly one request; a second click is ignored.
        window
            .update(&mut cx, |view, _, cx| {
                view.request_handoff(cx);
                view.request_handoff(cx);
            })
            .unwrap_or_else(|_| panic!("window gone"));
        let sent = requests(&mut cx, &coordinator);
        assert_eq!(sent.len(), 1);
        assert!(matches!(&sent[0].action,
            AppAction::OpenExternally { session_id } if session_id == LEASE));
        // No player: the window says so and keeps its lease.
        coordinator.update(&mut cx, |c, cx| {
            c.fixture_apply_app(
                AppEvent {
                    generation: sent[0].generation,
                    outcome: AppOutcome::ExternalHandoffFailed {
                        from: LEASE.into(),
                        error: HandoffError::NoPlayer,
                    },
                },
                cx,
            )
        });
        let (handoff, lease) = window
            .update(&mut cx, |view, _, _| (view.handoff, view.lease.clone()))
            .unwrap_or_else(|_| panic!("window gone"));
        assert_eq!(handoff, Handoff::NoPlayer);
        assert!(handoff.offers_settings());
        assert!(lease.is_some());
        // Retry succeeds: the window closes and its lease is released once.
        window
            .update(&mut cx, |view, _, cx| view.request_handoff(cx))
            .unwrap_or_else(|_| panic!("window gone"));
        let retry = requests(&mut cx, &coordinator);
        assert_eq!(retry.len(), 1);
        coordinator.update(&mut cx, |c, cx| {
            c.fixture_apply_app(
                AppEvent {
                    generation: retry[0].generation,
                    outcome: AppOutcome::ExternalHandoff {
                        from: LEASE.into(),
                        session: PlaybackSession {
                            id: "external".into(),
                            url: "http://127.0.0.1:1/media/external".into(),
                        },
                        file_name: "film.mkv".into(),
                    },
                },
                cx,
            )
        });
        cx.run_until_parked();
        let released = requests(&mut cx, &coordinator);
        assert_eq!(released.len(), 1);
        assert!(matches!(&released[0].action, AppAction::ReleaseSession(id) if id == LEASE));
        assert!(cx.update(|cx| !cx.global::<PlayerWindows>().entries.contains_key(LEASE)));
    }

    #[test]
    fn ended_handoff_releases_the_window_lease_and_is_not_re_offered() {
        let (mut cx, coordinator, window) = failed_window(PlaybackFailure::HdrUnsupported);
        window
            .update(&mut cx, |view, _, cx| view.request_handoff(cx))
            .unwrap_or_else(|_| panic!("window gone"));
        let sent = requests(&mut cx, &coordinator);
        coordinator.update(&mut cx, |c, cx| {
            c.fixture_apply_app(
                AppEvent {
                    generation: sent[0].generation,
                    outcome: AppOutcome::ExternalHandoffFailed {
                        from: LEASE.into(),
                        error: HandoffError::Ended,
                    },
                },
                cx,
            )
        });
        window
            .update(&mut cx, |view, window, cx| view.sample(window, cx))
            .unwrap_or_else(|_| panic!("window gone"));
        cx.run_until_parked();
        let (handoff, lease) = window
            .update(&mut cx, |view, _, _| (view.handoff, view.lease.clone()))
            .unwrap_or_else(|_| panic!("window gone"));
        assert_eq!(handoff, Handoff::Ended);
        assert!(lease.is_none());
        let released = requests(&mut cx, &coordinator);
        assert_eq!(released.len(), 1);
        assert!(matches!(&released[0].action, AppAction::ReleaseSession(id) if id == LEASE));
    }

    #[test]
    fn other_failures_release_the_lease_at_once_and_offer_nothing() {
        let (mut cx, coordinator, window) = failed_window(PlaybackFailure::MediaLoadFailed);
        let (handoff, lease) = window
            .update(&mut cx, |view, _, _| (view.handoff, view.lease.clone()))
            .unwrap_or_else(|_| panic!("window gone"));
        assert_eq!(handoff, Handoff::Hidden);
        assert!(lease.is_none());
        let sent = requests(&mut cx, &coordinator);
        assert_eq!(sent.len(), 1);
        assert!(matches!(&sent[0].action, AppAction::ReleaseSession(id) if id == LEASE));
        window
            .update(&mut cx, |view, _, cx| view.request_handoff(cx))
            .unwrap_or_else(|_| panic!("window gone"));
        assert!(requests(&mut cx, &coordinator).is_empty());
    }
}
