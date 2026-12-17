//! Named transition presets and the [`AnimateExt`] element helpers.
//!
//! A preset is `{ spring, delay, effect, from, reduced }` built from
//! [`crate::ui::theme::motion`] values. Callers never touch GPUI animation
//! types: they pick a preset and apply it with [`AnimateExt`], or read its
//! [`Resolved`] progress for frame-driven geometry. No preset is linear.
//!
//! Reduced motion keeps a short crossfade ([`Reduced::Fade`]: the effect's
//! movement is dropped and the spring becomes `SNAP`, under
//! [`reduced::MAX_FADE`]) or becomes instant ([`Reduced::Instant`]).

use std::time::Duration;

use gpui::{prelude::*, *};

use super::resolve;
use crate::ui::theme::motion::{Spring, delay, distance, entry, reduced, tolerance};

/// Axis of a [`Effect::Slide`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

/// What a transition does to the element besides timing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Timing only; the caller drives the visual (fills, geometry).
    None,
    /// Opacity 0 → 1.
    Fade,
    /// Fade in while travelling up the given distance into place.
    Rise(Pixels),
    /// Travel along an axis into place (no fade).
    Slide(Axis, Pixels),
}

impl Effect {
    /// Apply the effect at `shown` (0 = hidden/rest, 1 = fully shown/active).
    /// Opacity is clamped; travel follows a spring's overshoot.
    pub fn apply<E: Styled>(self, el: E, shown: f32) -> E {
        let opacity = shown.clamp(0.0, 1.0);
        match self {
            Effect::None => el,
            Effect::Fade => el.opacity(opacity),
            Effect::Rise(d) => el.opacity(opacity).top(d * (1.0 - shown)),
            Effect::Slide(Axis::X, d) => el.left(d * (1.0 - shown)),
            Effect::Slide(Axis::Y, d) => el.top(d * (1.0 - shown)),
        }
    }

    /// Travel distance of the effect (zero for `None`/`Fade`).
    pub fn distance(self) -> Pixels {
        match self {
            Effect::Rise(d) | Effect::Slide(_, d) => d,
            Effect::None | Effect::Fade => Pixels::ZERO,
        }
    }

    /// The effect without movement (reduced motion).
    pub fn still(self) -> Effect {
        match self {
            Effect::Rise(_) => Effect::Fade,
            Effect::Slide(..) => Effect::None,
            other => other,
        }
    }
}

/// What a preset becomes under reduced motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reduced {
    /// A short crossfade without movement.
    Fade,
    /// The final state at once (geometry, travel).
    Instant,
}

/// A named motion preset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub spring: Spring,
    pub delay: Duration,
    pub effect: Effect,
    /// Effect progress an entry starts from (0 for crossfades and timing).
    pub from: f32,
    pub reduced: Reduced,
}

const fn preset(
    spring: Spring,
    delay: Duration,
    effect: Effect,
    from: f32,
    reduced: Reduced,
) -> Transition {
    Transition {
        spring,
        delay,
        effect,
        from,
        reduced,
    }
}

const NOW: Duration = Duration::ZERO;

/// Hover/pressed fills and press feedback.
pub const FEEDBACK: Transition = preset(Spring::SNAP, NOW, Effect::None, 0.0, Reduced::Fade);
/// Hover light: card edges, sheens and lifts. Nothing moves.
pub const HOVER: Transition = preset(Spring::QUICK, NOW, Effect::None, 0.0, Reduced::Fade);
/// Disclosure panels, artwork fade-in.
pub const DISCLOSE: Transition = preset(Spring::SMOOTH, NOW, Effect::Fade, 0.0, Reduced::Fade);
/// Popover, menu and tooltip entering: visible from the first frame.
pub const POPUP_IN: Transition = preset(
    Spring::QUICK,
    NOW,
    Effect::Rise(distance::ENTRY),
    entry::FROM,
    Reduced::Fade,
);
/// Popover, menu and tooltip leaving (about 80 ms).
pub const POPUP_OUT: Transition = preset(
    Spring::SNAP,
    NOW,
    Effect::Rise(distance::SM),
    0.0,
    Reduced::Fade,
);
/// Detail content landing after navigation.
pub const CONTENT: Transition = preset(
    Spring::SMOOTH,
    delay::STAGGER,
    Effect::Rise(distance::MD),
    entry::FROM,
    Reduced::Fade,
);
/// Action column / page slide (episodes ↔ streams, carousel paging).
pub const COLUMN: Transition = preset(
    Spring::SMOOTH,
    NOW,
    Effect::Slide(Axis::X, distance::LG),
    0.0,
    Reduced::Instant,
);
/// Backdrop changes and placeholder-to-content transitions.
pub const CROSSFADE: Transition = preset(Spring::SMOOTH, NOW, Effect::Fade, 0.0, Reduced::Fade);
/// Modal sheet and its scrim.
pub const SHEET: Transition = preset(
    Spring::SMOOTH,
    NOW,
    Effect::Rise(distance::LG),
    entry::FROM,
    Reduced::Fade,
);
/// Shared poster flight (both directions); geometry is caller-driven.
pub const FLIGHT: Transition = preset(Spring::SMOOTH, NOW, Effect::None, 0.0, Reduced::Instant);
/// Poster-card facts and scrim entering: at once, in place; rows stagger in
/// at most two groups ([`delay::STAGGER`]).
pub const CARD_OVERLAY: Transition = preset(
    Spring::QUICK,
    NOW,
    Effect::Rise(distance::SM),
    entry::FROM,
    Reduced::Fade,
);
/// Poster-card facts and scrim leaving: together, no delay.
pub const CARD_OVERLAY_OUT: Transition =
    preset(Spring::SNAP, NOW, Effect::Fade, 0.0, Reduced::Fade);
