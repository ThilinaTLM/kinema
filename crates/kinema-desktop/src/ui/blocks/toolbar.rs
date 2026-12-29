//! The main-window header, shared by every main-window view.
//!
//! Lamp (docs/architecture/ui.md "Toolbar"): the header is the window's
//! **title bar**: a solid `surface_1` band, `toolbar_height()` tall, with a
//! hairline separator along its bottom edge. Pages are laid out below it and
//! never scroll under it. Nothing in it is boxed in glass: the scope is a row
//! of text tabs, the kind a segmented well, search a centered well, and the
//! global tools quiet ghost icons; a vertical rule sets the window controls
//! apart from the app actions.
//!
//! - [`Toolbar`]: the header row with fixed slots: *leading* (logo, scope,
//!   kind, back), *center* (search or nothing) and *trailing* (view tools,
//!   then the global group, then the window controls).
//! - [`LogoMark`]: the lit Kinema mark at the start of the Browse header.
//! - [`ToolbarGroup`]: a quiet cluster of icon controls (no capsule).
//! - [`ToolbarChip`]: the face of a header popover trigger (Filters): a quiet
//!   small button with an accent count badge; icon-only when narrow.
//! - [`NotificationBell`]: the bell face with a lamp dot while unread.
//! - [`TransferStatus`]: the Transfers face: a glyph while idle, the rate and
//!   a thin lamp line while downloading.
use crate::ui::theme::layout::{
    browse::{SEARCH_MIN_WIDTH, SEARCH_MIN_WIDTH_FRAMED, SEARCH_WIDTH},
    controls, header,
};
use crate::{
    ui::motion::{
        interaction::{StateFill, hover_state},
        transition::FEEDBACK,
    },
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::assets::LOGO_MARK,
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{ControlSize, Metrics, lighting, metrics, palette, radius, size, space},
};
use gpui::{prelude::*, *};

use super::window_frame::{self, WindowControls};

/// How far the page below the header has scrolled, read at paint time.
pub type ScrollProbe = std::rc::Rc<dyn Fn(&App) -> Pixels>;

/// The title-bar header row. Slots are laid out so the center stays
/// centered regardless of what each side holds. It is a block in the
/// layout flow (`flex_none`, full width): put it above the page.
#[derive(IntoElement)]
pub struct Toolbar {
    leading: Vec<AnyElement>,
    center: Option<AnyElement>,
    trailing: Vec<AnyElement>,
    /// `None` is the density's horizontal page inset.
    inset: Option<Pixels>,
    center_width: Pixels,
    center_min_width: Pixels,
    center_fills: bool,
    tight: bool,
    controls: Option<WindowControls>,
    scrolled: Option<ScrollProbe>,
}
impl Default for Toolbar {
    fn default() -> Self {
        Self::new()
    }
}
impl Toolbar {
    pub fn new() -> Self {
        Self {
            leading: Vec::new(),
            center: None,
            trailing: Vec::new(),
            inset: None,
            center_width: SEARCH_WIDTH,
            center_min_width: SEARCH_MIN_WIDTH,
            center_fills: false,
            tight: false,
            controls: None,
            scrolled: None,
        }
    }
    /// The window controls drawn at the very end when the header is the
    /// window's title bar (see `window_frame`), after a vertical rule.
    pub fn window_controls(mut self, controls: WindowControls) -> Self {
        self.controls = Some(controls);
        self
    }
    /// Horizontal inset so the row lines up with the page content beneath.
    pub fn inset(mut self, inset: Pixels) -> Self {
        self.inset = Some(inset);
        self
    }
    /// The page's scroll offset: the bottom edge firms up from the resting
    /// separator to the strong rim once content is beneath the header.
    pub fn scrolled(mut self, probe: ScrollProbe) -> Self {
        self.scrolled = Some(probe);
        self
    }
    pub fn leading(mut self, child: impl IntoElement) -> Self {
        self.leading.push(child.into_any_element());
        self
    }
    pub fn center(mut self, child: impl IntoElement) -> Self {
        self.center = Some(child.into_any_element());
        self
    }
    /// Preferred and minimum center width; the center yields space when narrow.
    pub fn center_width(mut self, preferred: Pixels, min: Pixels) -> Self {
        self.center_width = preferred;
        self.center_min_width = min;
        self
    }
    /// The center takes all the width the sides leave (an open phone search).
    pub fn center_fills(mut self) -> Self {
        self.center_fills = true;
        self
    }
    /// The smallest gaps and no rule before the window controls, for a phone
    /// row whose controls would not fit otherwise.
    pub fn tight(mut self, tight: bool) -> Self {
        self.tight = tight;
        self
    }
    pub fn trailing(mut self, child: impl IntoElement) -> Self {
        self.trailing.push(child.into_any_element());
        self
    }
}

