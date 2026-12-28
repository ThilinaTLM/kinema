//! Rounded native menus with context-menu and select adapters.
//!
//! Lamp: the panel is `surface_3` (radius 12, 5 px padding) with
//! `rim_strong` and `lift_3`; rows are 30 px (pointer) with a 15 px `ink_2`
//! glyph, 7 px corners and a `surface_5` highlight. Separators are inset 6 %
//! ink lines; a [`MenuItem::Header`] is an overline; shortcuts are
//! [`Kbd`](crate::ui::primitives::Kbd) chips; danger rows use `err` ink.
//!
//! `Menu` (this file) is the popup list; `context` attaches it to a right-click
//! or keyboard trigger; `select` is the typed compact select; `item` has the
//! plain-action constructors.
//!
//! Accessibility: the panel is `Role::Menu` named by [`Menu::label`]; rows are
//! `MenuItem` (or `MenuItemCheckBox` with a toggled state when checked), and
//! the highlighted row is reported as the active descendant because the menu
//! itself keeps keyboard focus. Submenu rows expose `expanded`; disabled rows
//! are inert and their reason is the description. Up/Down/Home/End move,
//! Enter/Space activate, Right/Left open/close a submenu, typing jumps, and
//! Esc (or an outside press) closes the menu and returns focus to the element
//! that held it before opening. The highlight is a fill; checked state also
//! shows a check glyph, so selection is not colour-only.
//!
//! Presentation: hosts place the menu with `overlay::Anchored`, passing
//! [`Menu::presentation`]. As a bottom sheet the panel fills the sheet and an
//! open submenu replaces its parent list (Left returns).
//!
//! A window-keyed registry owns only a weak reference: opening a context menu
//! dismisses the previous one without keeping an unmounted trigger alive.
use crate::ui::theme::layout::controls;
use crate::{
    ui::motion::{
        Axis, Closed, Presence, SmoothWheel,
        transition::{POPUP_IN, POPUP_OUT, SHEET},
    },
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::kbd::Kbd,
    ui::primitives::overlay::{self, Presentation},
    ui::primitives::tooltip::tooltip,
    ui::theme::typography::{TextRole, TypeExt, Weight, caps},
    ui::theme::{ControlSize, metrics, opacity, palette, radius, size, space},
};
use gpui::{prelude::*, *};
use std::{rc::Rc, time::Instant};

pub type MenuHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Action callbacks use the same application commands as toolbar buttons.
/// Build actions with [`MenuItem::action`] and its modifiers.
#[derive(Clone)]
pub enum MenuItem {
    Action {
        label: SharedString,
        shortcut: Option<SharedString>,
        icon: Option<IconName>,
        disabled_reason: Option<SharedString>,
        checked: bool,
        /// Destructive: `err` ink and glyph.
        danger: bool,
        handler: MenuHandler,
    },
    /// A non-interactive overline naming the group below (e.g. the title a
    /// context menu acts on).
    Header(SharedString),
    Separator,
    Submenu {
        label: SharedString,
        items: Vec<MenuItem>,
    },
}
impl MenuItem {
    /// A plain action; refine it with the modifiers below.
    pub fn action(
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::Action {
            label: label.into(),
            shortcut: None,
            icon: None,
            disabled_reason: None,
            checked: false,
            danger: false,
            handler: Rc::new(handler),
        }
    }
    fn map_action(
        mut self,
        f: impl FnOnce(
            &mut Option<SharedString>,
            &mut Option<IconName>,
            &mut Option<SharedString>,
            &mut bool,
            &mut bool,
        ),
    ) -> Self {
        if let Self::Action {
            shortcut,
            icon,
            disabled_reason,
            checked,
            danger,
            ..
        } = &mut self
        {
            f(shortcut, icon, disabled_reason, checked, danger);
        }
        self
    }
    /// Keyboard hint drawn as a key chip at the row's end.
    pub fn shortcut(self, keys: impl Into<SharedString>) -> Self {
        let keys = keys.into();
        self.map_action(|shortcut, _, _, _, _| *shortcut = Some(keys))
    }
    pub fn icon(self, glyph: IconName) -> Self {
        self.map_action(|_, icon, _, _, _| *icon = Some(glyph))
    }
    pub fn checked(self, on: bool) -> Self {
        self.map_action(|_, _, _, checked, _| *checked = on)
    }
    /// Destructive command: `err` ink and glyph.
    pub fn danger(self, on: bool) -> Self {
        self.map_action(|_, _, _, _, danger| *danger = on)
    }
    /// Unavailable, with the reason as tooltip and description; `None`
    /// keeps the action enabled.
    pub fn disabled_because(self, reason: Option<SharedString>) -> Self {
        self.map_action(|_, _, disabled, _, _| *disabled = reason)
    }
    fn label(&self) -> Option<&str> {
        match self {
            Self::Action { label, .. } | Self::Submenu { label, .. } => Some(label),
            Self::Separator | Self::Header(_) => None,
        }
    }
    fn disabled_text(&self) -> Option<SharedString> {
        match self {
            Self::Action {
                disabled_reason, ..
            } => disabled_reason.clone(),
            _ => None,
        }
    }
    fn enabled(&self) -> bool {
        matches!(
            self,
            Self::Action {
                disabled_reason: None,
                ..
            } | Self::Submenu { .. }
        )
    }
}

