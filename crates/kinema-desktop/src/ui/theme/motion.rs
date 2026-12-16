//! Motion values: durations, easings, delays, travel distances and interaction
//! timings. Pure values; the runtime lives in [`crate::ui::motion`].

use gpui::{Pixels, px};

/// A spring token: how fast (`response`, the period of the undamped
/// oscillation) and how bouncy (`damping_ratio`, 1 = no overshoot). The
/// runtime turns it into a GPUI spring with `k = (2π/response)²` and
/// `c = 4πζ/response` (unit mass), so a retarget keeps its velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub response: std::time::Duration,
    pub damping_ratio: f32,
}

impl Spring {
    /// Fills and press feedback; exits (settles in about 80 ms).
    pub const SNAP: Spring = Spring::new(70, 1.0);
    /// Popovers, menus, tooltips, hover light.
    pub const QUICK: Spring = Spring::new(120, 0.9);
    /// Sheets, columns, pages, crossfades, wheel glides.
    pub const SMOOTH: Spring = Spring::new(220, 1.0);
    /// Segmented thumb and switch knob: a light bounce.
    pub const LIVELY: Spring = Spring::new(180, 0.75);

    pub const ALL: [(&'static str, Spring); 4] = [
        ("snap", Self::SNAP),
        ("quick", Self::QUICK),
        ("smooth", Self::SMOOTH),
        ("lively", Self::LIVELY),
    ];

    const fn new(response_ms: u64, damping_ratio: f32) -> Self {
        Self {
            response: std::time::Duration::from_millis(response_ms),
            damping_ratio,
        }
    }

    /// `k = (2π / response)²`.
    pub fn stiffness(self) -> f32 {
        (std::f32::consts::TAU / self.response.as_secs_f32()).powi(2)
    }

    /// `c = 4πζ / response` (critical damping is `2√k` at unit mass).
    pub fn damping(self) -> f32 {
        2.0 * std::f32::consts::TAU * self.damping_ratio / self.response.as_secs_f32()
    }
}

/// Settling tolerances: a spring stops once it is this close to its target
/// (and its velocity is below the tolerance times its natural frequency).
pub mod tolerance {
    /// Opacity, color and other 0..1 effect progress.
    pub const EFFECT: f32 = 0.004;
    /// Positions in pixels.
    pub const SPATIAL_PX: f32 = 0.25;
}

/// Where an entry starts: visible from its first frame.
pub mod entry {
    /// Effect progress of an entry's first frame (opacity 0.3).
    pub const FROM: f32 = 0.3;
    /// Scale a checkbox's check pops in from (`scale(.6)` to 1).
    pub const CHECK_SCALE_FROM: f32 = 0.6;
}

/// Reduced motion keeps short crossfades and drops movement and loops.
pub mod reduced {
    use std::time::Duration;

    /// Longest crossfade reduced motion keeps.
    pub const MAX_FADE: Duration = Duration::from_millis(100);
}

/// Start delays.
pub mod delay {
    use std::time::Duration;

    /// Extra start delay per staggered group (at most two groups).
    pub const STAGGER: Duration = Duration::from_millis(20);
    /// Most groups a stagger may have; later rows join the last group.
    pub const STAGGER_GROUPS: usize = 2;
}

/// Travel distances for rise and slide effects (at effect progress 0; an
/// entry starting at `entry::FROM` travels 70 % of it).
pub mod distance {
    use super::{Pixels, px};

    pub const SM: Pixels = px(4.0);
    /// Popup entries: starts about 4 px low.
    pub const ENTRY: Pixels = px(6.0);
    pub const MD: Pixels = px(8.0);
    pub const LG: Pixels = px(12.0);
}

/// Interaction timings (not animations; unaffected by reduced motion).
pub mod timing {
    use std::time::Duration;

