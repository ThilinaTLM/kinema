//! Progress: a 3 px lamp bar with a glowing head for known progress, and a
//! comet sweeping the bar for unknown progress. Spinners are in
//! [`super::spinner`].
//!
//! Accessibility: a `ProgressIndicator` named by [`Progress::label`], with
//! the percentage as its numeric value (0–100) when known.
use crate::{
    ui::motion::{self, AnimateExt},
    ui::theme::layout::controls::{COMET_FRACTION, PROGRESS_BAR, PROGRESS_BEAD},
    ui::theme::{lighting, motion::timing, palette, radius, size, transparent},
};
use gpui::{prelude::*, *};

/// Clamp untrusted provider progress; NaN means no progress.
pub fn clamp_progress(value: f32) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// Left edge of the comet (a fraction of the track) at sweep phase `t`: it
/// enters from just off the left edge and leaves past the right, easing in
/// and out.
pub fn comet_left(t: f32) -> f32 {
    let eased = ease_in_out(t.clamp(0.0, 1.0));
    let (from, to) = (-0.4 * COMET_FRACTION, 2.6 * COMET_FRACTION);
    from + (to - from) * eased
}

#[derive(IntoElement)]
pub struct Progress {
    id: ElementId,
    value: Option<f32>,
    label: SharedString,
}
impl Progress {
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value: Some(clamp_progress(value)),
            label: "Progress".into(),
        }
    }
    pub fn indeterminate(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: None,
            label: "Progress".into(),
        }
    }
    /// Accessible name (what is progressing).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
}
impl RenderOnce for Progress {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let track = div()
            .id(self.id.clone())
            .role(Role::ProgressIndicator)
            .aria_label(self.label)
            .relative()
            .w_full()
            .h(PROGRESS_BAR)
            .rounded(radius::PILL)
            .bg(p.surface_4);
        match self.value {
            Some(value) => track
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .aria_numeric_value(f64::from(value * 100.))
                .when(value > 0.0, |el| {
                    el.child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(relative(value))
                            .rounded(radius::PILL)
                            .bg(linear_gradient(
                                90.,
                                linear_color_stop(p.accent_lo, 0.),
                                linear_color_stop(p.accent, 1.),
                            ))
                            // The glowing head sits on the end of the fill.
                            .child(
                                div()
                                    .absolute()
                                    .right(-size::HAIRLINE)
                                    .top((PROGRESS_BAR - PROGRESS_BEAD) / 2.)
                                    .size(PROGRESS_BEAD)
                                    .rounded(radius::PILL)
                                    .bg(p.lamp_head)
                                    .shadow(lighting::bead(&p)),
                            ),
                    )
                })
                .into_any_element(),
            None => {
                // Two quads: a fading tail and a bright head.
                let comet = div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(relative(COMET_FRACTION))
                    .flex()
                    .child(div().h_full().flex_1().bg(linear_gradient(
                        90.,
                        linear_color_stop(transparent(p.accent), 0.),
                        linear_color_stop(p.accent, 1.),
                    )))
                    .child(div().h_full().w(relative(0.3)).bg(linear_gradient(
                        90.,
                        linear_color_stop(p.accent, 0.),
                        linear_color_stop(p.lamp_head, 1.),
                    )));
                let comet = if motion::reduced(cx) {
                    comet.left(relative(comet_left(0.5))).into_any_element()
                } else {
                    comet.animate_loop((self.id, "comet"), timing::COMET_PERIOD, cx, |el, t| {
                        el.left(relative(comet_left(t)))
                    })
                };
                track.overflow_hidden().child(comet).into_any_element()
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{clamp_progress, comet_left};
    use crate::ui::theme::layout::controls::COMET_FRACTION;
    #[test]
    fn progress_is_bounded() {
        for (input, expected) in [
            (-2.0, 0.0),
            (0.0, 0.0),
            (0.25, 0.25),
            (2.0, 1.0),
            (f32::NAN, 0.0),
            (f32::INFINITY, 1.0),
            (f32::NEG_INFINITY, 0.0),
        ] {
            assert_eq!(clamp_progress(input), expected);
        }
    }

    #[test]
    fn the_comet_enters_off_the_left_and_leaves_past_the_right() {
        assert!(comet_left(0.0) + COMET_FRACTION > 0.0, "visible at once");
        assert!(comet_left(0.0) < 0.0);
        // The head (the last 30 %) has left the track; only the fading tail shows.
        assert!(comet_left(1.0) + 0.7 * COMET_FRACTION > 1.0);
        let mid = comet_left(0.5);
        assert!(mid > comet_left(0.25) && mid < comet_left(0.75));
    }
}
