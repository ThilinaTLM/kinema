//! Opening a failed embedded playback in an external player.
//!
//! Pure policy for the failure panel's **Open in external player** action:
//! which failures offer it, which external players a request tries, and the
//! action's states. It never launches anything itself: the only way into
//! [`Handoff::Opening`] is [`Handoff::request`], which the UI calls for an
//! explicit user action.

/// Why the embedded player failed, as far as the handoff is concerned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EmbeddedFailure {
    /// The source is HDR (PQ/HLG) and the embedded renderer is SDR only.
    HdrUnsupported,
    /// Anything else: a missing library, GPU capability, load error, …
    Other,
}

/// The player preference in Settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayerPreference {
    Embedded,
    Mpv,
    Vlc,
    Custom,
}

/// An external player a handoff may launch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExternalPlayer {
    Mpv,
    Vlc,
    /// The custom executable configured in Settings.
    Custom,
}

/// External players a handoff tries, in order, until one is found.
///
/// A configured external player is the only one tried: the user chose it.
/// With the embedded player configured there is no external choice, so mpv is
/// tried first, then VLC.
pub fn handoff_players(preference: PlayerPreference) -> &'static [ExternalPlayer] {
    match preference {
        PlayerPreference::Embedded => &[ExternalPlayer::Mpv, ExternalPlayer::Vlc],
        PlayerPreference::Mpv => &[ExternalPlayer::Mpv],
        PlayerPreference::Vlc => &[ExternalPlayer::Vlc],
        PlayerPreference::Custom => &[ExternalPlayer::Custom],
    }
}

/// Why a handoff did not start an external player.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HandoffError {
    /// None of the players tried exists (or the custom path is not a usable
    /// executable). The user can install one or choose one in Settings.
    NoPlayer,
    /// Too many media sessions are open to share this one. Closing another
    /// player frees a slot, so the user may try again.
    Busy,
    /// The media this window played is no longer open; nothing can be shared.
    Ended,
    /// A player exists but could not be started, or the media service failed.
    Failed,
}

/// The failure panel's external-player action.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Handoff {
    /// Not offered: the failure is not one an external player can fix, or the
    /// window has no lease to hand off.
    #[default]
    Hidden,
    /// Offered and waiting for the user.
    Offered,
    /// The user asked; a launch is in flight. Further requests are ignored.
    Opening,
    /// An external player was asked to start. Launch requested, never "playing".
    Opened,
    /// No external player was found. Say so and point to Settings.
    NoPlayer,
    /// Too many media sessions are open. The user may close one and retry.
    Busy,
    /// The media is gone. Final: there is nothing left to hand off.
    Ended,
    /// The launch failed for another reason. The user may try again.
    Failed,
}

impl Handoff {
    /// What a failed embedded window offers. Only HDR is offered: an external
    /// mpv or VLC can tone-map or present it, while other failures (a missing
    /// libmpv, a load error) are not fixed by another player in a predictable
    /// way. Never returns [`Handoff::Opening`]: offering is not launching.
    pub fn after_failure(failure: EmbeddedFailure, holds_lease: bool) -> Self {
        match failure {
            EmbeddedFailure::HdrUnsupported if holds_lease => Self::Offered,
            _ => Self::Hidden,
        }
    }

    /// The failed window keeps its lease while the action can still be used,
    /// so the external player can share the media. Closing the window still
    /// releases it.
    pub fn keeps_lease(self) -> bool {
        !matches!(self, Self::Hidden | Self::Ended)
    }

    /// Whether the action button is shown and enabled.
    pub fn can_request(self) -> bool {
        matches!(
            self,
            Self::Offered | Self::NoPlayer | Self::Busy | Self::Failed
        )
    }

    /// Whether the panel should offer Settings (to choose or fix a player).
    pub fn offers_settings(self) -> bool {
        self == Self::NoPlayer
    }

    /// An explicit user request. Returns true when a launch should be sent;
    /// false while one is in flight, after success, or when not offered.
    pub fn request(&mut self) -> bool {
        if !self.can_request() {
            return false;
        }
        *self = Self::Opening;
        true
    }

