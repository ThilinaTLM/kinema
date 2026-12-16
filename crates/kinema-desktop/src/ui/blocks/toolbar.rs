//! Floating header primitives shared by every main-window view.
//!
//! One design language for all toolbar content (docs/architecture/ui.md "Toolbar"):
//!
//! - [`Toolbar`]: the header row with fixed slots — *leading* (context: scope,
//!   kind, back), *center* (search or nothing), *trailing* (view tools, then the
//!   global group). It owns pointer hit-testing so clicks never fall through to
//!   the page scrolling beneath, while the wheel still scrolls that page.
//! - [`Palette::glass`]: the single translucent material every header control uses, so
//!   controls stay legible over posters, hero art and either theme.
//! - [`ToolbarGroup`] + [`ToolbarDivider`]: one glass capsule holding icon
//!   buttons (back, transfers, settings, overflow).
//! - [`ToolbarChip`]: the visual face of a popover trigger — icon, label,
//!   optional count and chevron — that collapses to icon-only when narrow.
//! - [`NotificationBell`]: the bell trigger face with an unread-count badge.
//!
//! Every control is [`Metrics::toolbar_control`] tall with [`radius::LG`] corners.
use crate::ui::theme::layout::{
    browse::{SEARCH_MIN_WIDTH, SEARCH_WIDTH},
    controls,
};
use crate::{
    ui::motion::{
        interaction::{StateFill, hover_state},
        transition::FEEDBACK,
    },
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::theme::typography::{TextSize, TypeExt, Weight},
    ui::theme::{Metrics, Palette, metrics, palette, radius, size, space},
};
use gpui::{prelude::*, *};

/// Apply the header material and geometry to a control surface.
pub fn glass_surface<E: Styled>(el: E, p: &Palette, m: &Metrics) -> E {
    let (fill, _, edge) = p.glass();
    el.h(m.toolbar_control())
        .rounded(radius::LG)
        .bg(fill)
        .border(size::HAIRLINE)
        .border_color(edge)
}

/// The floating header row. Slots are laid out so the center stays centered
/// regardless of what each side holds.
#[derive(IntoElement)]
pub struct Toolbar {
    leading: Vec<AnyElement>,
    center: Option<AnyElement>,
    trailing: Vec<AnyElement>,
    /// `None` is the density's horizontal page inset.
    inset: Option<Pixels>,
    center_width: Pixels,
    center_min_width: Pixels,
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
        }
    }
    /// Horizontal inset so the row lines up with the page content beneath.
    pub fn inset(mut self, inset: Pixels) -> Self {
        self.inset = Some(inset);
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
    pub fn trailing(mut self, child: impl IntoElement) -> Self {
        self.trailing.push(child.into_any_element());
        self
    }
}
impl RenderOnce for Toolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let m = metrics(cx);
        let side = || {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(space::S8)
        };
        div()
            .id("toolbar")
            .debug_selector(|| "toolbar".into())
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(m.toolbar_height())
            .pt(m.toolbar_top())
            // The row floats over scrolling content: it must own clicks and
            // hover across its full height, but let the wheel scroll the page.
            .block_mouse_except_scroll()
            .flex()
            .items_center()
            .gap(space::S12)
            .px(self.inset.unwrap_or(m.page_inset.x))
            .child(side().children(self.leading))
            .when_some(self.center, |el, center| {
                el.child(
                    div()
                        .flex_shrink(1.)
                        .w(self.center_width)
                        .min_w(self.center_min_width)
                        .child(center),
                )
            })
            .child(side().justify_end().children(self.trailing))
    }
}

/// One glass capsule of icon controls; each control sits in an equal, centered
/// icon-target cell, with optional [`ToolbarGroup::divider`]s between sets.
#[derive(IntoElement)]
pub struct ToolbarGroup {
    children: Vec<GroupItem>,
    selector: Option<&'static str>,
}
enum GroupItem {
    Control(AnyElement),
    Divider,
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
    /// Hairline between related sets of controls.
    pub fn divider(mut self) -> Self {
        self.children.push(GroupItem::Divider);
        self
    }
    /// Test/probe selector for the capsule bounds.
    pub fn debug_selector(mut self, selector: &'static str) -> Self {
        self.selector = Some(selector);
        self
    }
}
impl ParentElement for ToolbarGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children
            .extend(elements.into_iter().map(GroupItem::Control));
    }
}
impl RenderOnce for ToolbarGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        glass_surface(div(), &p, &m)
            .when_some(self.selector, |el, selector| {
                el.debug_selector(move || selector.into())
            })
            .flex_none()
            .flex()
            .items_center()
            .gap(space::S2)
            .px(space::S2)
            .children(self.children.into_iter().map(|item| match item {
                GroupItem::Control(child) => icon_cell(child, &m).into_any_element(),
                GroupItem::Divider => ToolbarDivider.into_any_element(),
            }))
    }
}

/// Equal, centered icon-target cell.
pub fn icon_cell(child: impl IntoElement, m: &Metrics) -> Div {
    div()
        .flex_none()
        .min_w(m.icon_target)
        .h(m.icon_target)
        .flex()
        .items_center()
        .justify_center()
        .child(child)
}

/// Hairline separator between related sets inside a [`ToolbarGroup`].
#[derive(IntoElement)]
struct ToolbarDivider;
impl RenderOnce for ToolbarDivider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .w(size::HAIRLINE)
            .h(space::S16)
            .mx(space::S2)
            .bg(palette(cx).border)
    }
}