/// Segmented thumb and switch knob travelling; geometry is caller-driven.
pub const TOGGLE: Transition = preset(Spring::LIVELY, NOW, Effect::None, 0.0, Reduced::Instant);
/// Mouse-wheel glides; geometry is caller-driven and keeps velocity.
pub const WHEEL: Transition = preset(Spring::SMOOTH, NOW, Effect::None, 0.0, Reduced::Instant);

/// Every preset by name, for enumeration in tests and the lab.
pub const ALL: [(&str, Transition); 14] = [
    ("FEEDBACK", FEEDBACK),
    ("HOVER", HOVER),
    ("DISCLOSE", DISCLOSE),
    ("POPUP_IN", POPUP_IN),
    ("POPUP_OUT", POPUP_OUT),
    ("CONTENT", CONTENT),
    ("COLUMN", COLUMN),
    ("CROSSFADE", CROSSFADE),
    ("SHEET", SHEET),
    ("FLIGHT", FLIGHT),
    ("CARD_OVERLAY", CARD_OVERLAY),
    ("CARD_OVERLAY_OUT", CARD_OVERLAY_OUT),
    ("TOGGLE", TOGGLE),
    ("WHEEL", WHEEL),
];

/// The GPUI spring of a token (unit mass).
pub fn spring_config(spring: Spring) -> SpringConfig {
    SpringConfig::new(spring.stiffness(), spring.damping(), 1.0)
}

/// Time a spring from rest at 0 takes to settle on 1 within the effect
/// tolerance.
pub fn settle_time(spring: Spring) -> Duration {
    spring_config(spring).settle_time(SpringState::default(), 1.0, tolerance::EFFECT)
}

/// Position of a spring released at 0 toward 1 after `elapsed`.
pub fn spring_progress(spring: Spring, elapsed: Duration) -> f32 {
    spring_config(spring)
        .step(SpringState::default(), 1.0, elapsed.as_secs_f32())
        .position
}

/// A preset with the reduced-motion preference applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolved {
    /// Settle time of the spring; zero when instant.
    pub duration: Duration,
    pub delay: Duration,
    pub spring: Spring,
    pub effect: Effect,
    pub from: f32,
}

impl Transition {
    /// Apply the reduced-motion preference.
    pub fn resolved(self, reduced: bool) -> Resolved {
        if !reduced {
            return Resolved {
                duration: settle_time(self.spring),
                delay: self.delay,
                spring: self.spring,
                effect: self.effect,
                from: self.from,
            };
        }
        let duration = match self.reduced {
            Reduced::Fade => settle_time(Spring::SNAP).min(reduced::MAX_FADE),
            Reduced::Instant => Duration::ZERO,
        };
        Resolved {
            duration,
            delay: Duration::ZERO,
            spring: Spring::SNAP,
            effect: self.effect.still(),
            from: 0.0,
        }
    }
}

impl Resolved {
    /// Zero duration: render the final state, do not wrap in an animation.
    pub fn is_instant(&self) -> bool {
        self.duration.is_zero()
    }

    /// Delay plus duration.
    pub fn total(&self) -> Duration {
        self.delay + self.duration
    }

