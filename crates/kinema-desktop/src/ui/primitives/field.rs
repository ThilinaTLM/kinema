//! The field well shared by text inputs, search fields and selects, plus the
//! labelled [`Field`] block (label, control, hint or error).
//!
//! Lamp: a field is sunken, not outlined: the `well` tone with an inset
//! shade (`lighting::field`). Hover lifts the well a little; focus brightens
//! it to `surface_2` with a 1.5 px `accent_text` inset ring and an outer
//! glow (`lighting::field_focus`); an invalid value draws the ring in `err`.
//! The ring is inside the edge, so focus never moves layout.
use gpui::{prelude::*, *};

use crate::ui::theme::{
    Palette, lighting, palette,
    typography::{TextRole, TypeExt, Weight},
};

/// What a field shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldState {
    pub focused: bool,
    pub hovered: bool,
    pub invalid: bool,
    pub disabled: bool,
}

/// `(fill, light)` of a field in `state`.
pub fn field_look(state: FieldState, p: &Palette) -> (Hsla, Vec<BoxShadow>) {
    let fill = if state.disabled {
        p.well
    } else if state.focused {
        p.surface_2
    } else if state.hovered {
        p.well_hover
    } else {
        p.well
    };
    let light = if state.invalid && !state.disabled {
        let mut light = lighting::field(p);
        light.extend(lighting::field_invalid(p));
        light
    } else if state.focused && !state.disabled {
        lighting::field_focus(p)
    } else {
        lighting::field(p)
    };
    (fill, light)
}

/// Paint `el` as a field well in `state`.
pub fn field_chrome<E: Styled>(el: E, state: FieldState, p: &Palette) -> E {
    let (fill, light) = field_look(state, p);
    el.bg(fill).shadow(light)
}

/// A labelled form control: label above, then the control, then a quiet
/// hint or an `err` message (which replaces the hint).
#[derive(IntoElement)]
pub struct Field {
    label: SharedString,
    hint: Option<SharedString>,
    error: Option<SharedString>,
    base: Div,
    children: Vec<AnyElement>,
}

impl Field {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            hint: None,
            error: None,
            base: div(),
            children: Vec::new(),
        }
    }
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
    /// The validation message; shown instead of the hint.
    pub fn error(mut self, error: Option<SharedString>) -> Self {
        self.error = error;
        self
    }
}

impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        let (note, ink) = match (self.error, self.hint) {
            (Some(error), _) => (Some(error), p.err),
            (None, hint) => (hint, p.ink_3),
        };
        self.base
            .flex()
            .flex_col()
            .gap(crate::ui::theme::space::S6)
            .child(
                div()
                    .text(TextRole::Label)
                    .weight(Weight::Medium)
                    .text_color(p.ink_2)
                    .child(self.label),
            )
            .children(self.children)
            .when_some(note, |el, note| {
                el.child(div().text(TextRole::BodySm).text_color(ink).child(note))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn focus_brightens_and_rings_and_invalid_wins() {
        for p in [Palette::dark(), Palette::light()] {
            let rest = field_look(FieldState::default(), &p);
            assert_eq!(rest.0, p.well);
            let focus = field_look(
                FieldState {
                    focused: true,
                    ..Default::default()
                },
                &p,
            );
            assert_eq!(focus.0, p.surface_2);
            assert_eq!(focus.1, lighting::field_focus(&p));
            let invalid = field_look(
                FieldState {
                    focused: true,
                    invalid: true,
                    ..Default::default()
                },
                &p,
            );
            assert!(invalid.1.iter().any(|s| s.color == p.err && s.inset));
            let disabled = field_look(
                FieldState {
                    focused: true,
                    disabled: true,
                    ..Default::default()
                },
                &p,
            );
            assert_eq!(disabled, rest);
        }
    }
}