/// Visual face of a header popover trigger. Not focusable by itself: the
/// owning [`super::popover::Popover`] provides focus, keyboard and click.
#[derive(IntoElement)]
pub struct ToolbarChip {
    icon: IconName,
    label: SharedString,
    count: usize,
    open: bool,
    compact: bool,
    chevron: bool,
}
impl ToolbarChip {
    pub fn new(icon: IconName, label: impl Into<SharedString>) -> Self {
        Self {
            icon,
            label: label.into(),
            count: 0,
            open: false,
            compact: false,
            chevron: true,
        }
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
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }
}
impl RenderOnce for ToolbarChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let (rest, hover, _) = p.glass();
        let active = self.count > 0;
        let ink = if active { p.primary_text } else { p.foreground };
        let m = metrics(cx);
        let (hovered, on_hover) = hover_state("toolbar-chip", window, cx);
        // Open keeps the shared glass edge: only the fill changes, so an open
        // chip reads like a pressed header control, not a brighter outline.
        let fill = if self.open {
            StateFill::fixed(hover)
        } else {
            StateFill::hover(rest, hover)
        };
        let face = glass_surface(div(), &p, &m)
            .id("toolbar-chip")
            .on_hover(on_hover)
            .flex_none()
            .flex()
            .items_center()
            .gap(space::S6)
            .when(self.compact, |el| {
                el.min_w(m.toolbar_control()).px(space::S6).justify_center()
            })
            .when(!self.compact, |el| {
                el.pl(space::S8)
                    .pr(if self.chevron { space::S6 } else { space::S12 })
            })
            .cursor_pointer()
            .when(active && !self.open, |el| el.border_color(p.selection))
            .child(Icon::new(self.icon).color(ink))
            .when(!self.compact, |el| {
                el.child(
                    div()
                        .text(TextSize::Sm)
                        .weight(Weight::Medium)
                        .text_color(p.foreground)
                        .whitespace_nowrap()
                        .child(self.label),
                )
            })
            .when(active, |el| {
                el.child(
                    div()
                        .flex_none()
                        .min_w(space::S16)
                        .h(space::S16)
                        .px(space::S4)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(radius::XL)
                        .bg(p.primary)
                        .text(TextSize::Xs)
                        .weight(Weight::Semibold)
                        .text_color(p.primary_foreground)
                        .child(self.count.to_string()),
                )
            })
            .when(self.chevron && !self.compact, |el| {
                el.child(
                    Icon::new(if self.open {
                        IconName::ChevronUp
                    } else {
                        IconName::ChevronDown
                    })
                    .size(space::S12)
                    .color(p.muted_foreground),
                )
            });
        fill.apply(face, "toolbar-chip-fill", hovered, true, FEEDBACK, cx)
    }
}

/// Header notifications trigger face: a bell with an unread-count badge.
/// Not focusable by itself; the owning popover provides focus and clicks.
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
    /// Badge text; large counts collapse so the badge stays compact.
    pub fn badge_text(unread: usize) -> Option<String> {
        match unread {
            0 => None,
            1..=9 => Some(unread.to_string()),
            _ => Some("9+".to_owned()),
        }
    }
}
impl RenderOnce for NotificationBell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let (_, hover, _) = p.glass();
        let description = Self::description(self.unread);
        let (hovered, on_hover) = hover_state("notifications-bell", window, cx);
        let fill = if self.open {
            StateFill::fixed(hover)
        } else {
            StateFill::hover(transparent_black(), hover)
        };
        let face = div()
            .id("notifications-bell")
            .on_hover(on_hover)
            .relative()
            .size(metrics(cx).icon_target)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius::MD)
            .cursor_pointer()
            .tooltip(crate::ui::primitives::tooltip::tooltip(description))
            .child(Icon::new(IconName::Bell).color(if self.unread > 0 {
                p.foreground
            } else {
                p.muted_foreground
            }))
            .when_some(Self::badge_text(self.unread), |el, text| {
                el.child(
                    div()
                        .absolute()
                        .top(-space::S2)
                        .right(-space::S2)
                        .min_w(controls::COUNT_BADGE)
                        .h(controls::COUNT_BADGE)
                        .px(space::S2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(radius::FULL)
                        .bg(p.primary)
                        .text(TextSize::Xs)
                        .weight(Weight::Semibold)
                        .tabular()
                        .text_color(p.primary_foreground)
                        .child(text),
                )
            });
        fill.apply(face, "notifications-bell-fill", hovered, true, FEEDBACK, cx)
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
        let (_, hover, _) = p.glass();
        let description = self.description();
        let (hovered, on_hover) = hover_state("transfers-status", window, cx);
        let mut face = div()
            .id("transfers-status")
            .on_hover(on_hover)
            .relative()
            .h(metrics(cx).icon_target)
            .flex_none()
            .flex()
            .items_center()
            .gap(space::S8)
            .pl(space::S8)
            .pr(space::S12)
            .rounded(radius::MD)
            .cursor_pointer()
            .text_color(p.muted_foreground)
            .text(TextSize::Sm)
            .whitespace_nowrap()
            .aria_label(SharedString::from(description.clone()))
            .tooltip(crate::ui::primitives::tooltip::tooltip(description))
            .child(Icon::new(IconName::Transfers).color(p.muted_foreground));
        match self.summary {
            S::Idle => face = face.child("No transfers"),
            S::Serving { count } => face = face.child(format!("{count} serving")),
            S::Downloading {
                active,
                downloaded,
                total,
            } => {
                face = face.child(
                    div()
                        .text(TextSize::Sm)
                        .mono()
                        .weight(Weight::Semibold)
                        .text_color(p.foreground)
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
                        .bg(p.border)
                        .overflow_hidden()
                        .child(div().h_full().w(relative(fraction)).bg(p.primary)),
                );
            }
        }
        StateFill::hover(transparent_black(), hover).apply(
            face,
            "transfers-status-fill",
            hovered,
            true,
            FEEDBACK,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
