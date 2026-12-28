//! The Settings rows, shared by every section and by the welcome page.
//!
//! - [`group_label`]: the title of a list, with an optional line of help.
//! - [`list`]: a raised panel (`surface_1`, rim) with hairlines between rows,
//!   exposed as `Role::List`.
//! - [`SettingRow`]: an optional 32 px leading slot (a logo or a 20 px icon),
//!   the name with one short line of help under it, a status (dot + text) and
//!   an action flush right. A *setting* row passes a [`SettingRow::control`]
//!   in place of the status and action.
//! - [`OptionCard`]: a radio card (players) with a status line.
//! - [`banner`]: a problem: what is wrong, what it means, one action.
//!
//! Copy rule: the help line is always visible, because touch and TV have no
//! hover. A tooltip or ⓘ may add detail, never something the user needs. The
//! help is also the row's accessible description. Only the status dot is
//! coloured, except error text.
//!
//! Phone width (`SizeClass::is_compact`): the status moves under the help
//! with its words, and a [`SettingRow::wrap`] control moves under the text.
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

/// Dot and text. `muted` draws the text in disabled ink (an unavailable
/// option).
pub(crate) fn status_line(status: &Status, muted: bool, p: &theme::Palette, m: &Metrics) -> Div {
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
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_at(TextRole::Body, m)
                .weight(Weight::Medium)
                .text_color(if muted { p.ink_4 } else { status.tone.ink(p) })
                .child(status.text.clone()),
        )
}

/// The title above a list. `help` is one line that explains the whole group;
/// `first` drops the space above it (the first group under the headline).
pub(crate) fn group_label(
    text: impl Into<SharedString>,
    help: Option<&'static str>,
    first: bool,
    p: &theme::Palette,
) -> Div {
    div()
        .when(!first, |el| el.mt(grid::GROUP_TOP))
        .mb(grid::GROUP_BOTTOM)
        .flex()
        .flex_col()
        .gap(s::S2)
        .child(Stepped(
            TextRole::Title,
            div().text_color(p.ink_1).child(text.into()),
        ))
        .children(help.map(|help| Stepped(TextRole::Body, div().text_color(p.ink_3).child(help))))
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
    /// A one-colour logo, drawn in the theme's ink so it shows on Light too.
    Mark(SharedString),
}

/// One row of the Settings grid. See the module docs.
#[derive(IntoElement)]
pub(crate) struct SettingRow {
    id: ElementId,
    leading: Option<Leading>,
    name: SharedString,
    tag: Option<SharedString>,
    help: Option<SharedString>,
    info: Option<SharedString>,
    status: Option<Status>,
    status_below: bool,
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
            help: None,
            info: None,
            status: None,
            status_below: false,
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
    /// A one-colour logo (asset path) in the leading slot.
    pub(crate) fn mark(mut self, path: impl Into<SharedString>) -> Self {
        self.leading = Some(Leading::Mark(path.into()));
        self.tall = true;
        self
    }
    /// A small accent tag after the name ("In use").
    pub(crate) fn tag(mut self, tag: impl Into<SharedString>) -> Self {
        self.tag = Some(tag.into());
        self
    }
    /// The line under the name: what this is, or what choosing it does.
    pub(crate) fn help(mut self, text: impl Into<SharedString>) -> Self {
        self.help = Some(text.into());
        self
    }
    /// More detail behind an ⓘ after the name. Nothing the user needs.
    pub(crate) fn info(mut self, text: impl Into<SharedString>) -> Self {
        self.info = Some(text.into());
        self
    }
    /// Keeps the status under the help at every width (long messages).
    pub(crate) fn status_below(mut self) -> Self {
        self.status_below = true;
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
    /// On phones, put a wide control under the text instead of beside it.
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
        let wrap = self.wrap && compact;
        let mut label = self.name.to_string();
        if let Some(tag) = &self.tag {
            label = format!("{label}, {tag}");
        }
        if let Some(status) = &self.status {
            label = format!("{label}, {}", status.text);
        }
        let description = self.help.clone().or_else(|| self.info.clone());
        let status_below = self.status_below || compact;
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
                    Leading::Mark(path) => svg()
                        .path(path)
                        .size(grid::LEAD_SLOT)
                        .text_color(p.ink_1)
                        .into_any_element(),
                })
        });
        let name = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s::S8)
            .child(
                div()
                    .text_at(TextRole::Body, &m)
                    .weight(Weight::Semibold)
                    .text_color(p.ink_1)
                    .child(self.name.clone()),
            )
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
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s::S2)
            .child(name)
            .children(self.help.map(|help| {
                div()
                    .text_at(TextRole::BodySm, &m)
                    .text_color(p.ink_3)
                    .child(help)
            }))
            .children(
                self.status
                    .as_ref()
                    .filter(|_| status_below)
                    .map(|status| status_line(status, false, &p, &m)),
            );
        let mut row = div()
            .flex()
            .items_center()
            .when(wrap, |el| el.flex_wrap())
            .gap_x(grid::COLUMN_GAP)
            .gap_y(s::S12)
            .py(s::S8)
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
            .child(text);
        if let Some(control) = self.control {
            row = row.child(
                div()
                    .flex_none()
                    .flex()
                    .when(wrap, |el| el.w_full())
                    .child(control),
            );
        } else {
            row = row.children(
                self.status
                    .as_ref()
                    .filter(|_| !status_below)
                    .map(|status| status_line(status, false, &p, &m)),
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

/// A radio card: a title with its radio mark and an optional status line.
/// Extra detail is the tooltip and the description.
#[derive(IntoElement)]
pub(crate) struct OptionCard {
    id: ElementId,
    title: SharedString,
    selected: bool,
    disabled: bool,
    status: Option<Status>,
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
                status_line(&status, self.disabled, &p, &m)
                    .when(compact, |el| el.text_at(TextRole::BodySm, &m))
            }))
    }
}

/// A problem on a warn or error wash (the colour and `Role::Alert` carry the
/// tone): what is wrong, what it means, and one action if there is one here.
pub(crate) fn banner(
    id: impl Into<ElementId>,
    tone: Tone,
    text: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    action: Option<AnyElement>,
    p: &theme::Palette,
    m: &Metrics,
) -> Stateful<Div> {
    let (text, detail) = (text.into(), detail.into());
    let wash = match tone {
        Tone::Error => p.err_wash,
        _ => p.warn_wash,
    };
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(text.clone())
        .aria_description(detail.clone())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(s::S12)
        .pl(s::S16)
        .pr(s::S12)
        .py(s::S12)
        .rounded(radius::POPOVER)
        .bg(wash)
        .child(
            div()
                .flex_1()
                .min_w(grid::BANNER_TEXT_MIN)
                .child(
                    div()
                        .text_at(TextRole::Body, m)
                        .weight(Weight::Semibold)
                        .text_color(p.ink_1)
                        .child(text),
                )
                .child(
                    div()
                        .text_at(TextRole::BodySm, m)
                        .text_color(p.ink_2)
                        .child(detail),
                ),
        )
        .children(action.map(|action| div().flex_none().child(action)))
}
