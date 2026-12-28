//! The Settings row grid, shared by every section (and by Services).
//!
//! - [`group_label`]: an uppercase overline above a list.
//! - [`list`]: a raised panel (`surface_1`, rim) with hairlines between rows,
//!   exposed as `Role::List`.
//! - [`SettingRow`]: one row of the grid. Columns: a 32 px leading slot (a
//!   logo image or a 20 px icon), a fixed-width name column (name, optional
//!   tag and ⓘ), a status column (dot + text) and an action flush right. A
//!   *setting* row passes a [`SettingRow::control`] instead, which spans the
//!   status and action columns. Without a leading slot the name starts at
//!   the row padding (lists that hold no service rows).
//! - [`OptionCard`]: a radio card (players, themes) with a status line, an
//!   optional preview and the explanation as tooltip and description.
//! - [`banner`]: a warn/error line with one action.
//!
//! Copy rule: a row is a name, a status and at most one action. The
//! explanation goes in a tooltip (on the name, ⓘ or card), and the same text
//! is the element's accessible description, so screen readers still read it.
//! Only the status dot is coloured, except error text.
//!
//! Phone width (`SizeClass::is_compact`): the name column shrinks to its
//! content, the status shows only its dot (the text stays in the row's
//! accessible name), and a [`SettingRow::wrap`] control moves under the name.
use crate::ui::primitives::icon::Icon;
use crate::ui::primitives::pressable::ClickHandler;
use crate::ui::primitives::spinner::Spinner;
use crate::ui::primitives::tooltip::tooltip;
use crate::ui::theme::layout::settings as grid;
use crate::ui::theme::typography::caps;
use crate::ui::theme::{lighting, opacity, radius, size};
use gpui::{prelude::*, *};
use std::rc::Rc;

use super::{IconName, Pressable, StateFill, TextRole, TypeExt, Weight, s, theme};
use crate::ui::theme::Metrics;

/// What a status dot (and an attention dot or banner) says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// Ready, found, connected.
    Ok,
    /// Needs attention but works (not checked, couldn't reach).
    Warn,
    /// Broken (token rejected, missing library). Its text is error ink too.
    Error,
    /// Neutral (not connected, not found, choose…).
    Off,
    /// Work in flight (checking).
    Busy,
}
impl Tone {
    fn dot(self, p: &theme::Palette) -> Hsla {
        match self {
            Self::Ok => p.ok,
            Self::Warn => p.warn,
            Self::Error => p.err,
            Self::Off | Self::Busy => p.ink_4,
        }
    }
    fn ink(self, p: &theme::Palette) -> Hsla {
        match self {
            Self::Error => p.err,
            _ => p.ink_2,
        }
    }
}

/// A status: the dot's tone and its word(s).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Status {
    pub(crate) tone: Tone,
    pub(crate) text: SharedString,
}
impl Status {
    pub(crate) fn new(tone: Tone, text: impl Into<SharedString>) -> Self {
        Self {
            tone,
            text: text.into(),
        }
    }
}

/// The status column: dot and text; on phones only the dot. `muted` draws
/// the text in disabled ink (an unavailable option).
pub(crate) fn status_line(
    status: &Status,
    compact: bool,
    muted: bool,
    p: &theme::Palette,
    m: &Metrics,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(s::S8)
        .min_w_0()
        .child(if status.tone == Tone::Busy {
            // Work in flight: the spinner stands in for the dot.
            Spinner::new("status-busy")
                .size(grid::STATUS_SPINNER)
                .decorative(true)
                .into_any_element()
        } else {
            div()
                .flex_none()
                .size(grid::STATUS_DOT)
                .rounded(radius::PILL)
                .bg(status.tone.dot(p))
                .into_any_element()
        })
        .when(!compact, |el| {
            el.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_at(TextRole::Body, m)
                    .weight(Weight::Medium)
                    .text_color(if muted { p.ink_4 } else { status.tone.ink(p) })
                    .child(status.text.clone()),
            )
        })
}

