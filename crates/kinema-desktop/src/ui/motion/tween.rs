//! One interruptible spring for frame-driven values.
//!
//! A retarget mid-flight starts from the current position **and velocity**, so
//! reversing never snaps and repeated retargets (wheel notches, hover passes)
//! never surge from a standstill. Values are pure functions of a shared
//! caller clock in milliseconds; the spring is stepped analytically, so the
//! frame rate does not change the curve.

use gpui::{SpringConfig, SpringState};

use super::transition::spring_config;
use crate::ui::theme::motion::{Spring, tolerance};

/// The spring segment toward `to`, starting `delay` ms after `start`.
/// Before then the value follows the previous segment (`hold`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    /// State at `start`, following `hold_to` until `start + delay`.
    state: SpringState,
    hold_to: f32,
    to: f32,
    start: f32,
    delay: f32,
    config: Option<SpringConfig>,
    epsilon: f32,
}

impl Tween {
    /// At rest on `value`; settles within the effect tolerance (0..1 values).
    pub const fn at(value: f32) -> Self {
        Self::with_tolerance(value, tolerance::EFFECT)
    }

    /// At rest on a pixel position; settles within a quarter pixel.
    pub const fn spatial(value: f32) -> Self {
        Self::with_tolerance(value, tolerance::SPATIAL_PX)
    }

    const fn with_tolerance(value: f32, epsilon: f32) -> Self {
        Self {
            state: SpringState {
                position: value,
                velocity: 0.,
            },
            hold_to: value,
            to: value,
            start: 0.,
            delay: 0.,
            config: None,
            epsilon,
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    /// Position and velocity (per second) at `now`.
    pub fn state(&self, now: f32) -> SpringState {
        let Some(config) = self.config else {
            return SpringState {
                position: self.to,
                velocity: 0.,
            };
        };
        let elapsed = ((now - self.start) / 1000.).max(0.);
        let delay = self.delay / 1000.;
        if elapsed <= delay {
            return config.step(self.state, self.hold_to, elapsed);
        }
        let released = config.step(self.state, self.hold_to, delay);
        let state = config.step(released, self.to, elapsed - delay);
        if config.is_settled(state, self.to, self.epsilon) {
            SpringState {
                position: self.to,
                velocity: 0.,
            }
        } else {
            state
        }
    }

    pub fn value(&self, now: f32) -> f32 {
        self.state(now).position
    }

    pub fn settled(&self, now: f32) -> bool {
        let state = self.state(now);
        state.position == self.to && state.velocity == 0.
    }

    /// Head for `to` with `spring`, `delay` ms from `now`, keeping the current
    /// position and velocity. A no-op when already heading there.
    pub fn retarget(&mut self, now: f32, to: f32, delay: f32, spring: Spring) {
        if (to - self.to).abs() < f32::EPSILON {
            return;
        }
        let state = self.state(now);
        let settled = state.velocity == 0. && state.position == self.to;
        *self = Self {
            state,
            // While the delay runs, keep going where we were going.
            hold_to: if settled { state.position } else { self.to },
            to,
            start: now,
            delay: delay.max(0.),
            config: Some(spring_config(spring)),
            epsilon: self.epsilon,
        };
    }

    /// Jump to `to` and stop (reduced motion).
    pub fn snap(&mut self, to: f32) {
        *self = Self::with_tolerance(to, self.epsilon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversal_continues_from_the_current_value_and_velocity() {
        let mut t = Tween::at(0.);
        t.retarget(0., 1., 0., Spring::SMOOTH);
        let mid = t.value(80.);
        let velocity = t.state(80.).velocity;
        assert!(mid > 0. && mid < 1. && velocity > 0.);
        t.retarget(80., 0., 0., Spring::SMOOTH);
        assert!((t.value(80.) - mid).abs() < 1e-6, "no snap on reversal");
        // Momentum carries it on briefly before it turns around.
        assert!(t.value(84.) > mid);
        assert!(t.value(200.) < mid);
        assert_eq!(t.value(2000.), 0.);
        assert!(t.settled(2000.));
    }

    #[test]
    fn retargeting_mid_flight_keeps_velocity_instead_of_restarting() {
        let mut moving = Tween::spatial(0.);
        moving.retarget(0., -100., 0., Spring::SMOOTH);
        let at = moving.value(40.);
        let speed = moving.state(40.).velocity;
        moving.retarget(40., -200., 0., Spring::SMOOTH);
        assert!((moving.state(40.).velocity - speed).abs() < 1e-3);
        // A fresh start from rest moves less in the next frame.
        let mut fresh = Tween::spatial(at);
        fresh.retarget(40., -200., 0., Spring::SMOOTH);
        assert!(moving.value(56.) < fresh.value(56.));
    }

    #[test]
    fn delay_holds_the_previous_course_and_same_target_is_a_no_op() {
        let mut t = Tween::at(0.);
        t.retarget(10., 1., 60., Spring::QUICK);
        assert_eq!(t.value(60.), 0.);
        assert!(t.value(100.) > 0.);
        assert!(!t.settled(100.));
        let before = t;
        t.retarget(50., 1., 0., Spring::SNAP);
        assert_eq!(t, before);
    }

    #[test]
    fn settles_on_the_exact_target_and_snap_stops() {
        let mut t = Tween::at(0.);
        t.retarget(0., 1., 0., Spring::LIVELY);
        assert!(
            (0..40).any(|i| t.value(i as f32 * 10.) > 1.),
            "lively overshoots"
        );
        assert_eq!(t.value(1000.), 1.);
        t.snap(0.);
        assert!(t.settled(0.));
        assert_eq!(t.value(0.), 0.);
    }
}
