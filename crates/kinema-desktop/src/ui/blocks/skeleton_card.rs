//! Noninteractive loading placeholder using the poster card's geometry.
//!
//! Lamp: the placeholder carries the colour of the poster it stands for
//! (its extracted artwork tint, when known) under a soft top light, with the
//! window-synced diagonal sheen of `primitives::Skeleton` instead of a grey
//! pulse, and the poster's inner edge. Static under reduced motion.
use crate::{
    ui::primitives::Skeleton,
    ui::theme::layout::poster::POSTER_ASPECT,
    ui::theme::{self, lighting, radius},
};
use gpui::{prelude::*, *};

#[derive(IntoElement)]
pub struct SkeletonCard {
    width: f32,
    tint: Option<Hsla>,
}

impl SkeletonCard {
    pub fn new(width: f32) -> Self {
        Self { width, tint: None }
    }
    /// The artwork tint of the title this placeholder stands for, if known.
    pub fn tint(mut self, tint: Option<Hsla>) -> Self {
        self.tint = tint;
        self
    }
}

impl RenderOnce for SkeletonCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = theme::palette(cx);
        let (w, h) = (px(self.width), px(self.width * POSTER_ASPECT));
        div()
            .w(w)
            .h(h)
            .flex_none()
            .relative()
            .rounded(radius::POSTER)
            .shadow(lighting::lift_1(p))
            .child(
                Skeleton::block()
                    .tint(Some(self.tint.unwrap_or(p.surface_2)))
                    .w(w)
                    .h(h),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius::POSTER)
                    .shadow(vec![
                        BoxShadow::new(Pixels::ZERO, Pixels::ZERO, p.poster_edge)
                            .spread_radius(theme::size::HAIRLINE)
                            .inset(),
                    ]),
            )
    }
}
