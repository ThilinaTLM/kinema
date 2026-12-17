//! Text-only native GPUI tooltips. The interaction owner controls lifetime.
//!
//! Lamp: a `surface_5` chip (radius 7, `lift_2`) with medium ink-1 text and
//! an optional [`Kbd`] hint for the command's shortcut. Long text wraps at
//! `TOOLTIP_MAX_WIDTH`.
use crate::{
    ui::motion::{
        Presence,
        transition::{POPUP_IN, POPUP_OUT},
    },
    ui::primitives::kbd::Kbd,
    ui::theme::layout::controls::{TOOLTIP_MAX_WIDTH, TOOLTIP_PAD_X, TOOLTIP_PAD_Y},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{lighting, palette, radius, space},
};
use gpui::{prelude::*, *};

struct Tooltip {
    text: SharedString,
    keys: Option<SharedString>,
    /// GPUI drops the view on hide, so only the enter plays.
    presence: Entity<Presence>,
}
impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tip = tooltip_chip(self.text.clone(), self.keys.clone(), cx);
        self.presence.read(cx).animate(tip, "tooltip", cx)
    }
}

/// The tooltip's chip, also mounted statically by galleries.
pub fn tooltip_chip(text: SharedString, keys: Option<SharedString>, cx: &App) -> Div {
    let p = palette(cx);
    div()
        .flex()
        .items_center()
        .gap(space::S8)
        .bg(p.surface_5)
        .rounded(radius::MENU_ROW)
        .shadow(lighting::lift_2(p))
        .px(TOOLTIP_PAD_X)
        .py(TOOLTIP_PAD_Y)
        .text(TextRole::Caption)
        .weight(Weight::Medium)
        .text_color(p.ink_1)
        // Explanations wrap instead of running across the window.
        .max_w(TOOLTIP_MAX_WIDTH)
        .child(div().min_w_0().child(text))
        .children(keys.map(Kbd::new))
}

/// Pass to `.tooltip(...)`. GPUI's default show delay is 500 ms
/// (`timing::TOOLTIP_DELAY`); hide is immediate.
pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    tooltip_keys(text, None)
}

/// [`tooltip`] with a shortcut hint such as `F5`.
pub fn tooltip_keys(
    text: impl Into<SharedString>,
    keys: Option<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        cx.new(|cx| Tooltip {
            text: text.clone(),
            keys: keys.clone(),
            presence: cx.new(|_| Presence::opened(POPUP_IN, POPUP_OUT)),
        })
        .into()
    }
}
