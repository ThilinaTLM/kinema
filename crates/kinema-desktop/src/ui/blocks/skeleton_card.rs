//! Noninteractive loading placeholder using the poster card's geometry.
//! A gentle pulse runs unless reduced motion is on, where it is static.
use crate::ui::theme::opacity;
use crate::{
    ui::motion::{self, AnimateExt},
    ui::theme::motion::timing,
    ui::theme::{self, radius},
};
use gpui::{prelude::*, *};

#[derive(IntoElement)]
pub struct SkeletonCard {
    width: f32,
}

impl SkeletonCard {
    pub fn new(width: f32) -> Self {
        Self { width }
    }
}

impl RenderOnce for SkeletonCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let sheen = div()
            .absolute()
            .inset_0()
            .rounded(radius::POSTER)
            .bg(p.surface_4);
        let sheen = if motion::reduced(cx) {
            sheen.opacity(opacity::SKELETON_SHEEN).into_any_element()
        } else {
            sheen.animate_loop("skeleton-pulse", timing::PULSE_PERIOD, cx, |el, t| {
                // 0 -> 1 -> 0 smooth triangle wave.
                let w = 1. - (2. * t - 1.).abs();
                el.opacity(
                    opacity::SKELETON_PULSE_MIN
                        + opacity::SKELETON_PULSE_SPAN * (w * w * (3. - 2. * w)),
                )
            })
        };
        div()
            .w(px(self.width))
            .h(px(self.width * 1.5))
            .flex_none()
            .relative()
            .rounded(radius::POSTER)
            .bg(p.surface_3)
            .child(sheen)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius::POSTER)
                    .border(theme::size::HAIRLINE)
                    .border_color(p.poster_edge),
            )
    }
}
