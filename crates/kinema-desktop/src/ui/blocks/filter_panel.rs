//! Popover body for header filters: a titled panel of labelled chip sections
//! with a single Reset and an optional footer note. Choices apply immediately,
//! so there is no Apply button; Reset is disabled when nothing is changed.
//!
//! Order the sections by weight: what decides whether something can play
//! first, then the common narrowing, then the fine detail folded into
//! [`FilterFold`]s. A fold always shows what is selected inside it, so its
//! state reads without opening it.
use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::Cluster,
    ui::primitives::button::{Button, ButtonVariant},
    ui::primitives::pressable::Pressable,
    ui::primitives::{Icon, IconName},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{palette, size, space},
};
use gpui::{prelude::*, *};
use std::rc::Rc;

type ResetHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct FilterPanel {
    title: SharedString,
    sections: Vec<FilterSection>,
    folds: Vec<FilterFold>,
    reset: Option<ResetHandler>,
    footer: Option<SharedString>,
}
impl FilterPanel {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            sections: Vec::new(),
            folds: Vec::new(),
            reset: None,
            footer: None,
        }
    }
    pub fn section(mut self, section: FilterSection) -> Self {
        self.sections.push(section);
        self
    }
    /// A folded group; folds follow every section, tight together.
    pub fn fold(mut self, fold: FilterFold) -> Self {
        self.folds.push(fold);
        self
    }
    /// Enable Reset; omit while every facet is at its default.
    pub fn on_reset(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.reset = Some(Rc::new(handler));
        self
    }
    pub fn footer(mut self, note: impl Into<SharedString>) -> Self {
        self.footer = Some(note.into());
        self
    }
}
impl RenderOnce for FilterPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let reset = self.reset;
        div()
            .w(size::POPOVER_WIDTH)
            .max_w_full()
            .flex()
            .flex_col()
            .gap(space::S16)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text(TextRole::Title)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .child(self.title),
                    )
                    .child(
                        Button::new("filter-reset", "Reset")
                            .variant(ButtonVariant::Ghost)
                            .disabled(reset.is_none())
                            .on_click(move |_, window, cx| {
                                if let Some(reset) = &reset {
                                    reset(window, cx);
                                }
                            }),
                    ),
            )
            .children(self.sections)
            .when(!self.folds.is_empty(), |el| {
                el.child(div().flex().flex_col().gap(space::S2).children(self.folds))
            })
            .children(self.footer.map(|note| {
                div()
                    .pt(space::S4)
                    .text(TextRole::BodySm)
                    .text_color(p.ink_3)
                    .child(note)
            }))
    }
}

/// One labelled facet: caption, optional hint, then wrapping chips.
#[derive(IntoElement)]
pub struct FilterSection {
    label: SharedString,
    hint: Option<SharedString>,
    children: Vec<AnyElement>,
}
impl FilterSection {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            hint: None,
            children: Vec::new(),
        }
    }
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}
impl ParentElement for FilterSection {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl RenderOnce for FilterSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        div()
            .flex()
            .flex_col()
            .gap(space::S8)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(space::S8)
                    .child(
                        div()
                            .text(TextRole::Overline)
                            .text_color(p.ink_3)
                            .child(crate::ui::theme::typography::caps(&self.label)),
                    )
                    .children(
                        self.hint.map(|hint| {
                            div().text(TextRole::BodySm).text_color(p.ink_3).child(hint)
                        }),
                    ),
            )
            .child(Cluster::new(space::S6).children(self.children))
    }
}

type FoldHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A folded group of filter sections: a full-width row (chevron, label, and
/// a summary of the selection on the right, in the lamp tone when anything
/// is selected), then its sections when open.
#[derive(IntoElement)]
pub struct FilterFold {
    id: ElementId,
    label: SharedString,
    summary: SharedString,
    active: bool,
    open: bool,
    on_toggle: Option<FoldHandler>,
    children: Vec<AnyElement>,
}
impl FilterFold {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        summary: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            summary: summary.into(),
            active: false,
            open: false,
            on_toggle: None,
            children: Vec::new(),
        }
    }
    /// Something inside is selected (the summary takes the lamp tone).
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
    pub fn on_toggle(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}
impl ParentElement for FilterFold {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl RenderOnce for FilterFold {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let toggle = self.on_toggle;
        let name = format!("{}, {}", self.label, self.summary);
        let row = Pressable::new(self.id, Role::Button)
            .name(name)
            .expanded(self.open)
            .fill(StateFill::new(
                gpui::transparent_black(),
                p.hover(p.surface_3),
                p.pressed(p.surface_3),
            ))
            .w_full()
            .h(crate::ui::theme::metrics(cx).control(crate::ui::theme::ControlSize::Md))
            .px(space::S6)
            .rounded(crate::ui::theme::radius::CONTROL)
            .flex()
            .items_center()
            .gap(space::S8)
            .child(
                Icon::new(if self.open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(space::S12)
                .color(p.ink_3),
            )
            .child(
                div()
                    .flex_1()
                    .text(TextRole::Body)
                    .weight(Weight::Semibold)
                    .text_color(p.ink_1)
                    .child(self.label),
            )
            .child(
                div()
                    .min_w_0()
                    .text(TextRole::BodySm)
                    .text_color(if self.active { p.accent_text } else { p.ink_3 })
                    .clamp_lines(1)
                    .child(self.summary),
            )
            .on_click(move |_, window, cx| {
                if let Some(toggle) = &toggle {
                    toggle(window, cx);
                }
            });
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(row)
            .when(self.open, |el| {
                el.child(
                    div()
                        .pl(space::S24)
                        .pt(space::S4)
                        .pb(space::S8)
                        .flex()
                        .flex_col()
                        .gap(space::S12)
                        .children(self.children),
                )
            })
    }
}