    /// Spring progress (0 → 1, may overshoot) for linear progress `t` over
    /// [`Self::total`], holding at 0 during the delay and exactly 1 at the end.
    pub fn progress_at(&self, t: f32) -> f32 {
        if self.is_instant() || t >= 1.0 {
            return 1.0;
        }
        let elapsed = t.max(0.0) * self.total().as_secs_f32() - self.delay.as_secs_f32();
        if elapsed <= 0.0 {
            return 0.0;
        }
        spring_progress(self.spring, Duration::from_secs_f32(elapsed))
    }

    /// Progress for a wall-clock `elapsed` since the start (frame-driven
    /// animations that do not use GPUI's animation wrapper).
    pub fn progress(&self, elapsed: Duration) -> f32 {
        if self.is_instant() {
            1.0
        } else {
            self.progress_at(elapsed.as_secs_f32() / self.total().as_secs_f32())
        }
    }

    /// Effect progress of an entry: starts at [`Transition::from`].
    pub fn entering(&self, t: f32) -> f32 {
        self.from + (1.0 - self.from) * self.progress_at(t)
    }
}

/// Preset-driven animation for elements. The returned element can no longer be
/// styled. A zero (reduced-motion) duration renders the final state directly.
pub trait AnimateExt: IntoElement + Sized + 'static {
    /// Run the preset's effect from its entry point to shown.
    fn animate_enter(self, id: impl Into<ElementId>, preset: Transition, cx: &App) -> AnyElement
    where
        Self: Styled,
    {
        let r = resolve(preset, cx);
        if r.is_instant() {
            return r.effect.apply(self, 1.0).into_any_element();
        }
        self.with_animation(id, Animation::new(r.total()), move |el, t| {
            r.effect.apply(el, r.entering(t))
        })
        .into_any_element()
    }

    /// Run the preset's effect from shown to hidden. Under reduced motion the
    /// final (hidden) state renders; owners normally stop rendering instead.
    fn animate_exit(self, id: impl Into<ElementId>, preset: Transition, cx: &App) -> AnyElement
    where
        Self: Styled,
    {
        let r = resolve(preset, cx);
        if r.is_instant() {
            return r.effect.apply(self, 0.0).into_any_element();
        }
        self.with_animation(id, Animation::new(r.total()), move |el, t| {
            r.effect.apply(el, 1.0 - r.progress_at(t))
        })
        .into_any_element()
    }

    /// Custom properties: `f` receives spring progress 0 → 1 (it may
    /// overshoot slightly for `LIVELY`).
    fn animate_with(
        self,
        id: impl Into<ElementId>,
        preset: Transition,
        cx: &App,
        f: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        let r = resolve(preset, cx);
        if r.is_instant() {
            return f(self, 1.0).into_any_element();
        }
        self.with_animation(id, Animation::new(r.total()), move |el, t| {
            f(el, r.progress_at(t))
        })
        .into_any_element()
    }

    /// Like [`Self::animate_with`], but always wrapped so the subtree keeps its
    /// element identity across states. When `run` is false, or the preset is
    /// instant, the animation lasts 1 ms: an instant switch.
    fn animate_stable(
        self,
        id: impl Into<ElementId>,
        preset: Transition,
        run: bool,
        cx: &App,
        f: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        let r = resolve(preset, cx);
        let total = if run && !r.is_instant() {
            r.total()
        } else {
            Duration::from_millis(1) // token-exempt: 1 ms sentinel so with_animation completes at once; not a design duration
        };
        self.with_animation(id, Animation::new(total), move |el, t| {
            f(el, r.progress_at(t))
        })
        .into_any_element()
    }

    /// Endless loop over `period` (sheens, sweeps); `f` receives linear phase
    /// 0 → 1, phase-locked to the app clock so every loop on screen moves
    /// together. Static (phase 0) under reduced motion; callers whose static
    /// look differs from phase 0 branch on [`super::reduced`] first.
    fn animate_loop(
        self,
        id: impl Into<ElementId>,
        period: Duration,
        cx: &App,
        f: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        if super::reduced(cx) {
            return f(self, 0.0).into_any_element();
        }
        self.with_animation(id, Animation::new(period).repeat_synced(), f)
            .into_any_element()
    }

    /// [`Self::animate_loop`] for slow ambient motion (the loading sheen):
    /// the owning view re-renders at most `max_fps` times a second
    /// (`theme::motion::rate`), not at the display rate.
    fn animate_loop_throttled(
        self,
        id: impl Into<ElementId>,
        period: Duration,
        max_fps: f32,
        cx: &App,
        f: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        if super::reduced(cx) {
            return f(self, 0.0).into_any_element();
        }
        self.with_animation(
            id,
            Animation::new(period).repeat_synced().with_max_fps(max_fps),
            f,
        )
        .into_any_element()
    }

    /// A countdown (a toast's timer line): `f` receives the elapsed fraction
    /// 0 → 1 over `duration`, linearly, because it shows time rather than
    /// moving anything, at most `max_fps` times a second. A new `id` restarts
    /// it. Under reduced motion it renders `f(0)` and stays still; callers
    /// that would mislead with a frozen countdown branch on
    /// [`super::reduced`] first.
    fn animate_countdown(
        self,
        id: impl Into<ElementId>,
        duration: Duration,
        max_fps: f32,
        cx: &App,
        f: impl Fn(Self, f32) -> Self + 'static,
    ) -> AnyElement {
        if super::reduced(cx) || duration.is_zero() {
            return f(self, 0.0).into_any_element();
        }
        self.with_animation(id, Animation::new(duration).with_max_fps(max_fps), f)
            .into_any_element()
    }
}