/// The uppercase label above a list; `first` drops the space above it (the
/// first group directly under the headline).
pub(crate) fn group_label(text: &str, first: bool, p: &theme::Palette) -> Stepped {
    let label = div()
        .when(!first, |el| el.mt(grid::GROUP_TOP))
        .mb(grid::GROUP_BOTTOM)
        .text_color(p.ink_3)
        .child(caps(text));
    Stepped(TextRole::Overline, label)
}

/// A line whose text role follows the density's type step, for builders that
/// have no `App` to read the metrics from. The role is applied last, so the
/// wrapped element must not set its own weight.
#[derive(IntoElement)]
pub(crate) struct Stepped(pub(crate) TextRole, pub(crate) Div);

impl RenderOnce for Stepped {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.1.text_at(self.0, &theme::metrics(cx))
    }
}

/// A raised list of rows with hairlines between them.
pub(crate) fn list(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    rows: impl IntoIterator<Item = AnyElement>,
    p: &theme::Palette,
) -> Stateful<Div> {
    let mut list = div()
        .id(id)
        .role(Role::List)
        .aria_label(label)
        .flex()
        .flex_col()
        .rounded(radius::POPOVER)
        .bg(p.surface_1)
        .shadow(lighting::rim(p));
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            list = list.child(
                div()
                    .h(size::HAIRLINE)
                    .bg(p.ink_1.opacity(opacity::MENU_SEPARATOR)),
            );
        }
        list = list.child(row);
    }
    list
}

/// The ⓘ beside a name: shows `text` as a tooltip and carries it as the
/// accessible description.
pub(crate) fn info(
    id: impl Into<ElementId>,
    subject: &str,
    text: SharedString,
    p: &theme::Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Image)
        .aria_label(SharedString::from(format!("About {subject}")))
        .aria_description(text.clone())
        .flex_none()
        .flex()
        .items_center()
        .tooltip(tooltip(text))
        .child(
            Icon::new(IconName::Info)
                .size(grid::INFO_ICON)
                .color(p.ink_3),
        )
}

/// What sits in the leading slot.
pub(crate) enum Leading {
    Icon(IconName),
    /// An asset path (a service logo).
    Image(SharedString),
}

/// One row of the Settings grid. See the module docs.
#[derive(IntoElement)]
pub(crate) struct SettingRow {
    id: ElementId,
    leading: Option<Leading>,
    name: SharedString,
    tag: Option<SharedString>,
    tip: Option<SharedString>,
    info: Option<SharedString>,
    status: Option<Status>,
    action: Option<AnyElement>,
    control: Option<AnyElement>,
    below: Option<AnyElement>,
    open: bool,
    wrap: bool,
    tall: bool,
}

