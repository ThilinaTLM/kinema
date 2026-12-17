//! `QualityTile`: the quality plate of a stream card, the inspector and the
//! play dock. The resolution reads first; the strongest dynamic-range flag
//! (`DV`, `HDR10+`, `HDR`) sits under it in wide capitals.
//!
//! Width is constant so titles align down a list. 4K is the brightest plate
//! (`ink_1` on `surface_4`). A *lit* plate (the selected stream card) is the
//! lamp: `accent` with `accent_ink` and its glow, so the selection reads from
//! the plate itself. An unknown resolution is an em dash, never a guess.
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
    lit: bool,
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
            lit: false,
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
    /// The lamp plate of the selected stream card.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }
}

impl RenderOnce for QualityTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let (fill, ink, range_ink) = if self.lit {
            (p.accent, p.accent_ink, p.accent_ink)
        } else if self.raised || self.emphasized {
            (
                p.surface_4,
                if self.emphasized { p.ink_1 } else { p.ink_2 },
                p.ink_2,
            )
        } else {
            (p.surface_3, p.ink_2, p.ink_2)
        };
        let light = if self.lit {
            lighting::marker(&p)
        } else {
            lighting::rim(&p)
        };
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
            .shadow(light)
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
                    .text_color(range_ink)
                    .child(caps(range))
            }))
    }
}
