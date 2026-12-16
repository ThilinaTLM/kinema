//! Surface container. Lamp: a panel is a tone with a rim, never an edge:
//! `surface_1` with radius 14 and the key-light `rim` (raised cards sit on
//! `surface_2` with `lift_1`), optional hover lighting and lift.
//!
//! [`Card::new`] is static content. [`Card::interactive`] is a [`Pressable`]
//! button (named, focusable, Enter/Space activate) whose hover brightens the
//! fill and, with `hover_lift`, raises the shadow on the `HOVER` spring.
use gpui::{prelude::*, *};

use crate::{
    ui::motion::{interaction::StateFill, transition::HOVER},
    ui::primitives::pressable::{ClickHandler, Pressable},
    ui::theme::{lighting, palette, radius, transparent},
};

#[derive(IntoElement)]
pub struct Card {
    base: Div,
    children: Vec<AnyElement>,
    raised: bool,
    lift: bool,
    action: Option<(ElementId, SharedString)>,
    on_click: Option<ClickHandler>,
}

impl Card {
    pub fn new() -> Self {
        Self {
            base: div().relative().overflow_hidden(),
            children: Vec::new(),
            raised: false,
            lift: false,
            action: None,
            on_click: None,
        }
    }
    /// A focusable, clickable card named `name`. `id` must be stable across renders.
    pub fn interactive(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            action: Some((id.into(), name.into())),
            ..Self::new()
        }
    }
    /// Soft resting shadow and the raised fill; for cards floating over a surface.
    pub fn raised(mut self, raised: bool) -> Self {
        self.raised = raised;
        self
    }
    /// Raise the shadow on hover as well as brightening the fill. Only
    /// interactive cards react.
    pub fn hover_lift(mut self, lift: bool) -> Self {
        self.lift = lift;
        self
    }
    /// Activation of an [`Card::interactive`] card (pointer, Enter/Space, tap).
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Card {
    fn render(mut self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let rest_fill = if self.raised {
            p.surface_2
        } else {
            p.surface_1
        };
        let rest_shadow = if self.raised {
            lighting::stack([lighting::rim(&p), lighting::lift_1(&p)])
        } else {
            lighting::rim(&p)
        };
        let Some((id, name)) = self.action else {
            return self
                .base
                .bg(rest_fill)
                .rounded(radius::PANEL)
                .shadow(rest_shadow)
                .children(self.children)
                .into_any_element();
        };
        let mut card = Pressable::new(id, Role::Button)
            .name(name)
            .on_click_rc(self.on_click)
            .transition(HOVER)
            .fill(StateFill::hover(
                rest_fill,
                if self.lift { p.surface_3 } else { rest_fill },
            ));
        *card.style() = self.base.style().clone();
        let card = card.rounded(radius::PANEL);
        let card = if self.lift {
            // Resting shadow for a flat card is the lifted one at zero alpha.
            let mut from = lighting::lift_1(&p);
            if !self.raised {
                for shadow in &mut from {
                    shadow.color = transparent(shadow.color);
                }
            }
            card.hover_shadow(
                lighting::stack([lighting::rim(&p), from]),
                lighting::stack([lighting::rim(&p), lighting::lift_2(&p)]),
            )
        } else {
            card.shadow(rest_shadow)
        };
        card.children(self.children).into_any_element()
    }
}
