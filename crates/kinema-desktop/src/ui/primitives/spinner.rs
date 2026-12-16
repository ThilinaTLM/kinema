//! `Spinner`: a rotating arc over a faint track ring. The arc is one SVG
//! sprite turned with `Transformation::rotate` (rasterized once, no
//! relayout); it loops phase-locked with every other spinner (`animate_loop`)
//! and stands still under reduced motion.
//!
//! Accessibility: a `ProgressIndicator` named by [`Spinner::label`]
//! (default "Loading"). Inside a busy control pass `decorative(true)`: the
//! control already says it is busy.
use std::f32::consts::TAU;

use gpui::{prelude::*, *};

use crate::{
    ui::motion::AnimateExt,
    ui::primitives::assets::{SPINNER_ARC, SPINNER_TRACK},
    ui::theme::{layout::controls, motion::timing, opacity, palette},
};

#[derive(IntoElement)]
pub struct Spinner {
    id: ElementId,
    size: Option<Pixels>,
    color: Option<Hsla>,
    label: SharedString,
    decorative: bool,
}

impl Spinner {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            size: None,
            color: None,
            label: "Loading".into(),
            decorative: false,
        }
    }
    /// Box size (default `layout::controls::SPINNER`; `SPINNER_INLINE` in
    /// controls). The arc scales with it.
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }
    /// Arc ink (default `accent`); the track is the same ink, faint.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
    /// Hidden from assistive technology (inside a busy button).
    pub fn decorative(mut self, decorative: bool) -> Self {
        self.decorative = decorative;
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(palette(cx).accent);
        let size = self.size.unwrap_or(controls::SPINNER);
        let track = color.opacity(color.a * opacity::SPINNER_TRACK);
        let arc = svg()
            .path(SPINNER_ARC)
            .absolute()
            .size_full()
            .text_color(color)
            .animate_loop(
                (self.id.clone(), "arc"),
                timing::SPIN_PERIOD,
                cx,
                |arc, t| arc.with_transformation(Transformation::rotate(radians(t * TAU))),
            );
        div()
            .id(self.id)
            .when(!self.decorative, |el| {
                el.role(Role::ProgressIndicator).aria_label(self.label)
            })
            .relative()
            .flex_none()
            .size(size)
            .child(
                svg()
                    .path(SPINNER_TRACK)
                    .absolute()
                    .size_full()
                    .text_color(track),
            )
            .child(arc)
    }
}