    /// The answer to the request in flight. An answer with no request in
    /// flight (stale or duplicate) changes nothing.
    pub fn finish(&mut self, result: Result<(), HandoffError>) {
        if *self != Self::Opening {
            return;
        }
        *self = match result {
            Ok(()) => Self::Opened,
            Err(HandoffError::NoPlayer) => Self::NoPlayer,
            Err(HandoffError::Busy) => Self::Busy,
            Err(HandoffError::Ended) => Self::Ended,
            Err(HandoffError::Failed) => Self::Failed,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hdr_with_a_lease_offers_the_action() {
        assert_eq!(
            Handoff::after_failure(EmbeddedFailure::HdrUnsupported, true),
            Handoff::Offered
        );
        assert_eq!(
            Handoff::after_failure(EmbeddedFailure::HdrUnsupported, false),
            Handoff::Hidden
        );
        assert_eq!(
            Handoff::after_failure(EmbeddedFailure::Other, true),
            Handoff::Hidden
        );
        assert_eq!(
            Handoff::after_failure(EmbeddedFailure::Other, false),
            Handoff::Hidden
        );
    }

    #[test]
    fn offering_never_launches() {
        for failure in [EmbeddedFailure::HdrUnsupported, EmbeddedFailure::Other] {
            for lease in [true, false] {
                let offered = Handoff::after_failure(failure, lease);
                assert_ne!(offered, Handoff::Opening);
                assert_ne!(offered, Handoff::Opened);
            }
        }
        assert_eq!(Handoff::default(), Handoff::Hidden);
    }

    #[test]
    fn hidden_keeps_no_lease_and_ignores_requests() {
        let mut handoff = Handoff::Hidden;
        assert!(!handoff.keeps_lease());
        assert!(!handoff.can_request());
        assert!(!handoff.request());
        assert_eq!(handoff, Handoff::Hidden);
        handoff.finish(Ok(()));
        assert_eq!(handoff, Handoff::Hidden);
    }

    #[test]
    fn one_request_in_flight_and_success_is_final() {
        let mut handoff = Handoff::Offered;
        assert!(handoff.keeps_lease());
        assert!(handoff.request());
        assert_eq!(handoff, Handoff::Opening);
        assert!(
            !handoff.request(),
            "a second click while opening is ignored"
        );
        handoff.finish(Ok(()));
        assert_eq!(handoff, Handoff::Opened);
        assert!(!handoff.can_request());
        assert!(!handoff.request());
        handoff.finish(Err(HandoffError::Failed));
        assert_eq!(handoff, Handoff::Opened, "a late answer changes nothing");
    }

    #[test]
    fn no_player_offers_settings_and_a_retry() {
        let mut handoff = Handoff::Offered;
        assert!(!handoff.offers_settings());
        assert!(handoff.request());
        handoff.finish(Err(HandoffError::NoPlayer));
        assert_eq!(handoff, Handoff::NoPlayer);
        assert!(handoff.offers_settings());
        assert!(handoff.keeps_lease());
        assert!(
            handoff.request(),
            "after choosing a player the user retries"
        );
        handoff.finish(Err(HandoffError::Failed));
        assert_eq!(handoff, Handoff::Failed);
        assert!(!handoff.offers_settings());
        assert!(handoff.can_request());
    }

    #[test]
    fn busy_can_retry_but_ended_is_final() {
        let mut handoff = Handoff::Offered;
        assert!(handoff.request());
        handoff.finish(Err(HandoffError::Busy));
        assert_eq!(handoff, Handoff::Busy);
        assert!(handoff.keeps_lease());
        assert!(!handoff.offers_settings());
        assert!(handoff.request(), "closing another player frees a slot");
        handoff.finish(Err(HandoffError::Ended));
        assert_eq!(handoff, Handoff::Ended);
        assert!(!handoff.keeps_lease());
        assert!(!handoff.can_request());
        assert!(!handoff.request());
    }

    #[test]
    fn answers_without_a_request_are_ignored() {
        for state in [Handoff::Offered, Handoff::NoPlayer, Handoff::Failed] {
            let mut handoff = state;
            handoff.finish(Ok(()));
            assert_eq!(handoff, state);
        }
    }

    #[test]
    fn configured_external_player_is_the_only_one_tried() {
        assert_eq!(
            handoff_players(PlayerPreference::Mpv),
            &[ExternalPlayer::Mpv]
        );
        assert_eq!(
            handoff_players(PlayerPreference::Vlc),
            &[ExternalPlayer::Vlc]
        );
        assert_eq!(
            handoff_players(PlayerPreference::Custom),
            &[ExternalPlayer::Custom]
        );
    }

    #[test]
    fn embedded_preference_tries_mpv_then_vlc() {
        assert_eq!(
            handoff_players(PlayerPreference::Embedded),
            &[ExternalPlayer::Mpv, ExternalPlayer::Vlc]
        );
    }
}
