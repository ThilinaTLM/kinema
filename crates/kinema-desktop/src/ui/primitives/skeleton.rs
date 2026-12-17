//! Loading placeholders. Lamp: a placeholder carries the colour of what it
//! stands for (a poster's extracted tint, else `surface_3`) under a soft top
//! light, and a faint diagonal sheen sweeps across it instead of a grey pulse.
//! Every sheen runs on the same synced clock, so all placeholders on screen
//! sweep together, and the loop is throttled to `rate::SHEEN_FPS`. Fully
//! static under reduced motion.
use crate::ui::theme::opacity;
use gpui::{prelude::*, *};

use crate::{
    ui::motion::{self, AnimateExt},
    ui::theme::layout::controls::{SHEEN_ANGLE, SHEEN_BAND, SKELETON_LINE},
    ui::theme::motion::{rate, timing},
    ui::theme::{palette, radius, space},
};

/// Default footprint of a circle.
const CIRCLE_SIZE: Pixels = space::S32;
/// Width of the last line of a [`SkeletonText`] paragraph.
const LAST_LINE_FRACTION: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkeletonShape {
    /// Card/poster-like surface (poster radius).
    Block,
    /// Text line (pill ends, full width).
    Line,
    /// Avatar or icon placeholder.
    Circle,
}

/// Size it with the usual `w`/`h`/`flex_*` styling.
#[derive(IntoElement)]
pub struct Skeleton {
    base: Div,
    shape: SkeletonShape,
    tint: Option<Hsla>,
}

impl Skeleton {
    pub fn new(shape: SkeletonShape) -> Self {
        let base = div().flex_none().relative().overflow_hidden();
        let base = match shape {
            SkeletonShape::Block => base.rounded(radius::POSTER).w_full().h(space::S48),
            SkeletonShape::Line => base.rounded(radius::PILL).w_full().h(SKELETON_LINE),
            SkeletonShape::Circle => base.rounded(radius::PILL).size(CIRCLE_SIZE),
        };
        Self {
            base,
            shape,
            tint: None,
        }
    }
    pub fn block() -> Self {
        Self::new(SkeletonShape::Block)
    }
    pub fn line() -> Self {
        Self::new(SkeletonShape::Line)
    }
    pub fn circle() -> Self {
        Self::new(SkeletonShape::Circle)
    }
    /// The colour of what is loading (e.g. a poster's extracted tint).
    pub fn tint(mut self, tint: Option<Hsla>) -> Self {
        self.tint = tint;
        self
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

/// Left edge of the sheen band at loop progress `t`, as a fraction of the
/// host width: it enters fully outside the left edge and leaves fully past
/// the right one.
pub fn sheen_left(t: f32) -> f32 {
    -SHEEN_BAND + (1.0 + SHEEN_BAND) * t.clamp(0.0, 1.0)
}

/// The sheen band: two two-stop halves (clear to light, light to clear).
fn sheen_band(light: Hsla) -> Div {
    let half = |from: Hsla, to: Hsla| {
        div().flex_1().h_full().bg(linear_gradient(
            SHEEN_ANGLE,
            linear_color_stop(from, 0.),
            linear_color_stop(to, 1.),
        ))
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(relative(SHEEN_BAND))
        .flex()
        .child(half(light.alpha(0.), light))
        .child(half(light, light.alpha(0.)))
}

impl RenderOnce for Skeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let light = p.ink_1.opacity(opacity::SHEEN);
        let el = self.base.bg(self.tint.unwrap_or(p.surface_3));
        // Artwork placeholders get the soft top light of a lit surface.
        let el = el.when(self.shape == SkeletonShape::Block, |el| {
            el.child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(p.ink_1.opacity(opacity::PLACEHOLDER_LIGHT), 0.),
                linear_color_stop(p.ink_1.alpha(0.), 0.6),
            )))
        });
        if motion::reduced(cx) {
            return el.into_any_element();
        }
        el.child(sheen_band(light).animate_loop_throttled(
            "skeleton-sheen",
            timing::SHEEN_PERIOD,
            rate::SHEEN_FPS,
            cx,
            |band, t| band.left(relative(sheen_left(t))),
        ))
        .into_any_element()
    }
}

/// Paragraph placeholder: full lines with a shorter last line.
#[derive(IntoElement)]
pub struct SkeletonText {
    lines: usize,
    base: Div,
}

impl SkeletonText {
    pub fn new(lines: usize) -> Self {
        Self {
            lines,
            base: div().flex().flex_col().gap(space::S8).w_full(),
        }
    }

    /// Width of each line as a fraction of the container.
    pub fn line_widths(lines: usize) -> Vec<f32> {
        (0..lines)
            .map(|i| {
                if lines > 1 && i + 1 == lines {
                    LAST_LINE_FRACTION
                } else {
                    1.0
                }
            })
            .collect()
    }
}

impl Styled for SkeletonText {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for SkeletonText {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.base.children(
            Self::line_widths(self.lines)
                .into_iter()
                .map(|fraction| Skeleton::line().w(relative(fraction))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{LAST_LINE_FRACTION, SkeletonText, sheen_left};
    use crate::ui::theme::layout::controls::SHEEN_BAND;

    #[test]
    fn sheen_enters_and_leaves_fully_outside() {
        assert_eq!(sheen_left(0.0), -SHEEN_BAND);
        assert!((sheen_left(1.0) - 1.0).abs() < 1e-6);
        assert!(sheen_left(0.5) > sheen_left(0.25));
    }

    #[test]
    fn last_line_is_ragged_only_for_paragraphs() {
        assert!(SkeletonText::line_widths(0).is_empty());
        assert_eq!(SkeletonText::line_widths(1), vec![1.0]);
        assert_eq!(
            SkeletonText::line_widths(3),
            vec![1.0, 1.0, LAST_LINE_FRACTION]
        );
    }
}
