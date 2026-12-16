//! Keyboard & mouse section.
use super::*;
use crate::ui::primitives::{Align, Cluster, Justify, Stack};

impl SettingsWindow {
    pub(super) fn keyboard_mouse(&self, mut body: Div, p: theme::Palette) -> Div {
        body = body.child(keyboard_mouse_reference(&p));
        body
    }
}

pub(super) fn keyboard_mouse_reference(p: &theme::Palette) -> AnyElement {
    let mut root = Stack::vertical(s::S24).child(text(
        "Reference for the embedded Kinema player only. These are not global shortcuts and do not apply to external mpv or VLC. Rebinding is not available yet.",
        p.ink_2,
    ));
    for group in crate::player_shortcuts::reference_groups() {
        let mut list = div()
            .flex()
            .flex_col()
            .border_t(size::HAIRLINE)
            .border_color(p.separator);
        for entry in group.entries {
            list = list.child(
                Cluster::new(s::S16)
                    .row_gap(s::S4)
                    .align(Align::Baseline)
                    .justify(Justify::Between)
                    .py(s::S8)
                    .border_b(size::HAIRLINE)
                    .border_color(p.separator)
                    .child(div().flex_1().min_w(s::S48 * 3.).child(entry.label))
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .weight(Weight::Medium)
                            .text_color(p.ink_2)
                            .child(entry.keys),
                    ),
            );
        }
        root = root.child(
            Stack::vertical(s::S8)
                .child(
                    div()
                        .text(TextRole::Title)
                        .weight(Weight::Semibold)
                        .child(group.title),
                )
                .child(list),
        );
    }
    root.child(
        Stack::vertical(s::S4)
            .text(TextRole::BodySm)
            .text_color(p.ink_3)
            .child(crate::player_shortcuts::FOCUS_NOTE)
            .child(crate::player_shortcuts::MEDIA_NOTE),
    )
    .into_any_element()
}
