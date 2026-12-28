//! Playback › Player shortcuts: keycaps, one group per kind of action.
use super::*;
use crate::player_shortcuts::ShortcutEntry;
use crate::ui::primitives::kbd::Kbd;

/// The row's help.
pub(super) const INTRO: &str = "These work in the Kinema player. mpv and VLC use their own.";

/// How one reference entry is drawn: alternatives of key combinations
/// ("Space / K" → [["Space"], ["K"]], "Shift+←" → [["Shift", "←"]]), or
/// plain text for mouse gestures.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Keys<'a> {
    Caps(Vec<Vec<&'a str>>),
    Text(&'a str),
}
pub(super) fn keys(spec: &str) -> Keys<'_> {
    if spec.contains("click") {
        return Keys::Text(spec);
    }
    Keys::Caps(
        spec.split(" / ")
            .map(|combo| {
                // A lone "+" is a key, not a separator.
                if combo == "+" {
                    vec![combo]
                } else {
                    combo.split('+').filter(|key| !key.is_empty()).collect()
                }
            })
            .collect(),
    )
}

fn keycaps(entry: &ShortcutEntry, p: &theme::Palette) -> AnyElement {
    match keys(entry.keys) {
        Keys::Text(text) => {
            let line = div().text_color(p.ink_3).child(text);
            rows::Stepped(TextRole::Body, line).into_any_element()
        }
        Keys::Caps(alternatives) => {
            let mut caps = div().flex().items_center().gap(s::S4);
            for (index, combo) in alternatives.into_iter().enumerate() {
                if index > 0 {
                    caps = caps.child(rows::Stepped(
                        TextRole::Caption,
                        div().text_color(p.ink_4).child("or"),
                    ));
                }
                for key in combo {
                    caps = caps.child(Kbd::new(key));
                }
            }
            caps.into_any_element()
        }
    }
}

pub(super) fn shortcuts(compact: bool, p: &theme::Palette) -> Div {
    let groups = crate::player_shortcuts::reference_groups()
        .iter()
        .enumerate()
        .map(|(index, group)| {
            div()
                .id(("shortcut-group", index))
                .role(Role::List)
                .aria_label(group.title)
                .flex()
                .flex_col()
                .child(rows::Stepped(
                    TextRole::Overline,
                    div()
                        .mb(s::S6)
                        .text_color(p.ink_3)
                        .child(typography::caps(group.title)),
                ))
                .children(group.entries.iter().map(|entry| {
                    div()
                        .id(SharedString::from(format!("shortcut-{}", entry.label)))
                        .role(Role::ListItem)
                        .aria_label(SharedString::from(format!(
                            "{}: {}",
                            entry.label, entry.keys
                        )))
                        .min_h(theme::layout::settings::SHORTCUT_ROW)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s::S12)
                        .text_color(p.ink_2)
                        .child(div().min_w_0().child(entry.label))
                        .child(div().flex_none().child(keycaps(entry, p)))
                }))
        });
    div()
        .px(s::S16)
        .pt(s::S8)
        .pb(s::S16)
        .grid()
        .grid_cols(if compact { 1 } else { 2 })
        .gap_x(s::S32)
        .gap_y(s::S20)
        .children(groups)
}