/// Strength (0..=1) of the header's bottom edge for a page scrolled by
/// `scrolled`: 0 at the top, 1 once a ramp's worth of content is beneath.
pub fn scroll_edge(scrolled: Pixels) -> f32 {
    (scrolled / header::SCROLL_EDGE_RAMP).clamp(0., 1.)
}

impl RenderOnce for Toolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let frame = window_frame::frame_kind(window, cx);
        // The title bar is the top of the window panel: follow its corners.
        let corners = window_frame::header_corners(window, cx);
        // Controls occlude the drag layer behind them: pressing one never
        // moves the window.
        let solid = |child: AnyElement| div().flex_none().occlude().child(child);
        let leading_inset = frame.leading_inset(window);
        let controls = self.controls.filter(|_| frame.draws_controls());
        let has_controls = controls.is_some() && !window.is_fullscreen();
        let tight = self.tight;
        let rule_after_trailing = has_controls && !tight && !self.trailing.is_empty();
        // Sides never shrink below their controls: the center (search)
        // yields first, down to its minimum width.
        let fills = self.center_fills;
        let side = || {
            div()
                .map(|el| if fills { el.flex_none() } else { el.flex_1() })
                .flex()
                .items_center()
        };
        let scrolled = self.scrolled;
        let edge = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let strength = scrolled.as_ref().map_or(0., |s| scroll_edge(s(cx)));
                let rest = p.separator;
                let color = if strength <= 0. {
                    rest
                } else {
                    rest.blend(p.rim_strong.opacity(strength))
                };
                window.paint_quad(fill(bounds, color));
            },
        )
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(size::HAIRLINE);
        window_frame::rounded_to_frame(div(), corners)
            .id("toolbar")
            .debug_selector(|| "toolbar".into())
            .relative()
            .flex_none()
            .w_full()
            .h(m.toolbar_height())
            .pt(m.toolbar_top())
            .pb(m.header_pad.bottom)
            .bg(p.surface_1)
            // The bar owns clicks and hover across its full height.
            .occlude()
            .flex()
            .items_center()
            .gap(if tight {
                space::S4
            } else if fills {
                space::S8
            } else {
                space::S16
            })
            .px(self.inset.unwrap_or(m.page_inset.x))
            .when(leading_inset > Pixels::ZERO, |el| el.pl(leading_inset))
            .when(frame.header_is_titlebar(), |el| {
                el.child(window_frame::DragRegion::new("toolbar-drag"))
            })
            .child(edge)
            .when(!fills || !self.leading.is_empty(), |el| {
                el.child(
                    side()
                        .gap(if tight {
                            space::S4
                        } else {
                            header::LEADING_GAP
                        })
                        .children(self.leading.into_iter().map(solid)),
                )
            })
            .when_some(self.center, |el, center| {
                el.child(
                    div()
                        .flex_shrink(1.)
                        .map(|el| {
                            if fills {
                                el.flex_1()
                            } else {
                                el.w(self.center_width)
                            }
                        })
                        .min_w(if frame.draws_controls() {
                            self.center_min_width.min(SEARCH_MIN_WIDTH_FRAMED)
                        } else {
                            self.center_min_width
                        })
                        .occlude()
                        .child(center),
                )
            })
            .child(
                side()
                    .gap(if tight { space::S2 } else { space::S8 })
                    .justify_end()
                    .children(self.trailing.into_iter().map(solid))
                    .when(rule_after_trailing, |el| el.child(ControlsRule))
                    .children(controls),
            )
    }
}

/// The vertical rule between the app actions and the window controls.
/// Decorative: no role.
#[derive(IntoElement)]
struct ControlsRule;
impl RenderOnce for ControlsRule {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = palette(cx);
        div()
            .debug_selector(|| "toolbar-controls-rule".into())
            .flex_none()
            .mx(header::CONTROLS_RULE_MARGIN)
            .w(size::HAIRLINE)
            .h(header::CONTROLS_RULE)
            .bg(p.separator)
    }
}