impl SettingRow {
    /// `id` must be stable across renders.
    pub(crate) fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            leading: None,
            name: name.into(),
            tag: None,
            tip: None,
            info: None,
            status: None,
            action: None,
            control: None,
            below: None,
            open: false,
            wrap: false,
            tall: false,
        }
    }
    /// A 20 px glyph in the leading slot (setting rows among service rows).
    pub(crate) fn icon(mut self, icon: IconName) -> Self {
        self.leading = Some(Leading::Icon(icon));
        self
    }
    /// A logo (asset path) in the leading slot; service rows are a touch taller.
    pub(crate) fn logo(mut self, path: impl Into<SharedString>) -> Self {
        self.leading = Some(Leading::Image(path.into()));
        self.tall = true;
        self
    }
    /// A small accent tag after the name ("In use").
    pub(crate) fn tag(mut self, tag: impl Into<SharedString>) -> Self {
        self.tag = Some(tag.into());
        self
    }
    /// Explanation as a tooltip on the name (and the row's description).
    pub(crate) fn tip(mut self, text: impl Into<SharedString>) -> Self {
        self.tip = Some(text.into());
        self
    }
    /// Explanation behind an ⓘ after the name (and the row's description).
    pub(crate) fn info(mut self, text: impl Into<SharedString>) -> Self {
        self.info = Some(text.into());
        self
    }
    pub(crate) fn status(mut self, status: Status) -> Self {
        self.status = Some(status);
        self
    }
    /// The one trailing action, flush right (a button, ⋯ menu, Connect).
    pub(crate) fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
    /// A setting's control: spans the status and action columns, right-aligned.
    pub(crate) fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }
    /// Content under the row inside the same list cell (an inline form).
    pub(crate) fn below(mut self, below: impl IntoElement) -> Self {
        self.below = Some(below.into_any_element());
        self
    }
    /// Raised (`surface_2`) while something under it is open.
    pub(crate) fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
    /// On phones, put a wide control under the name instead of beside it.
    pub(crate) fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let compact = theme::layout::window_class(window).is_compact();
        let id = self.id;
        let gridded = self.leading.is_some() && self.control.is_none();
        let wrap = self.wrap && compact;
        let mut label = self.name.to_string();
        if let Some(tag) = &self.tag {
            label = format!("{label}, {tag}");
        }
        if let Some(status) = &self.status {
            label = format!("{label}, {}", status.text);
        }
        let description = self.tip.clone().or_else(|| self.info.clone());
        let leading = self.leading.map(|leading| {
            div()
                .flex_none()
                .size(grid::LEAD_SLOT)
                .flex()
                .items_center()
                .justify_center()
                .child(match leading {
                    Leading::Icon(icon) => Icon::new(icon)
                        .size(grid::LEAD_ICON)
                        .color(p.ink_3)
                        .into_any_element(),
                    Leading::Image(path) => img(path)
                        .size(grid::LEAD_SLOT)
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                })
        });
        let name_text = div()
            .id((id.clone(), "name"))
            .flex_none()
            .text_at(TextRole::Body, &m)
            .weight(Weight::Semibold)
            .text_color(p.ink_1)
            .whitespace_nowrap()
            .child(self.name.clone())
            .when_some(self.tip.clone(), |el, tip| el.tooltip(tooltip(tip)));
        let name = div()
            .flex()
            .items_center()
            .gap(s::S8)
            .min_w_0()
            .when(gridded && !compact, |el| {
                el.w(grid::NAME_COLUMN).flex_none()
            })
            .when(!gridded || compact, |el| el.flex_none())
            .child(name_text)
            .children(self.tag.map(|tag| {
                div()
                    .flex_none()
                    .px(s::S6)
                    .rounded(radius::CHIP)
                    .bg(p.accent_wash)
                    .text_at(TextRole::Overline, &m)
                    .text_color(p.accent_text)
                    .child(caps(tag))
            }))
            .children(
                self.info
                    .map(|text| info((id.clone(), "info"), &self.name, text, &p)),
            );
        let mut row = div()
            .flex()
            .items_center()
            .when(wrap, |el| el.flex_wrap().py(s::S12))
            .gap_x(grid::COLUMN_GAP)
            .gap_y(s::S8)
            .pl(if leading.is_some() {
                grid::ROW_PAD_LEAD
            } else {
                s::S16
            })
            .pr(s::S12)
            .min_h(if self.tall {
                grid::SERVICE_ROW_MIN_HEIGHT
            } else {
                grid::ROW_MIN_HEIGHT
            })
            .children(leading)
            .child(name);
        if let Some(control) = self.control {
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .when(!wrap, |el| el.justify_end())
                    .when(wrap, |el| el.w_full().flex_none())
                    .child(control),
            );
        } else {
            row = row.child(
                div().flex_1().min_w_0().flex().children(
                    self.status
                        .as_ref()
                        .map(|s| status_line(s, compact, false, &p, &m)),
                ),
            );
        }
        row = row.children(self.action.map(|action| div().flex_none().child(action)));
        div()
            .id(id)
            .role(Role::ListItem)
            .aria_label(SharedString::from(label))
            .when_some(description, |el, text| el.aria_description(text))
            .flex()
            .flex_col()
            .when(self.open, |el| el.bg(p.surface_2).rounded(radius::POPOVER))
            .child(row)
            .children(self.below)
    }
}

