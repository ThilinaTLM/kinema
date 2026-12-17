//! [`Glide`]: a paint-time spring for geometry that follows a measured
//! target, such as a segmented control's thumb or a tab's lamp underline.
//!
//! The target is only known after layout (the selected option's bounds), so
//! the indicator is painted from these values rather than laid out: moving it
//! never relayouts anything. A retarget mid-flight keeps the current position
//! **and velocity** (it is two [`Tween`]s, x and width), the first target is
//! taken at once, and an instant preset (reduced motion) snaps.
use std::time::Instant;

use gpui::{Bounds, Pixels, point, px, size};

use super::{Resolved, Tween};

/// Spring state of one indicator. Keep it in keyed state (it is mutated
/// during paint, so wrap it in a `RefCell`) and call [`Glide::step`] each paint.
#[derive(Debug)]
pub struct Glide {
    x: Tween,
    width: Tween,
    epoch: Instant,
    placed: bool,
}

impl Default for Glide {
    fn default() -> Self {
        Self::new()
    }
}

impl Glide {
    pub fn new() -> Self {
        Self {
            x: Tween::spatial(0.),
            width: Tween::spatial(0.),
            epoch: Instant::now(),
            placed: false,
        }
    }

    fn now(&self) -> f32 {
        self.epoch.elapsed().as_secs_f32() * 1000.
    }

    /// Move toward `target` (in the track's own coordinates) with `motion`
    /// (resolve the preset at render). Returns the bounds to paint now and
    /// whether the indicator is still moving (request another frame then).
    /// Vertical geometry follows the target directly.
    pub fn step(&mut self, target: Bounds<Pixels>, motion: Resolved) -> (Bounds<Pixels>, bool) {
        let now = self.now();
        self.step_at(now, target, motion)
    }

    fn step_at(
        &mut self,
        now: f32,
        target: Bounds<Pixels>,
        motion: Resolved,
    ) -> (Bounds<Pixels>, bool) {
        let (x, width) = (f32::from(target.origin.x), f32::from(target.size.width));
        if !self.placed || motion.is_instant() {
            self.x.snap(x);
            self.width.snap(width);
            self.placed = true;
        } else {
            self.x.retarget(now, x, 0., motion.spring);
            self.width.retarget(now, width, 0., motion.spring);
        }
        let bounds = Bounds {
            origin: point(px(self.x.value(now)), target.origin.y),
            size: size(px(self.width.value(now).max(0.)), target.size.height),
        };
        let moving = !(self.x.settled(now) && self.width.settled(now));
        (bounds, moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::motion::transition::TOGGLE;

    fn rect(x: f32, w: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(2.)), size(px(w), px(28.)))
    }

    #[test]
    fn first_target_is_placed_at_once_then_retargets_glide() {
        let motion = TOGGLE.resolved(false);
        let mut glide = Glide::new();
        let (first, moving) = glide.step_at(0., rect(2., 80.), motion);
        assert_eq!(first, rect(2., 80.));
        assert!(!moving, "no slide in from zero");
        let (start, moving) = glide.step_at(10., rect(82., 60.), motion);
        assert!(moving);
        assert!(start.origin.x < px(82.) && start.origin.x >= px(2.));
        let (mid, _) = glide.step_at(90., rect(82., 60.), motion);
        assert!(mid.origin.x > start.origin.x);
        let (end, moving) = glide.step_at(2000., rect(82., 60.), motion);
        assert_eq!(end, rect(82., 60.));
        assert!(!moving);
    }

    #[test]
    fn reversal_keeps_velocity_and_reduced_motion_snaps() {
        let motion = TOGGLE.resolved(false);
        let mut glide = Glide::new();
        glide.step_at(0., rect(0., 50.), motion);
        glide.step_at(0., rect(100., 50.), motion);
        let (mid, _) = glide.step_at(60., rect(100., 50.), motion);
        // Reverse: momentum carries it on briefly before it turns around.
        let (after, _) = glide.step_at(64., rect(0., 50.), motion);
        assert!(after.origin.x >= mid.origin.x);
        let reduced = TOGGLE.resolved(true);
        let (snapped, moving) = glide.step_at(70., rect(40., 50.), reduced);
        assert_eq!(snapped, rect(40., 50.));
        assert!(!moving);
    }
}