/// The Kinema mark lit as the lamp: the k-play glyph in `accent_ink` on an
/// `accent` tile with a top highlight and a soft glow. Decorative (the window
/// title names the app), so it carries no role.
#[derive(IntoElement, Default)]
pub struct LogoMark;
impl RenderOnce for LogoMark {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        div()
            .flex_none()
            .size(header::LOGO)
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::CONTROL)
            .bg(linear_gradient(
                160.,
                linear_color_stop(p.lamp_head, 0.),
                linear_color_stop(p.accent_lo, 1.),
            ))
            .shadow(lighting::stack([
                lighting::rim_accent(),
                lighting::glow(p.accent_glow),
            ]))
            .child(
                svg()
                    .path(LOGO_MARK)
                    .size(header::LOGO_GLYPH)
                    .text_color(p.accent_ink),
            )
    }
}

/// A quiet cluster of header icon controls. No capsule, no dividers: the
/// controls are ghost buttons that light up only when hovered.
#[derive(IntoElement)]
pub struct ToolbarGroup {
    children: Vec<AnyElement>,
    selector: Option<&'static str>,
}
impl Default for ToolbarGroup {
    fn default() -> Self {
        Self::new()
    }
}
impl ToolbarGroup {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
            selector: None,
        }
    }
    /// Test/probe selector for the cluster bounds.
    pub fn debug_selector(mut self, selector: &'static str) -> Self {
        self.selector = Some(selector);
        self
    }
}
impl ParentElement for ToolbarGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl RenderOnce for ToolbarGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .when_some(self.selector, |el, selector| {
                el.debug_selector(move || selector.into())
            })
            .flex_none()
            .flex()
            .items_center()
            .gap(header::TRAILING_GAP)
            .children(self.children)
    }
}

/// A centered icon cell as tall as a header control.
pub fn icon_cell(child: impl IntoElement, m: &Metrics) -> Div {
    div()
        .flex_none()
        .min_w(m.toolbar_control())
        .h(m.toolbar_control())
        .flex()
        .items_center()
        .justify_center()
        .child(child)
}

/// The fill of a ghost header face: ink only at rest, one tone on hover, and
/// held lit while its popover is open.
fn ghost_fill(open: bool, cx: &App) -> StateFill {
    let p = palette(cx);
    if open {
        StateFill::fixed(p.surface_3)
    } else {
        StateFill::hover(transparent_black(), p.surface_3)
    }
}

/// Visual face of a header popover trigger (Filters): a quiet small button
/// (`surface_2` and a rim) with an accent count badge. Not focusable by
/// itself: the owning [`crate::ui::primitives::popover::Popover`] provides
/// focus, keyboard and click.
#[derive(IntoElement)]
pub struct ToolbarChip {
    icon: IconName,
    label: SharedString,
    count: usize,
    open: bool,
    compact: bool,
    chevron: bool,
    glyph_caret: bool,
    text_only: bool,
}
impl ToolbarChip {
    pub fn new(icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            icon,
            label: label.into(),
            count: 0,
            open: false,
            compact: false,
            chevron: false,
            glyph_caret: false,
            text_only: false,
        }
    }
    /// No glyph: the label says it all and width is scarce (phone header).
    pub fn text_only(mut self) -> Self {
        self.text_only = true;
        self
    }
    /// Number of active (non-default) choices behind this chip; zero hides it.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }
    /// Icon-only face for narrow windows; the label stays the accessible name.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
    /// Icon-only like [`compact`](Self::compact), but keeping the caret, for
    /// a glyph that has to read as a menu.
    pub fn compact_menu(mut self) -> Self {
        self.compact = true;
        self.chevron = true;
        self.glyph_caret = true;
        self
    }
    /// A trailing caret (off by default); an icon-only face drops it.
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }
}
impl RenderOnce for ToolbarChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let height = m.control(ControlSize::Sm);
        let (hovered, on_hover) = hover_state("toolbar-chip", window, cx);
        let fill = if self.open {
            StateFill::fixed(p.surface_3)
        } else {
            StateFill::hover(p.surface_2, p.surface_3)
        };
        let caret = self.chevron && (!self.compact || self.glyph_caret);
        let face = div()
            .id("toolbar-chip")
            .on_hover(on_hover)
            .h(height)
            .flex_none()
            .flex()
            .items_center()
            .gap(controls::BUTTON_GAP_SM)
            .rounded(radius::CONTROL)
            .shadow(lighting::rim(&p))
            .cursor_pointer()
            .when(self.compact, |el| {
                el.min_w(height).px(space::S6).justify_center()
            })
            .when(!self.compact, |el| el.px(controls::BUTTON_PAD_SM))
            .when(!self.text_only, |el| {
                el.child(Icon::new(self.icon).size(m.icon_sm).color(p.ink_2))
            })
            .when(!self.compact, |el| {
                el.child(
                    div()
                        .text(TextRole::Label)
                        .weight(Weight::Semibold)
                        .text_color(p.ink_1)
                        .whitespace_nowrap()
                        .child(self.label),
                )
            })
            .when(self.count > 0, |el| {
                el.child(
                    div()
                        .flex_none()
                        .min_w(header::COUNT_BADGE)
                        .h(header::COUNT_BADGE)
                        .px(space::S4)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(radius::CHIP)
                        .bg(p.accent_wash)
                        .text(TextRole::Caption)
                        .weight(Weight::Bold)
                        .tabular()
                        .text_color(p.accent_text)
                        .child(self.count.to_string()),
                )
            })
            .when(caret, |el| {
                el.child(
                    Icon::new(if self.open {
                        IconName::ChevronUp
                    } else {
                        IconName::ChevronDown
                    })
                    .size(controls::BADGE_GLYPH)
                    .color(p.ink_3),
                )
            });
        fill.apply(face, "toolbar-chip-fill", hovered, true, FEEDBACK, cx)
    }
}