/// Pure keyboard policy. Separators and unavailable commands are never selected.
#[derive(Default, Debug)]
pub struct MenuNavigation {
    pub selected: Option<usize>,
    prefix: String,
}
impl MenuNavigation {
    pub fn step(&mut self, items: &[MenuItem], forward: bool) {
        if items.is_empty() {
            self.selected = None;
            return;
        }
        let len = items.len();
        let start = self.selected.unwrap_or(if forward { len - 1 } else { 0 });
        self.selected = (1..=len)
            .map(|n| {
                if forward {
                    (start + n) % len
                } else {
                    (start + len - n) % len
                }
            })
            .find(|&i| items[i].enabled());
        self.prefix.clear();
    }
    /// Pointer hover owns the single highlight and the keyboard index, so
    /// arrows continue from the hovered row. Returns whether anything changed.
    pub fn hover(&mut self, items: &[MenuItem], index: usize) -> bool {
        if !items.get(index).is_some_and(MenuItem::enabled) || self.selected == Some(index) {
            return false;
        }
        self.selected = Some(index);
        self.prefix.clear();
        true
    }
    pub fn edge(&mut self, items: &[MenuItem], last: bool) {
        self.selected = if last {
            items.iter().rposition(MenuItem::enabled)
        } else {
            items.iter().position(MenuItem::enabled)
        };
        self.prefix.clear();
    }
    pub fn type_ahead(&mut self, items: &[MenuItem], text: &str, reset: bool) {
        if reset {
            self.prefix.clear();
        }
        self.prefix.push_str(&text.to_lowercase());
        let find = |prefix: &str| {
            let len = items.len();
            (1..=len)
                .map(|n| (self.selected.unwrap_or(len.saturating_sub(1)) + n) % len)
                .find(|&i| {
                    items[i].enabled()
                        && items[i]
                            .label()
                            .is_some_and(|s| s.to_lowercase().starts_with(prefix))
                })
        };
        if let Some(i) = find(&self.prefix) {
            self.selected = Some(i);
        } else {
            self.prefix = text.to_lowercase();
            self.selected = find(&self.prefix);
        }
    }
}