    /// Longest the quit flow waits for shutdown to complete before exiting anyway.
    pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);
    /// Poll interval while waiting for shutdown to complete.
    pub const SHUTDOWN_POLL: Duration = Duration::from_millis(20);
    /// Hover time before a tooltip shows.
    pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
    /// Quiet time before a typed search is submitted.
    pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(300);
    /// Idle time before scrollbars fade out.
    pub const SCROLLBAR_IDLE: Duration = Duration::from_millis(600);
    /// Pause after which menu type-ahead starts a new prefix.
    pub const TYPEAHEAD_RESET: Duration = Duration::from_millis(700);
    /// A player cache stall shorter than this shows no spinner.
    pub const BUFFERING_SPINNER_DELAY: Duration = Duration::from_millis(300);
    /// Wait before a loading placeholder (skeleton) appears.
    pub const SKELETON_DELAY: Duration = Duration::from_millis(150);
    /// Period of looping skeleton/thumb pulses.
    pub const PULSE_PERIOD: Duration = Duration::from_millis(1600);
    /// How long a "Copied" confirmation stays visible.
    pub const COPIED_FEEDBACK: Duration = Duration::from_millis(1500);
    /// Player chrome auto-hides after this much inactivity while playing.
    pub const CHROME_IDLE: Duration = Duration::from_millis(2500);
    /// How long a timed toast (a confirmation) stays before it closes itself.
    pub const TOAST_TIMEOUT: Duration = Duration::from_secs(5);
    /// How long a timed toast that offers an action (such as Undo) stays.
    pub const TOAST_ACTION_TIMEOUT: Duration = Duration::from_secs(10);
    /// A requested value (seek, speed, subtitle delay) stays authoritative
    /// until the player confirms it or this long passes.
    pub const REQUEST_PENDING: Duration = Duration::from_millis(1200);
    /// How long a player status notice (such as "Subtitle added") stays.
    pub const PLAYER_NOTICE: Duration = Duration::from_secs(4);
    /// Countdown on the player's **Up next** card before the next episode starts.
    pub const UP_NEXT_COUNTDOWN: Duration = Duration::from_secs(5);
    /// Step of the **Up next** countdown (one displayed second).
    pub const UP_NEXT_TICK: Duration = Duration::from_secs(1);
    /// An external subtitle that has not appeared as a track by now failed.
    pub const SUBTITLE_LOAD_TIMEOUT: Duration = Duration::from_secs(5);
    /// Rolling window for the recent download speed.
    pub const RATE_WINDOW: Duration = Duration::from_secs(5);
    /// Shortest observed span that yields a speed rather than noise.
    pub const RATE_MIN_SPAN: Duration = Duration::from_secs(1);
    /// Samples closer together than this with unchanged bytes are dropped.
    pub const RATE_SAMPLE_DEDUP: Duration = Duration::from_millis(250);
    /// Poll interval of the player transfer readout.
    pub const TRANSFER_POLL: Duration = Duration::from_secs(1);
    /// Interval of the player cadence sampler.
    pub const CADENCE_INTERVAL: Duration = Duration::from_secs(1);
    /// Player state sampling tick (about 60 Hz). New video frames wake the
    /// sampler early, so this bounds state latency, not frame pacing.
    pub const FRAME_TICK: Duration = Duration::from_millis(16);
    /// While video frames arrive at least this often, player state changes
    /// wait for the next frame's redraw instead of redrawing on their own.
    pub const STATE_REDRAW_DEFER: Duration = Duration::from_millis(100);
    /// Period of the player metrics report.
    pub const METRICS_REPORT: Duration = Duration::from_secs(5);
    /// Period of one spinner turn.
    pub const SPIN_PERIOD: Duration = Duration::from_millis(900);
    /// Period of one comet sweep across an indeterminate progress bar.
    pub const COMET_PERIOD: Duration = Duration::from_millis(1250);
    /// Period of one loading-sheen pass across a placeholder.
    pub const SHEEN_PERIOD: Duration = Duration::from_millis(1600);
}

/// Frame-rate caps of slow, ambient motion: a slow loop or countdown
/// re-renders its view at most this often, instead of at the display rate.
pub mod rate {
    /// The loading sheen.
    pub const SHEEN_FPS: f32 = 30.;
    /// A toast's timer line.
    pub const TIMER_FPS: f32 = 20.;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_follow_the_response_formula() {
        for (name, spring) in Spring::ALL {
            let response = spring.response.as_secs_f32();
            let omega = std::f32::consts::TAU / response;
            assert!((spring.stiffness() - omega * omega).abs() < 1e-2, "{name}");
            // c / (2√k) is the damping ratio at unit mass.
            let zeta = spring.damping() / (2.0 * spring.stiffness().sqrt());
            assert!((zeta - spring.damping_ratio).abs() < 1e-4, "{name}");
        }
        assert_eq!(Spring::SNAP.response.as_millis(), 70);
        assert_eq!(Spring::QUICK.response.as_millis(), 120);
        assert_eq!(Spring::SMOOTH.response.as_millis(), 220);
        assert_eq!(Spring::LIVELY.response.as_millis(), 180);
        assert_eq!(Spring::LIVELY.damping_ratio, 0.75);
    }
}