/// The lamp dot in a header button's top-right corner: something unread or
/// running behind it (the button's name says what). Its host is `relative`.
pub fn activity_dot(p: &crate::ui::theme::Palette) -> Div {
    div()
        .absolute()
        .top(header::DOT_INSET)
        .right(header::DOT_INSET)
        .size(header::DOT)
        .rounded(radius::PILL)
        .bg(p.accent)
        .shadow(vec![
            BoxShadow::new(Pixels::ZERO, Pixels::ZERO, p.canvas).spread_radius(header::DOT_RING),
            lighting::marker(p).remove(0),
        ])
}

/// Header notifications trigger face: a ghost bell with a lamp dot while
/// anything is unread (the count is in the name). Not focusable by itself;
/// the owning popover provides focus and clicks.
#[derive(IntoElement)]
pub struct NotificationBell {
    unread: usize,
    open: bool,
}
impl NotificationBell {
    pub fn new(unread: usize, open: bool) -> Self {
        Self { unread, open }
    }
    /// Accessible name and tooltip.
    pub fn description(unread: usize) -> String {
        match unread {
            0 => "Notifications".to_owned(),
            1 => "Notifications · 1 unread".to_owned(),
            n => format!("Notifications · {n} unread"),
        }
    }
}
impl RenderOnce for NotificationBell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let description = Self::description(self.unread);
        let (hovered, on_hover) = hover_state("notifications-bell", window, cx);
        let face = div()
            .id("notifications-bell")
            .on_hover(on_hover)
            .relative()
            .size(m.toolbar_control())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .tooltip(crate::ui::primitives::tooltip::tooltip(description))
            .child(Icon::new(IconName::Bell).filled(self.open).color(
                if self.unread > 0 || hovered || self.open {
                    p.ink_1
                } else {
                    p.ink_2
                },
            ))
            .when(self.unread > 0, |el| el.child(activity_dot(&p)));
        ghost_fill(self.open, cx).apply(
            face,
            "notifications-bell-fill",
            hovered,
            true,
            FEEDBACK,
            cx,
        )
    }
}