/// Focus-owning menu. Subscribe to `DismissEvent` to remove the overlay.
pub struct Menu {
    items: Vec<MenuItem>,
    nav: MenuNavigation,
    submenu: Option<usize>,
    parent_selection: Option<usize>,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    label: SharedString,
    last_type: Option<Instant>,
    presence: Entity<Presence>,
    presentation: Presentation,
    scroll: ScrollHandle,
    child_scroll: ScrollHandle,
    wheel: SmoothWheel,
    child_wheel: SmoothWheel,
    pinned: bool,
    _window_subscriptions: Vec<Subscription>,
}
impl EventEmitter<DismissEvent> for Menu {}
impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Menu {
    /// Accessible name of the menu (default "Menu").
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
    /// Stay open: outside presses, Esc, window changes and chosen actions
    /// never dismiss it. For specimen galleries that show an open menu in
    /// flow; the host decides where focus goes after creating it.
    pub fn pinned(mut self) -> Self {
        self.pinned = true;
        self
    }
    /// Opened by pointer: nothing is highlighted until the pointer or an arrow
    /// key picks a row. Keyboard opening (the default) highlights the first
    /// enabled (or checked) row.
    pub fn opened_by_pointer(mut self, pointer: bool) -> Self {
        if pointer {
            self.nav.selected = None;
        }
        self
    }
    /// Capture focus and open a menu, presented for the window
    /// (`overlay::presentation`: anchored on desktop). Nested submenu entries
    /// beyond one level are omitted; callers should keep the shared model at
    /// one submenu level.
    pub fn new(items: Vec<MenuItem>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let presentation = overlay::presentation(window, cx);
        Self::presented(items, presentation, window, cx)
    }
    /// [`Menu::new`] with a forced presentation.
    pub fn presented(
        items: Vec<MenuItem>,
        presentation: Presentation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let items = items
            .into_iter()
            .map(|item| match item {
                MenuItem::Submenu { label, mut items } => {
                    items.retain(|item| !matches!(item, MenuItem::Submenu { .. }));
                    MenuItem::Submenu { label, items }
                }
                item => item,
            })
            .collect::<Vec<_>>();
        let focus = cx.focus_handle();
        let previous = window.focused(cx);
        focus.focus(window, cx);
        let mut nav = MenuNavigation::default();
        nav.edge(&items, false);
        if let Some(index) = items.iter().position(|item| {
            matches!(
                item,
                MenuItem::Action {
                    checked: true,
                    disabled_reason: None,
                    ..
                }
            )
        }) {
            nav.selected = Some(index);
        }
        let presence = cx.new(|_| match presentation {
            Presentation::Anchored => Presence::opened(POPUP_IN, POPUP_OUT),
            Presentation::BottomSheet => Presence::opened(SHEET, SHEET),
        });
        let initial_size = window.viewport_size();
        let mut was_active = window.is_window_active();
        Self {
            items,
            nav,
            submenu: None,
            parent_selection: None,
            focus,
            previous,
            label: "Menu".into(),
            last_type: None,
            presence: presence.clone(),
            presentation,
            scroll: ScrollHandle::new(),
            child_scroll: ScrollHandle::new(),
            wheel: SmoothWheel::new(),
            child_wheel: SmoothWheel::new(),
            pinned: false,
            _window_subscriptions: vec![
                cx.observe(&presence, |_, _, cx| cx.notify()),
                cx.subscribe(&presence, |_, _, _: &Closed, cx| cx.emit(DismissEvent)),
                cx.observe_window_bounds(window, move |this, window, cx| {
                    if window.viewport_size() != initial_size {
                        this.dismiss(window, cx);
                    }
                }),
                cx.observe_window_activation(window, move |this, window, cx| {
                    let active = window.is_window_active();
                    if was_active && !active {
                        this.dismiss(window, cx);
                    }
                    was_active = active;
                }),
            ],
        }
    }
    /// How hosts present this menu (pass it to `overlay::Anchored`).
    pub fn presentation(&self) -> Presentation {
        self.presentation
    }
    fn active_items(&self) -> &[MenuItem] {
        if let Some(i) = self.submenu
            && let MenuItem::Submenu { items, .. } = &self.items[i]
        {
            return items;
        }
        &self.items
    }
    /// Open and accepting input (not playing its exit).
    pub fn is_open(&self, cx: &App) -> bool {
        self.presence.read(cx).is_open()
    }
    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pinned || !self.is_open(cx) {
            return;
        }
        if let Some(previous) = &self.previous {
            previous.focus(window, cx);
        }
        // `DismissEvent` follows once the exit has played.
        self.presence.update(cx, |presence, cx| presence.close(cx));
        cx.notify();
    }
    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open(cx) {
            return;
        }
        let Some(i) = self.nav.selected else {
            return;
        };
        match self.active_items()[i].clone() {
            MenuItem::Action {
                disabled_reason: None,
                handler,
                ..
            } => {
                self.dismiss(window, cx);
                handler(window, cx);
            }
            MenuItem::Submenu { items, .. } if self.submenu.is_none() => {
                self.parent_selection = self.nav.selected;
                self.submenu = Some(i);
                self.nav.edge(&items, false);
                cx.notify();
            }
            _ => {}
        }
    }
    /// Back to the parent list, on the entry that opened the submenu.
    fn leave_submenu(&mut self) {
        self.submenu = None;
        self.nav.selected = self.parent_selection;
    }
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open(cx) {
            return;
        }
        let items = self.active_items().to_vec();
        match event.keystroke.key.as_str() {
            "up" => self.nav.step(&items, false),
            "down" => self.nav.step(&items, true),
            "home" => self.nav.edge(&items, false),
            "end" => self.nav.edge(&items, true),
            "enter" | "space" => self.activate(window, cx),
            "right" => {
                if self
                    .nav
                    .selected
                    .is_some_and(|i| matches!(items[i], MenuItem::Submenu { .. }))
                {
                    self.activate(window, cx);
                }
            }
            "left" if self.submenu.is_some() => self.leave_submenu(),
            "escape" => self.dismiss(window, cx),
            _ => {
                if !event.keystroke.modifiers.control
                    && !event.keystroke.modifiers.platform
                    && !event.keystroke.modifiers.alt
                    && let Some(text) = &event.keystroke.key_char
                    && !text.chars().any(char::is_control)
                {
                    let now = Instant::now();
                    self.nav.type_ahead(
                        &items,
                        text,
                        self.last_type.is_none_or(|t| {
                            now.duration_since(t)
                                > crate::ui::theme::motion::timing::TYPEAHEAD_RESET
                        }),
                    );
                    self.last_type = Some(now);
                } else {
                    return;
                }
            }
        }
        if let Some(index) = self.nav.selected {
            if self.submenu.is_some() {
                self.child_scroll.scroll_to_item(index);
            } else {
                self.scroll.scroll_to_item(index);
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
}
impl Menu {
    fn panel(
        &self,
        items: &[MenuItem],
        child: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = *palette(cx);
        let m = metrics(cx);
        let (scroll, wheel) = if child {
            (&self.child_scroll, &self.child_wheel)
        } else {
            (&self.scroll, &self.wheel)
        };
        let probe = wheel.probe(scroll);
        let wheel = wheel.listener(scroll, Axis::Y, window, cx);
        let max = overlay::max_size(window.viewport_size());
        let mut panel = overlay::surface(self.presentation, window, cx)
            .id(if child { "submenu-panel" } else { "menu-panel" })
            .when(self.presentation == Presentation::Anchored, |panel| {
                panel
                    .min_w(controls::MENU_MIN_WIDTH)
                    .max_w(max.width)
                    .max_h(max.height.max(m.row))
            })
            .overflow_y_scroll()
            .track_scroll(scroll)
            .on_scroll_wheel(wheel)
            .occlude()
            .role(Role::Menu)
            .aria_label(self.label.clone())
            .p(controls::MENU_PAD)
            .text(TextRole::Body)
            .weight(Weight::Medium)
            .text_color(p.ink_1);
        // A submenu replaces its parent in a sheet, so it needs a way back that
        // is not a key.
        if child
            && self.presentation == Presentation::BottomSheet
            && let Some(MenuItem::Submenu { label, .. }) =
                self.submenu.and_then(|index| self.items.get(index))
        {
            panel = panel.child(
                div()
                    .id("menu-back")
                    .role(Role::MenuItem)
                    .aria_label(SharedString::from(format!("Back from {label}")))
                    .h(m.menu_row)
                    .flex()
                    .items_center()
                    .gap(controls::MENU_ROW_GAP)
                    .px(controls::MENU_ROW_PAD_X)
                    .rounded(radius::MENU_ROW)
                    .text_color(p.ink_2)
                    .child(
                        Icon::new(IconName::ArrowLeft)
                            .size(controls::MENU_GLYPH)
                            .color(p.ink_2),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.leave_submenu();
                        cx.stop_propagation();
                        cx.notify();
                    })),
            );
        }
        for (i, item) in items.iter().enumerate() {
            match item {
                MenuItem::Separator => {
                    panel = panel.child(
                        div()
                            .h(size::HAIRLINE)
                            .mx(controls::MENU_ROW_PAD_X)
                            .my(controls::MENU_SEPARATOR_Y)
                            .bg(p.ink_1.opacity(opacity::MENU_SEPARATOR)),
                    );
                    continue;
                }
                MenuItem::Header(label) => {
                    panel = panel.child(
                        div()
                            .px(controls::MENU_ROW_PAD_X)
                            .pt(controls::MENU_HEADER_TOP)
                            .pb(controls::MENU_HEADER_BOTTOM)
                            .text(TextRole::Overline)
                            .text_color(p.ink_3)
                            .truncate()
                            .child(caps(label)),
                    );
                    continue;
                }
                _ => {}
            }
            let enabled = item.enabled();
            let selected = if child || self.submenu.is_none() {
                self.nav.selected == Some(i)
            } else {
                self.parent_selection == Some(i)
            };
            let danger = matches!(item, MenuItem::Action { danger: true, .. });
            let ink = if !enabled {
                p.ink_4
            } else if danger {
                p.err
            } else {
                p.ink_1
            };
            let glyph_ink = if !enabled {
                p.ink_4
            } else if danger {
                p.err
            } else {
                p.ink_2
            };
            let (role, checked, expanded) = match item {
                MenuItem::Action { checked: true, .. } => (Role::MenuItemCheckBox, true, None),
                MenuItem::Submenu { .. } => (Role::MenuItem, false, Some(self.submenu == Some(i))),
                _ => (Role::MenuItem, false, None),
            };
            let mut row = div()
                .id(i)
                .role(role)
                .aria_label(SharedString::from(
                    item.label().unwrap_or_default().to_owned(),
                ))
                .when(checked, |el| el.aria_toggled(Toggled::True))
                .when_some(expanded, |el, open| el.aria_expanded(open))
                .when(selected, |el| el.aria_active_descendant())
                .when_some(item.disabled_text(), |el, reason| {
                    el.aria_description(reason)
                })
                .h(m.menu_row)
                .flex()
                .items_center()
                .gap(controls::MENU_ROW_GAP)
                .px(controls::MENU_ROW_PAD_X)
                .rounded(radius::MENU_ROW)
                .text_color(ink)
                .when(enabled, |row| {
                    row.on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if !child && this.submenu.is_some_and(|open| open != i) {
                            this.submenu = None;
                            this.nav.selected = None;
                        }
                        let items = if child {
                            this.active_items().to_vec()
                        } else {
                            this.items.clone()
                        };
                        if (child || this.submenu.is_none()) && this.nav.hover(&items, i) {
                            cx.notify();
                        }
                    }))
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    if enabled {
                        if !child {
                            this.submenu = None;
                        }
                        this.nav.selected = Some(i);
                        this.activate(window, cx);
                    }
                    cx.stop_propagation();
                }));
            match item {
                MenuItem::Action {
                    label,
                    shortcut,
                    icon,
                    checked,
                    disabled_reason,
                    ..
                } => {
                    row = row
                        .child(div().w(controls::MENU_GLYPH).flex_none().when(
                            *checked || icon.is_some(),
                            |d| {
                                d.child(
                                    Icon::new(if *checked {
                                        IconName::Check
                                    } else {
                                        icon.unwrap_or(IconName::Check)
                                    })
                                    .size(controls::MENU_GLYPH)
                                    .color(
                                        if *checked && enabled {
                                            p.accent_text
                                        } else {
                                            glyph_ink
                                        },
                                    ),
                                )
                            },
                        ))
                        .child(div().flex_1().min_w_0().truncate().child(label.clone()));
                    if let Some(shortcut) = shortcut {
                        row = row.child(Kbd::new(shortcut.clone()));
                    }
                    if let Some(reason) = disabled_reason {
                        row = row
                            .tooltip(tooltip(reason.clone()))
                            .tooltip_show_delay(crate::ui::theme::motion::timing::TOOLTIP_DELAY);
                    }
                }
                MenuItem::Submenu { label, .. } => {
                    row = row
                        .child(div().w(controls::MENU_GLYPH).flex_none())
                        .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                        .child(
                            Icon::new(IconName::ChevronRight)
                                .size(controls::MENU_GLYPH)
                                .color(glyph_ink),
                        );
                }
                MenuItem::Separator | MenuItem::Header(_) => unreachable!(),
            }
            let row = row.when(selected, |row| row.bg(p.surface_5));
            panel = panel.child(row);
        }
        // Last, so `scroll_to_item` counts only the items.
        panel.child(probe)
    }
}
/// A column as tall as the menu, in which a long list shrinks and scrolls and
/// a short one keeps its height.
fn fit(list: Stateful<Div>, sheet: bool) -> Div {
    div()
        .flex()
        .flex_col()
        .when(sheet, |el| el.w_full())
        .child(list.min_h_0())
}
impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = self.presentation == Presentation::BottomSheet;
        let submenu = self.submenu.and_then(|index| match &self.items[index] {
            MenuItem::Submenu { items, .. } => Some(items),
            _ => None,
        });
        let mut panel = div()
            .id("menu")
            .key_context("KinemaMenu")
            .track_focus(&self.focus)
            .flex()
            .when(sheet, |panel| panel.w_full())
            // The room `Anchored` found beside the trigger; the lists shrink
            // to it and scroll.
            .min_h_0()
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.dismiss(window, cx)));
        // A sheet has room for one list: an open submenu replaces its parent.
        if !(sheet && submenu.is_some()) {
            panel = panel.child(fit(self.panel(&self.items, false, window, cx), sheet));
        }
        if let Some(items) = submenu {
            panel = panel.child(fit(self.panel(items, true, window, cx), sheet));
        }
        self.presence.read(cx).animate(panel, "menu", cx)
    }
}

