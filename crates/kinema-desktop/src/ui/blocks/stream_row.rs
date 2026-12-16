//! Stream release row: quality tile, release name with quiet tags and
//! marks, then right-aligned size and seeders. No table header, no resting
//! fill: rows sit in a `surface_1` list panel, raise to `surface_2` on hover,
//! and selection is the Lamp list rule (`surface_3` plus a glowing 3 px lamp
//! marker), never colour alone.
//!
//! The row is presentation only. [`StreamRow::build`] returns the styled
//! [`Pressable`] so the screen attaches focus (`focus_handle`), click, key
//! and context-menu behaviour without this pattern knowing about sources or
//! playback.
use crate::ui::theme::layout::controls::{LIST_MARKER, LIST_MARKER_INSET};
use crate::ui::theme::layout::detail::{STREAM_SEEDERS_WIDTH, STREAM_SIZE_WIDTH};
use gpui::{prelude::*, *};

use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::Pressable,
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{lighting, metrics, palette, radius, space},
};

/// Seeder count at which the value earns the success ink (the arrow glyph
/// and the "seeders" caption keep the meaning without color).
pub const HEALTHY_SEEDERS: u32 = 50;

pub struct StreamRow {
    id: ElementId,
    leading: Option<AnyElement>,
    title: SharedString,
    meta: Vec<AnyElement>,
    size: Option<SharedString>,
    seeders: Option<u32>,
    selected: bool,
}

impl StreamRow {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            leading: None,
            title: title.into(),
            meta: Vec::new(),
            size: None,
            seeders: None,
            selected: false,
        }
    }
    /// Usually a `QualityTile`.
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }
    /// Items on the line under the release name (tags, account marks…).
    pub fn meta(mut self, item: impl IntoElement) -> Self {
        self.meta.push(item.into_any_element());
        self
    }
    pub fn size(mut self, size: Option<impl Into<SharedString>>) -> Self {
        self.size = size.map(Into::into);
        self
    }
    pub fn seeders(mut self, seeders: Option<u32>) -> Self {
        self.seeders = seeders;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The styled, focusable row; callers add the focus handle and listeners.
    pub fn build(self, cx: &App) -> Pressable {
        let p = *palette(cx);
        let m = metrics(cx);
        let numeric = |value: AnyElement, caption: &'static str, width: Pixels| {
            div()
                .w(width)
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text(TextRole::Body)
                        .weight(Weight::Semibold)
                        .tabular()
                        .text_color(p.ink_1)
                        .child(value),
                )
                .child(
                    div()
                        .text(TextRole::Caption)
                        .text_color(p.ink_3)
                        .child(caption),
                )
        };
        let size = div()
            .child(self.size.unwrap_or_else(|| "\u{2014}".into()))
            .into_any_element();
        let seeders = match self.seeders {
            Some(n) => {
                let ink = if n >= HEALTHY_SEEDERS { p.ok } else { p.ink_2 };
                div()
                    .flex()
                    .items_center()
                    .gap(space::S4)
                    .text_color(ink)
                    .child(Icon::new(IconName::ArrowUp).size(space::S12).color(ink))
                    .child(n.to_string())
                    .into_any_element()
            }
            None => div().child("\u{2014}").into_any_element(),
        };
        let selected = self.selected;
        Pressable::new(self.id, Role::ListItem)
            .name(self.title.clone())
            .selected(selected)
            .fill(if selected {
                StateFill::fixed(p.surface_3)
            } else {
                StateFill::hover(transparent_black(), p.surface_2)
            })
            .w_full()
            .min_h(m.row_tall)
            .px(space::S12 + space::S2)
            .py(space::S12 - space::S2)
            .flex()
            .items_center()
            .gap(space::S16)
            .rounded(radius::ROW)
            .when(selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(LIST_MARKER_INSET)
                        .bottom(LIST_MARKER_INSET)
                        .w(LIST_MARKER)
                        .rounded(radius::PILL)
                        .bg(p.accent)
                        .shadow(lighting::marker(&p)),
                )
            })
            .children(self.leading.map(|leading| div().flex_none().child(leading)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(space::S4)
                    .child(
                        div()
                            .text(TextRole::Body)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .clamp_lines(2)
                            .child(self.title),
                    )
                    .when(!self.meta.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(space::S8)
                                .children(self.meta),
                        )
                    }),
            )
            .child(numeric(size, "size", STREAM_SIZE_WIDTH))
            .child(numeric(seeders, "seeders", STREAM_SEEDERS_WIDTH))
    }
}
