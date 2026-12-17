//! `Kbd`: a keycap hint ("Ctrl K", "Enter", "F5") beside a field, a menu row
//! or a tooltip. Static text, not a control: the shortcut it names is bound
//! elsewhere, so it is decorative for assistive technology (the owner's name
//! or description carries the shortcut where it matters).
use gpui::{prelude::*, *};

use crate::ui::theme::{
    layout::controls::{KBD_PAD_X, KBD_PAD_Y},
    lighting, palette, radius,
    typography::{TextRole, TypeExt, Weight},
};

/// A keycap: mono caption ink on `surface_4` with a rim.
#[derive(IntoElement)]
pub struct Kbd {
    keys: SharedString,
}

impl Kbd {
    pub fn new(keys: impl Into<SharedString>) -> Self {
        Self { keys: keys.into() }
    }
}

impl RenderOnce for Kbd {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        div()
            .flex_none()
            .flex()
            .items_center()
            .px(KBD_PAD_X)
            .py(KBD_PAD_Y)
            .rounded(radius::CHIP)
            .bg(p.surface_4)
            .shadow(lighting::rim(p))
            .text(TextRole::Caption)
            .mono()
            .weight(Weight::Medium)
            .text_color(p.ink_3)
            .child(self.keys)
    }
}