/// Decimal speed, e.g. `12.4 MB/s`.
pub fn format_rate(bytes_per_second: u64) -> String {
    const UNITS: [&str; 4] = ["B/s", "KB/s", "MB/s", "GB/s"];
    let mut value = bytes_per_second as f64;
    let mut unit = 0;
    while value >= 1000. && unit < UNITS.len() - 1 {
        value /= 1000.;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes_per_second} B/s")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// `1.4 / 4.2 GiB`: both numbers in the unit of the total.
pub fn format_progress_pair(done: u64, total: u64) -> String {
    const UNITS: [(&str, f64); 4] = [
        ("GiB", 1_073_741_824.),
        ("MiB", 1_048_576.),
        ("KiB", 1024.),
        ("B", 1.),
    ];
    let (name, size) = UNITS
        .iter()
        .copied()
        .find(|(_, size)| total as f64 >= *size)
        .unwrap_or(UNITS[3]);
    if size == 1. {
        format!("{done} / {total} B")
    } else {
        format!(
            "{:.1} / {:.1} {name}",
            done as f64 / size,
            total as f64 / size
        )
    }
}

/// Face of the Transfers popover trigger: idle, serving-only or downloading.
/// Never claims playback; it reports only held sessions and bytes moved.
/// Idle is a quiet glyph; activity adds the count or the rate, and a
/// download draws its progress as a thin lamp line under the face.
#[derive(IntoElement)]
pub struct TransferStatus {
    summary: kinema_core::transfer_rate::TransferSummary,
    bytes_per_second: u64,
    compact: bool,
}
impl TransferStatus {
    pub fn new(
        summary: kinema_core::transfer_rate::TransferSummary,
        bytes_per_second: u64,
        compact: bool,
    ) -> Self {
        Self {
            summary,
            bytes_per_second,
            compact,
        }
    }
    /// Accessible name and tooltip text.
    pub fn description(&self) -> String {
        use kinema_core::transfer_rate::TransferSummary as S;
        match self.summary {
            S::Idle => "Transfers: none".into(),
            S::Serving { count } => format!("Transfers: {count} serving"),
            S::Downloading {
                active,
                downloaded,
                total,
            } => format!(
                "Transfers: {} at {}, {active} active, {}",
                self.summary
                    .fraction()
                    .map(|f| format!("{:.0}%", f * 100.))
                    .unwrap_or_default(),
                format_rate(self.bytes_per_second),
                format_progress_pair(downloaded, total)
            ),
        }
    }
}
impl RenderOnce for TransferStatus {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use kinema_core::transfer_rate::TransferSummary as S;
        let p = *palette(cx);
        let m = metrics(cx);
        let description = self.description();
        let (hovered, on_hover) = hover_state("transfers-status", window, cx);
        let idle = matches!(self.summary, S::Idle);
        let mut face = div()
            .id("transfers-status")
            .on_hover(on_hover)
            .relative()
            .h(m.toolbar_control())
            .min_w(m.toolbar_control())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(space::S6)
            .when(!idle, |el| el.pl(space::S8).pr(space::S12))
            .rounded(radius::CONTROL)
            .cursor_pointer()
            .text_color(p.ink_2)
            .text(TextRole::Label)
            .tabular()
            .whitespace_nowrap()
            .aria_label(SharedString::from(description.clone()))
            .tooltip(crate::ui::primitives::tooltip::tooltip(description))
            .child(Icon::new(IconName::Transfers).color(if idle && !hovered {
                p.ink_2
            } else {
                p.ink_1
            }));
        match self.summary {
            S::Idle => {}
            S::Serving { count } => face = face.child(format!("{count} serving")),
            S::Downloading {
                active,
                downloaded,
                total,
            } => {
                face = face.child(
                    div()
                        .weight(Weight::Semibold)
                        .text_color(p.ink_1)
                        .child(format_rate(self.bytes_per_second)),
                );
                if !self.compact {
                    face = face.child(format!(
                        "{active} active · {}",
                        format_progress_pair(downloaded, total)
                    ));
                }
                let fraction = self.summary.fraction().unwrap_or(0.);
                face = face.child(
                    div()
                        .absolute()
                        .left(space::S8)
                        .right(space::S12)
                        .bottom(controls::INDICATOR_INSET)
                        .h(controls::INDICATOR_THICKNESS)
                        .rounded(size::HAIRLINE)
                        .bg(p.surface_4)
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded(size::HAIRLINE)
                                .bg(p.accent)
                                .shadow(lighting::marker(&p)),
                        ),
                );
            }
        }
        ghost_fill(false, cx).apply(face, "transfers-status-fill", hovered, true, FEEDBACK, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_bottom_edge_firms_up_once_content_is_beneath() {
        assert_eq!(scroll_edge(Pixels::ZERO), 0.);
        assert_eq!(scroll_edge(header::SCROLL_EDGE_RAMP / 2.), 0.5);
        assert_eq!(scroll_edge(header::SCROLL_EDGE_RAMP * 4.), 1.);
        assert_eq!(scroll_edge(-header::SCROLL_EDGE_RAMP), 0.);
    }
    #[::core::prelude::v1::test]
    fn rate_uses_decimal_units() {
        assert_eq!(format_rate(0), "0 B/s");
        assert_eq!(format_rate(950), "950 B/s");
        assert_eq!(format_rate(12_400_000), "12.4 MB/s");
        assert_eq!(format_rate(1_500), "1.5 KB/s");
    }
    #[::core::prelude::v1::test]
    fn progress_pair_shares_the_totals_unit() {
        assert_eq!(
            format_progress_pair(1_503_238_554, 4_509_715_661),
            "1.4 / 4.2 GiB"
        );
        assert_eq!(format_progress_pair(512, 2048), "0.5 / 2.0 KiB");
        assert_eq!(format_progress_pair(3, 10), "3 / 10 B");
    }
}