/// A radio card: optional preview, a title with its radio mark, an optional
/// status line. The explanation is the tooltip and the description.
#[derive(IntoElement)]
pub(crate) struct OptionCard {
    id: ElementId,
    title: SharedString,
    selected: bool,
    disabled: bool,
    status: Option<Status>,
    preview: Option<AnyElement>,
    tip: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl OptionCard {
    pub(crate) fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            selected: false,
            disabled: false,
            status: None,
            preview: None,
            tip: None,
            on_click: None,
        }
    }
    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// Unavailable: dimmed ink, no tab stop or click; the tooltip still explains.
    pub(crate) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub(crate) fn status(mut self, status: Status) -> Self {
        self.status = Some(status);
        self
    }
    pub(crate) fn preview(mut self, preview: impl IntoElement) -> Self {
        self.preview = Some(preview.into_any_element());
        self
    }
    pub(crate) fn tip(mut self, text: impl Into<SharedString>) -> Self {
        self.tip = Some(text.into());
        self
    }
    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for OptionCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let compact = theme::layout::window_class(window).is_compact();
        let selected = self.selected;
        let name: SharedString = match &self.status {
            Some(status) => format!("{}, {}", self.title, status.text).into(),
            None => self.title.clone(),
        };
        let (fill, light) = if selected {
            (
                StateFill::fixed(p.surface_3),
                lighting::stack([
                    lighting::rim_strong(&p),
                    lighting::ring(
                        p.accent.opacity(opacity::SELECTED_EDGE_STRONG),
                        grid::CARD_RING,
                    ),
                ]),
            )
        } else {
            (
                StateFill::new(p.surface_1, p.surface_2, p.surface_3),
                lighting::rim(&p),
            )
        };
        let mark = Icon::new(if selected {
            IconName::CircleDot
        } else {
            IconName::Circle
        })
        .color(if self.disabled {
            p.ink_4
        } else if selected {
            p.accent_text
        } else {
            p.ink_3
        });
        let tip = self.tip;
        Pressable::new(self.id, Role::RadioButton)
            .name(name)
            .selected(selected)
            .disabled(self.disabled)
            .fill(fill)
            .hover_shadow(light.clone(), light)
            .on_click_rc(self.on_click)
            .when_some(tip.clone(), |el, tip| el.aria_description(tip))
            .when_some(tip, |el, tip| el.tooltip(tip))
            .w_full()
            .min_w_0()
            .p(s::S12)
            .flex()
            .flex_col()
            .gap(s::S8)
            .rounded(radius::POPOVER)
            .children(self.preview)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s::S8)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_at(TextRole::Body, &m)
                            .weight(Weight::Semibold)
                            .text_color(if self.disabled { p.ink_4 } else { p.ink_1 })
                            .child(self.title),
                    )
                    .child(mark),
            )
            .children(self.status.map(|status| {
                let status = if self.disabled {
                    Status::new(Tone::Off, status.text)
                } else {
                    status
                };
                status_line(&status, false, self.disabled, &p, &m)
                    .when(compact, |el| el.text_at(TextRole::BodySm, &m))
            }))
    }
}

/// A problem line: a warn or error wash, one sentence, one action (the
/// colour and `Role::Alert` carry the tone).
pub(crate) fn banner(
    id: impl Into<ElementId>,
    tone: Tone,
    text: impl Into<SharedString>,
    action: impl IntoElement,
    p: &theme::Palette,
    m: &Metrics,
) -> Stateful<Div> {
    let text = text.into();
    let wash = match tone {
        Tone::Error => p.err_wash,
        _ => p.warn_wash,
    };
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(text.clone())
        .flex()
        .items_center()
        .gap(s::S12)
        .pl(s::S16)
        .pr(s::S12)
        .py(s::S8)
        .rounded(radius::POPOVER)
        .bg(wash)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_at(TextRole::Body, m)
                .weight(Weight::Semibold)
                .text_color(p.ink_1)
                .child(text),
        )
        .child(div().flex_none().child(action))
}