mod context;
mod item;
mod select;

pub use context::{ContextMenu, ContextMenuExt, bind_keys};
pub use item::{menu_item, menu_item_icon};
pub use select::{Select, SelectEvent};

#[cfg(test)]
mod tests {
    use super::*;
    fn action(label: &str, disabled: bool) -> MenuItem {
        MenuItem::action(label.to_owned(), |_, _| {})
            .disabled_because(disabled.then(|| "Unavailable".into()))
    }
    #[::core::prelude::v1::test]
    fn hover_sets_single_index_and_arrows_continue() {
        let items = vec![
            action("Alpha", false),
            MenuItem::Separator,
            action("Blocked", true),
            action("Beta", false),
            action("Gamma", false),
        ];
        let mut nav = MenuNavigation::default();
        assert!(nav.hover(&items, 3));
        assert_eq!(nav.selected, Some(3));
        assert!(!nav.hover(&items, 3), "unchanged hover does not repaint");
        assert!(!nav.hover(&items, 1), "separators never highlight");
        assert!(!nav.hover(&items, 2), "disabled rows never highlight");
        assert_eq!(nav.selected, Some(3));
        nav.step(&items, true);
        assert_eq!(nav.selected, Some(4));
        assert!(nav.hover(&items, 0));
        nav.step(&items, true);
        assert_eq!(nav.selected, Some(3));
    }
    #[::core::prelude::v1::test]
    fn navigation_skips_and_wraps() {
        let items = vec![
            MenuItem::Separator,
            action("Alpha", false),
            action("Blocked", true),
            action("Beta", false),
        ];
        let mut nav = MenuNavigation::default();
        nav.step(&items, true);
        assert_eq!(nav.selected, Some(1));
        nav.step(&items, false);
        assert_eq!(nav.selected, Some(3));
        nav.step(&items, true);
        assert_eq!(nav.selected, Some(1));
        nav.edge(&items, true);
        assert_eq!(nav.selected, Some(3));
        nav.edge(&items, false);
        assert_eq!(nav.selected, Some(1));
    }
    #[::core::prelude::v1::test]
    fn type_ahead_and_empty() {
        let items = vec![
            action("Alpine", false),
            action("Alpha", true),
            action("Beta", false),
            action("Almond", false),
        ];
        let mut nav = MenuNavigation::default();
        nav.type_ahead(&items, "a", true);
        assert_eq!(nav.selected, Some(0));
        nav.type_ahead(&items, "l", false);
        assert_eq!(nav.selected, Some(3));
        nav.type_ahead(&items, "b", true);
        assert_eq!(nav.selected, Some(2));
        nav.step(&[], true);
        assert_eq!(nav.selected, None);
        nav.type_ahead(&[], "z", true);
        assert_eq!(nav.selected, None);
    }
    #[::core::prelude::v1::test]
    fn all_disabled_has_no_selection() {
        let mut nav = MenuNavigation::default();
        let items = vec![MenuItem::Separator, action("No", true)];
        nav.step(&items, false);
        assert_eq!(nav.selected, None);
        nav.type_ahead(&items, "n", true);
        assert_eq!(nav.selected, None);
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    use super::context::OpenMenus;
    use super::*;
    use core::prelude::v1::test;
    use std::cell::Cell;

    struct ContextFixture {
        root: FocusHandle,
        target: FocusHandle,
        next: FocusHandle,
    }
    impl Render for ContextFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("fixture")
                .track_focus(&self.root)
                .child(
                    div()
                        .id("target")
                        .track_focus(&self.target)
                        .child("Target")
                        .context_menu("context-target", |_, _| vec![]),
                )
                .child(div().id("next").track_focus(&self.next).child("Next"))
        }
    }

    #[gpui::test]
    fn context_adapter_has_one_tab_stop_and_preserves_keyboard_target(cx: &mut TestAppContext) {
        let handle = cx.add_window(|window, cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
            bind_keys(cx);
            let root = cx.focus_handle().tab_stop(false);
            root.focus(window, cx);
            ContextFixture {
                root,
                target: cx.focus_handle().tab_stop(true),
                next: cx.focus_handle().tab_stop(true),
            }
        });
        let Ok((target, next)) = handle.update(cx, |fixture, _, _| {
            (fixture.target.clone(), fixture.next.clone())
        }) else {
            panic!("fixture handles unavailable");
        };
        let navigation = cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
            assert!(
                target.is_focused(window),
                "Tab must reach the child, not its adapter"
            );
            window.focus_next(cx);
            assert!(
                next.is_focused(window),
                "Target must have exactly one tab stop"
            );
            window.focus_prev(cx);
            assert!(target.is_focused(window));
        });
        assert!(navigation.is_ok(), "tab navigation failed: {navigation:?}");
        cx.simulate_keystrokes(handle.into(), "shift-f10");
        let opened = cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            assert!(!target.is_focused(window));
            assert!(
                cx.global::<OpenMenus>()
                    .0
                    .contains_key(&window.window_handle().window_id()),
                "Focused descendant must inherit the context binding"
            );
        });
        assert!(opened.is_ok(), "context menu update failed: {opened:?}");
        cx.simulate_keystrokes(handle.into(), "escape");
        let returned = cx.update_window(handle.into(), |_, window, _| {
            assert!(target.is_focused(window))
        });
        assert!(returned.is_ok(), "return to child failed: {returned:?}");
    }

    #[gpui::test]
    fn bounds_change_dismisses_menu(cx: &mut TestAppContext) {
        let handle = cx.add_window(|window, cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
            Menu::new(vec![], window, cx)
        });
        cx.run_until_parked();
        cx.simulate_window_resize(handle.into(), size(px(640.), px(480.)));
        cx.run_until_parked();
        let dismissed = handle.update(cx, |menu, _, cx| assert!(!menu.is_open(cx)));
        assert!(dismissed.is_ok(), "menu update failed: {dismissed:?}");
    }

    #[gpui::test]
    fn window_deactivation_dismisses_menu(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
            ContextFixture {
                root: cx.focus_handle(),
                target: cx.focus_handle().tab_stop(true),
                next: cx.focus_handle().tab_stop(true),
            }
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        // Open after initial window setup/bounds notifications have settled,
        // as a user-opened menu would be.
        let menu = cx.update(|window, cx| cx.new(|cx| Menu::new(vec![], window, cx)));
        cx.update(|_, cx| assert!(menu.read(cx).is_open(cx)));
        cx.deactivate_window();
        cx.update(|_, cx| assert!(!menu.read(cx).is_open(cx)));
    }

    #[gpui::test]
    fn opening_and_dismissal_restore_focus(cx: &mut TestAppContext) {
        let handle = cx.add_window(|window, cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
            let previous = cx.focus_handle();
            previous.focus(window, cx);
            Menu::new(vec![], window, cx)
        });
        let dismissed = Rc::new(Cell::new(0));
        let subscription = cx.update(|cx| {
            let count = dismissed.clone();
            let Ok(menu) = handle.root(cx) else {
                panic!("menu root unavailable");
            };
            cx.subscribe(&menu, move |_, _: &DismissEvent, _| {
                count.set(count.get() + 1)
            })
        });
        let updated = handle.update(cx, |menu, window, cx| {
            assert!(menu.focus.is_focused(window));
            menu.dismiss(window, cx);
            assert!(menu.previous.as_ref().is_some_and(|f| f.is_focused(window)));
            menu.dismiss(window, cx);
        });
        assert!(updated.is_ok(), "window update failed: {updated:?}");
        // Reduced motion still plays a short crossfade before the dismissal.
        cx.executor().advance_clock(
            crate::ui::theme::motion::reduced::MAX_FADE + std::time::Duration::from_millis(1),
        );
        cx.run_until_parked();
        assert_eq!(dismissed.get(), 1);
        drop(subscription);
    }

    /// A long menu under a trigger low in the window.
    struct LongMenuHost(Option<Entity<Menu>>);
    impl Render for LongMenuHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .absolute()
                    .top(px(250.))
                    .w(px(80.))
                    .h(px(30.))
                    .children(
                        self.0
                            .clone()
                            .map(|menu| overlay::Anchored::parent("long").child(menu)),
                    ),
            )
        }
    }
    #[gpui::test]
    fn a_long_menu_fits_beside_its_trigger_and_scrolls_to_the_choice(cx: &mut TestAppContext) {
        let handle = cx.add_window(|_, cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
            LongMenuHost(None)
        });
        // A resize dismisses an open menu, so the size comes first.
        cx.simulate_window_resize(handle.into(), size(px(800.), px(600.)));
        cx.run_until_parked();
        let menu = handle
            .update(cx, |host, window, cx| {
                let items = (0..60).map(|i| MenuItem::action(format!("Item {i}"), |_, _| {}));
                let items = items.collect();
                let menu = cx.new(|cx| Menu::new(items, window, cx).label("Long"));
                host.0 = Some(menu.clone());
                cx.notify();
                menu
            })
            .unwrap();
        let draw = |cx: &mut TestAppContext| {
            cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap()
        };
        draw(cx);
        cx.simulate_keystrokes(handle.into(), "end");
        draw(cx);
        menu.read_with(cx, |menu, _| {
            let scroll = &menu.scroll;
            assert!(scroll.bounds().bottom() <= px(600.));
            assert!(scroll.max_offset().y > Pixels::ZERO);
            // The last row, up to the list's own padding.
            let left = scroll.max_offset().y + scroll.offset().y;
            assert!(left <= controls::MENU_PAD, "{left} below the last row");
        });
    }

    struct MenuHost {
        previous: FocusHandle,
        menu: Option<Entity<Menu>>,
        chosen: Rc<Cell<Option<&'static str>>>,
    }
    impl Render for MenuHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("host")
                .track_focus(&self.previous)
                .children(self.menu.clone())
        }
    }

    #[gpui::test]
    fn arrows_activate_and_escape_returns_focus(cx: &mut TestAppContext) {
        let chosen = Rc::new(Cell::new(None));
        let handle = cx.add_window({
            let chosen = chosen.clone();
            move |window, cx| {
                crate::ui::theme::init(cx);
                crate::ui::theme::set_reduce_motion(true, cx);
                let previous = cx.focus_handle();
                previous.focus(window, cx);
                MenuHost {
                    previous,
                    menu: None,
                    chosen,
                }
            }
        });
        for (keys, expect) in [("down enter", Some("Beta")), ("escape", None)] {
            handle
                .update(cx, |host, window, cx| {
                    let chosen = host.chosen.clone();
                    let pick = |name: &'static str| {
                        let chosen = chosen.clone();
                        menu_item(name, move |_, _| chosen.set(Some(name)))
                    };
                    host.chosen.set(None);
                    host.previous.focus(window, cx);
                    host.menu = Some(cx.new(|cx| {
                        Menu::new(vec![pick("Alpha"), pick("Beta")], window, cx).label("Actions")
                    }));
                    cx.notify();
                })
                .unwrap();
            cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            cx.simulate_keystrokes(handle.into(), keys);
            cx.run_until_parked();
            handle
                .update(cx, |host, window, _| {
                    assert_eq!(host.chosen.get(), expect, "{keys}");
                    assert!(host.previous.is_focused(window), "{keys}: focus returned");
                })
                .unwrap();
        }
        assert_eq!(chosen.get(), None);
    }
}
