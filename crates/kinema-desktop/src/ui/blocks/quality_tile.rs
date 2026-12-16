//! `QualityTile`: the quality plate of a stream card, the inspector and the
//! play dock. The resolution reads first; the strongest dynamic-range flag
//! (`DV`, `HDR10+`, `HDR`) sits under it in wide capitals.
//!
//! Width is constant so titles align down a list. 4K is the brightest plate
//! (`ink_1` on `surface_4`); nothing uses the lamp, which stays for selection
//! and the primary action. An unknown resolution is an em dash, never a guess.
use crate::ui::theme::layout::streams::{
    PLATE_HEIGHT, PLATE_HEIGHT_COMPACT, PLATE_WIDTH, PLATE_WIDTH_COMPACT,
};
use crate::{
    ui::theme::typography::{TextRole, TypeExt, Weight, caps},
    ui::theme::{lighting, palette, radius},
};
use gpui::{prelude::*, *};

#[derive(IntoElement)]
pub struct QualityTile {
    resolution: Option<SharedString>,
    dynamic_range: Option<SharedString>,
    emphasized: bool,
    compact: bool,
    raised: bool,
}

impl QualityTile {
    /// `None` resolution renders an em dash rather than collapsing the column.
    pub fn new(resolution: Option<impl Into<SharedString>>) -> Self {
        Self {
            resolution: resolution.map(Into::into),
            dynamic_range: None,
            emphasized: false,
            compact: false,
            raised: false,
        }
    }
    /// HDR / DV line under the resolution.
    pub fn dynamic_range(mut self, range: Option<impl Into<SharedString>>) -> Self {
        self.dynamic_range = range.map(Into::into);
        self
    }
    /// The brightest plate (4K).
    pub fn emphasized(mut self, emphasized: bool) -> Self {
        self.emphasized = emphasized;
        self
    }
    /// The narrow-list size.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
    /// One tone up, on a hovered or selected (`surface_3`) card.
    pub fn raised(mut self, raised: bool) -> Self {
        self.raised = raised;
        self
    }
}

impl RenderOnce for QualityTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let fill = if self.raised || self.emphasized {
            p.surface_4
        } else {
            p.surface_3
        };
        let ink = if self.emphasized { p.ink_1 } else { p.ink_2 };
        let (w, h) = if self.compact {
            (PLATE_WIDTH_COMPACT, PLATE_HEIGHT_COMPACT)
        } else {
            (PLATE_WIDTH, PLATE_HEIGHT)
        };
        div()
            .w(w)
            .h(h)
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .rounded(radius::CONTROL)
            .bg(fill)
            .shadow(lighting::rim(&p))
            .child(
                div()
                    .text(TextRole::Title)
                    .weight(Weight::Bold)
                    .tabular()
                    .text_color(ink)
                    .child(self.resolution.unwrap_or_else(|| "\u{2014}".into())),
            )
            .children(self.dynamic_range.map(|range| {
                div()
                    .text(TextRole::Overline)
                    .text_color(p.ink_2)
                    .child(caps(range))
            }))
    }
}
