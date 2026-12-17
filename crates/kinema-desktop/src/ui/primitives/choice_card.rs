//! Side-panel choice controls: a full-width [`ChoiceCard`] (radio-style, with a
//! title and a status line) and a compact [`ChoiceChip`] (label plus count).
//!
//! Both are stateless and controlled: the owner passes `selected` and reacts to
//! `on_click`. Each is its own tab stop and activates with Enter/Space.
//!
//! Accessibility: each is a [`Pressable`]: cards and tiles are
//! `RadioButton`s and chips are `RadioButton`s (or `CheckBox`es when
//! multi-select), named by their label, with `selected` exposed. `on_click`
//! receives the `ClickEvent` like every pressable. The focus ring is
//! Pressable's halo. Lamp: options are a raised tone with a rim (one step up
//! on hover); the selected one takes the `accent_wash` with lamp ink.
//! Selection is also shown by a glyph (radio dot, check, tile check) or a
//! heavier label, not by colour alone. Arrow keys between siblings are not provided: each option
//! is a separate tab stop and the owner owns the group.
use crate::ui::theme::layout::controls::CHOICE_TILE_WIDTH;
use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::pressable::{ClickHandler, Pressable},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{ControlSize, lighting, metrics, opacity, palette, radius, size, space},
};
use gpui::{prelude::*, *};
use std::rc::Rc;

/// Unselected options brighten on hover; the selected one stays put.
fn choice_fill(p: &crate::ui::theme::Palette, selected: bool) -> StateFill {
    if selected {
        StateFill::fixed(p.accent_wash)
    } else {
        StateFill::new(p.surface_3, p.surface_4, p.surface_5)
    }
}

/// Every option's key-light rim, constant across states.
fn choice_light(p: &crate::ui::theme::Palette) -> (Vec<BoxShadow>, Vec<BoxShadow>) {
    (lighting::rim(p), lighting::rim(p))
}

/// A selectable card: radio mark, title, optional one-line status.
#[derive(IntoElement)]
pub struct ChoiceCard {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl ChoiceCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            selected: false,
            on_click: None,
        }
    }
    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ChoiceCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let selected = self.selected;
        let handler = self.on_click;
        let label: SharedString = match &self.subtitle {
            Some(sub) => format!("{}, {sub}", self.title).into(),
            None => self.title.clone(),
        };
        let mark = div().size(space::S16).flex_none().child(
            Icon::new(if selected {
                IconName::CircleDot
            } else {
                IconName::Circle
            })
            .color(if selected { p.accent_text } else { p.ink_3 }),
        );
        Pressable::new(self.id, Role::RadioButton)
            .name(label)
            .selected(selected)
            .fill(choice_fill(&p, selected))
            .on_click_rc(handler)
            .w_full()
            .px(space::S12)
            .py(space::S8)
            .flex()
            .items_center()
            .gap(space::S12)
            .rounded(radius::CONTROL)
            .hover_shadow(choice_light(&p).0, choice_light(&p).1)
            .child(mark)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text(TextRole::Body)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .child(self.title),
                    )
                    .children(self.subtitle.map(|sub| {
                        div()
                            .text(TextRole::BodySm)
                            .text_color(if selected { p.accent_text } else { p.ink_3 })
                            .truncate()
                            .child(sub)
                    })),
            )
    }
}

/// A compact selectable chip: label with an optional trailing count.
#[derive(IntoElement)]
pub struct ChoiceChip {
    id: ElementId,
    label: SharedString,
    count: Option<usize>,
    selected: bool,
    multi: bool,
    on_click: Option<ClickHandler>,
}

impl ChoiceChip {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            count: None,
            selected: false,
            multi: false,
            on_click: None,
        }
    }
    /// Independent (checkbox) chip in a multi-select set; shows a check when on.
    pub fn multi(mut self) -> Self {
        self.multi = true;
        self
    }
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ChoiceChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let selected = self.selected;
        let handler = self.on_click;
        let label: SharedString = match self.count {
            Some(n) => format!("{}, {n}", self.label).into(),
            None => self.label.clone(),
        };
        Pressable::new(
            self.id,
            if self.multi {
                Role::CheckBox
            } else {
                Role::RadioButton
            },
        )
        .name(label)
        .selected(selected)
        .fill(choice_fill(&p, selected))
        .on_click_rc(handler)
        .h(m.control(ControlSize::Sm))
        .px(space::S12)
        .flex()
        .items_center()
        .justify_center()
        .gap(space::S6)
        .rounded(radius::CONTROL)
        .hover_shadow(choice_light(&p).0, choice_light(&p).1)
        .when(self.multi && selected, |el| {
            el.pl(space::S8).child(
                Icon::new(IconName::Check)
                    .size(space::S12)
                    .color(p.accent_text),
            )
        })
        .child(
            div()
                .text(TextRole::BodySm)
                .weight(if selected {
                    Weight::Semibold
                } else {
                    Weight::Medium
                })
                .text_color(if selected { p.accent_text } else { p.ink_1 })
                .child(self.label),
        )
        .children(self.count.map(|n| {
            div()
                .text(TextRole::BodySm)
                .text_color(if selected { p.accent_text } else { p.ink_3 })
                .child(n.to_string())
        }))
    }
}

/// A large, icon-led choice for popover pickers (e.g. Discover / Library):
/// glyph tile, title, a one-to-two line description and an optional meta line.
/// Selection shows an accent edge, tinted glyph and a check mark.
#[derive(IntoElement)]
pub struct ChoiceTile {
    id: ElementId,
    icon: IconName,
    title: SharedString,
    description: SharedString,
    meta: Option<SharedString>,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl ChoiceTile {
    pub fn new(
        id: impl Into<ElementId>,
        icon: IconName,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            title: title.into(),
            description: description.into(),
            meta: None,
            selected: false,
            on_click: None,
        }
    }
    pub fn meta(mut self, meta: impl Into<SharedString>) -> Self {
        self.meta = Some(meta.into());
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ChoiceTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let selected = self.selected;
        let handler = self.on_click;
        let label: SharedString = format!("{}, {}", self.title, self.description).into();
        let glyph = div()
            .size(m.toolbar_control())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::POSTER)
            .bg(if selected { p.accent_wash } else { p.surface_4 })
            .child(Icon::new(self.icon).color(if selected { p.accent_text } else { p.ink_1 }));
        Pressable::new(self.id, Role::RadioButton)
            .name(label)
            .selected(selected)
            .fill(choice_fill(&p, selected))
            .on_click_rc(handler)
            .w(CHOICE_TILE_WIDTH)
            .p(space::S12)
            .flex()
            .flex_col()
            .gap(space::S8)
            .rounded(radius::POSTER)
            .hover_shadow(choice_light(&p).0, choice_light(&p).1)
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .child(glyph)
                    .when(selected, |el| {
                        el.child(Icon::new(IconName::CircleCheck).color(p.accent_text))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S2)
                    .child(
                        div()
                            .text(TextRole::Body)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .child(self.title),
                    )
                    .child(
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_2)
                            .child(self.description),
                    ),
            )
            .children(self.meta.map(|meta| {
                div()
                    .flex()
                    .flex_col()
                    .gap(space::S4)
                    .child(
                        div()
                            .h(size::HAIRLINE)
                            .bg(p.ink_1.opacity(opacity::MENU_SEPARATOR)),
                    )
                    .child(
                        div()
                            .text(TextRole::Caption)
                            .weight(Weight::Semibold)
                            .text_color(if selected { p.accent_text } else { p.ink_3 })
                            .child(meta),
                    )
            }))
    }
}
