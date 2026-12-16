//! Dense list row: leading slot, title/subtitle, trailing slot. The highlight
//! is an inset rounded rectangle so adjacent rows never touch.
//!
//! Accessibility: `Role::ListItem` named by the title, with `selected`
//! exposed. With `on_click` the row is a [`Pressable`]: one tab stop,
//! Enter/Space activate it and its inset ring shows keyboard focus.
//! The selected row also gets a leading marker bar, so selection is not
//! colour-only. Without `on_click` it is static content.
use std::rc::Rc;

use gpui::{prelude::*, *};

use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::pressable::{ClickHandler, Pressable},
    ui::theme::typography::{TextSize, TypeExt},
    ui::theme::{metrics, palette, radius, space},
};

/// Gap between the row highlight and the container edge.
const INSET: Pixels = space::S4;

#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    leading: Option<AnyElement>,
    title: SharedString,
    subtitle: Option<SharedString>,
    subtitle_lines: usize,
    trailing: Option<AnyElement>,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl ListRow {
    /// `id` must be stable across renders: it keys hover and focus state.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            leading: None,
            title: title.into(),
            subtitle: None,
            subtitle_lines: 1,
            trailing: None,
            selected: false,
            on_click: None,
        }
    }
    /// Thumbnail, icon or index placeholder.
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }
    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }
    /// Let the subtitle wrap to this many lines (default 1, truncated with an
    /// ellipsis) before it is cut.
    pub fn subtitle_lines(mut self, lines: usize) -> Self {
        self.subtitle_lines = lines.max(1);
        self
    }
    /// Badges, duration, overflow button…
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// Makes the row focusable; Enter/Space activate it like a click.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ListRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let fill = StateFill::row(&p, self.selected);
        let min_height = if self.subtitle.is_some() {
            m.row_tall
        } else {
            m.row
        };
        let lines = self.subtitle_lines;
        let mut children: Vec<AnyElement> = Vec::new();
        if self.selected {
            children.push(
                div()
                    .absolute()
                    .left(space::S2)
                    .top(space::S8)
                    .bottom(space::S8)
                    .w(space::S2)
                    .rounded(radius::FULL)
                    .bg(p.primary)
                    .into_any_element(),
            );
        }
        if let Some(leading) = self.leading {
            children.push(div().flex_none().child(leading).into_any_element());
        }
        children.push(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text(TextSize::Base)
                        .text_color(p.foreground)
                        .truncate()
                        .child(self.title.clone()),
                )
                .when_some(self.subtitle, |el, subtitle| {
                    el.child(
                        div()
                            .text(TextSize::Sm)
                            .text_color(p.muted_foreground)
                            .when(lines <= 1, |el| el.truncate())
                            .when(lines > 1, |el| el.clamp_lines(lines))
                            .child(subtitle),
                    )
                })
                .into_any_element(),
        );
        if let Some(trailing) = self.trailing {
            children.push(div().flex_none().child(trailing).into_any_element());
        }
        let face = match self.on_click {
            Some(handler) => row_style(
                Pressable::new(self.id, Role::ListItem)
                    .name(self.title)
                    .selected(self.selected)
                    .fill(fill)
                    .on_click_rc(Some(handler)),
                min_height,
            )
            .children(children)
            .into_any_element(),
            None => row_style(div(), min_height)
                .id(self.id)
                .role(Role::ListItem)
                .aria_label(self.title)
                .aria_selected(self.selected)
                .bg(fill.rest)
                .children(children)
                .into_any_element(),
        };
        div().w_full().px(INSET).child(face)
    }
}

/// Geometry shared by static and interactive rows.
fn row_style<E: Styled>(el: E, min_height: Pixels) -> E {
    el.relative()
        .w_full()
        .min_h(min_height)
        .flex()
        .items_center()
        .gap(space::S12)
        .px(space::S8)
        .rounded(radius::MD)
}