impl<E: IntoElement + 'static> AnimateExt for E {}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn reduced_motion_keeps_short_fades_and_drops_movement() {
        for (name, preset) in ALL {
            let r = preset.resolved(true);
            assert_eq!(r.delay, Duration::ZERO, "{name} delay");
            assert_eq!(r.effect.distance(), Pixels::ZERO, "{name} moves");
            assert_eq!(r.from, 0.0, "{name}");
            match preset.reduced {
                Reduced::Instant => {
                    assert!(r.is_instant(), "{name}");
                    assert_eq!(r.progress(Duration::ZERO), 1.0, "{name} snaps");
                }
                Reduced::Fade => {
                    assert!(!r.is_instant(), "{name}");
                    assert!(r.duration <= reduced::MAX_FADE, "{name} {:?}", r.duration);
                }
            }
            assert!(!preset.resolved(false).is_instant(), "{name} animates");
        }
    }

    #[test]
    fn presets_use_spring_tokens_and_settle_quickly() {
        for (name, preset) in ALL {
            assert!(
                Spring::ALL.iter().any(|(_, s)| *s == preset.spring),
                "{name}"
            );
            let settle = preset.resolved(false).duration;
            assert!(settle <= Duration::from_millis(400), "{name} {settle:?}");
        }
        // Exits are about 80–90 ms; popovers settle well inside 200 ms.
        let out = POPUP_OUT.resolved(false).duration.as_millis();
        assert!((70..=100).contains(&out), "{out}");
        assert!(POPUP_IN.resolved(false).duration < Duration::from_millis(200));
    }

    #[test]
    fn entries_are_visible_from_the_first_frame() {
        for preset in [POPUP_IN, SHEET, CONTENT, CARD_OVERLAY] {
            let r = preset.resolved(false);
            assert_eq!(r.entering(0.0), entry::FROM);
            assert_eq!(r.entering(1.0), 1.0);
        }
        // A popup starts about 4 px low.
        let start = POPUP_IN.effect.distance() * (1.0 - entry::FROM);
        assert!((f32::from(start) - 4.0).abs() < 0.5);
        assert_eq!(CROSSFADE.from, 0.0, "crossfades start hidden");
    }

    #[test]
    fn nothing_lifts_on_hover() {
        assert_eq!(HOVER.effect, Effect::None);
        assert_eq!(CARD_OVERLAY.delay, Duration::ZERO, "no hover intent delay");
        assert_eq!(delay::STAGGER, Duration::from_millis(20));
    }

    #[test]
    fn progress_holds_during_delay_then_reaches_one() {
        let r = CONTENT.resolved(false);
        assert_eq!(r.progress(Duration::from_millis(10)), 0.0);
        assert_eq!(r.progress(Duration::from_millis(20)), 0.0);
        let mid = r.progress(Duration::from_millis(120));
        assert!(mid > 0.0 && mid < 1.0);
        assert_eq!(r.progress(r.total()), 1.0);
        assert_eq!(r.progress(r.total() * 3), 1.0);
    }

    #[test]
    fn springs_respond_in_the_first_frame() {
        // One 60 Hz frame in, a QUICK spring has visibly moved.
        let first = spring_progress(Spring::QUICK, Duration::from_millis(16));
        assert!(first > 0.05, "{first}");
        // LIVELY overshoots a little; critically damped presets do not.
        let peak = (1..60)
            .map(|ms| spring_progress(Spring::LIVELY, Duration::from_millis(ms * 5)))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak < 1.1, "{peak}");
        let smooth = (1..60)
            .map(|ms| spring_progress(Spring::SMOOTH, Duration::from_millis(ms * 5)))
            .fold(0.0_f32, f32::max);
        assert!(smooth <= 1.0 + 1e-4, "{smooth}");
    }
}
