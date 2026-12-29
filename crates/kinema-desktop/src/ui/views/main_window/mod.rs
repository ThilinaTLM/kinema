//! V3 composition root: persistent Browse, route-local Detail, and shared sessions.
use super::{
    browse::{
        Browse, BrowseRequest, LibraryFilters, OpenTitle, Scope, Sort, Tab,
        filters::{self, BrowsePanel, FilterMode},
    },
    detail::{Detail, OpenDetailTitle},
};
use crate::controllers::coordinator::{AppCoordinator, BrowseTitle, CoordinatorEvent, LandingPage};
use crate::ui::theme::layout::browse::{SEARCH_MIN_WIDTH, SEARCH_WIDTH};
use crate::ui::theme::{motion::timing, opacity};
use crate::{
    ui::blocks::toolbar::{
        LogoMark, NotificationBell, ScrollProbe, Toolbar, ToolbarChip, ToolbarGroup,
        TransferStatus, activity_dot, icon_cell,
    },
    ui::blocks::window_frame::{self, WindowControls, WindowFrame},
    ui::motion::{AnimateExt, transition::DISCLOSE},
    ui::primitives::Tabs,
    ui::primitives::alert::AlertTone,
    ui::primitives::button::Button,
    ui::primitives::icon::IconName,
    ui::primitives::menu::{Menu, MenuItem},
    ui::primitives::menu_item_icon,
    ui::primitives::overlay::{Anchored, Placement},
    ui::primitives::popover::{Popover, PopoverAlign, PopoverHandle},
    ui::primitives::pressable::Pressable,
    ui::primitives::search_field::{SearchField, SearchFieldEvent},
    ui::primitives::segmented::Segmented,
    ui::primitives::text_input::TextInputEvent,
    ui::primitives::toast::{ToastHost, ToastSpec},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{self, space as s},
};
mod collections;
mod header;
mod header_fit;
use header::scope_face;
use header_fit::{Chrome, HeaderFit, header_fit};
mod routes;
mod settings;
#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod settings_tests;
#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
mod welcome;

use gpui::{prelude::*, *};
use kinema_core::{
    MediaKind,
    library::{LibraryKind, LibrarySource},
    provider::ProviderId,
};
use std::{cell::RefCell, rc::Rc};

actions!(
    v3_main,
    [
        V3Search,
        V3Refresh,
        V3Local,
        V3Back,
        V3Settings,
        V3Transfers,
        V3About,
        V3Quit,
        V3NextFocus,
        V3PreviousFocus
    ]
);
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("secondary-f", V3Search, Some("KinemaMain")),
        KeyBinding::new("secondary-k", V3Search, Some("KinemaMain")),
        KeyBinding::new("f5", V3Refresh, Some("KinemaMain")),
        KeyBinding::new("secondary-r", V3Refresh, Some("KinemaMain")),
        KeyBinding::new("secondary-o", V3Local, Some("KinemaMain")),
        KeyBinding::new("alt-left", V3Back, Some("KinemaMain")),
        KeyBinding::new("escape", V3Back, Some("KinemaMain")),
        KeyBinding::new("backspace", V3Back, Some("KinemaMain")),
        KeyBinding::new("secondary-,", V3Settings, None),
        KeyBinding::new("secondary-q", V3Quit, None),
        KeyBinding::new("tab", V3NextFocus, Some("KinemaMain")),
        KeyBinding::new("shift-tab", V3PreviousFocus, Some("KinemaMain")),
    ]);
}
/// Search shortcut hint shown in the field; matches the `secondary-k` binding.
const SEARCH_HINT: &str = if cfg!(target_os = "macos") {
    "⌘K"
} else {
    "Ctrl K"
};

pub(crate) enum Route {
    Browse,
    Detail(Entity<super::detail::Detail>),
}
/// Which header control an open menu belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeaderMenu {
    Scope,
    Kind,
    More,
}
pub struct MainWindow {
    pub(crate) coordinator: Entity<AppCoordinator>,
    browse: Entity<Browse>,
    transfers: Entity<super::transfers::Transfers>,
    transfers_popover: Rc<RefCell<Option<PopoverHandle>>>,
    search: Entity<SearchField>,
    toasts: Entity<ToastHost>,
    pub(crate) route: Route,
    detail_subscription: Option<Subscription>,
    launch_pulse: u64,
    notifications_popover: Rc<RefCell<Option<PopoverHandle>>>,
    /// The open header menu.
    menu: Option<(HeaderMenu, Entity<Menu>)>,
    more_focus: FocusHandle,
    /// The search field was opened in a header that shows it as a button.
    search_open: bool,
    menu_subscription: Option<Subscription>,
    chooser: Option<Task<()>>,
    cancel_focus: FocusHandle,
    focus: FocusHandle,
    observed_query: String,
    /// The Settings page, while it covers the route. The route stays as it is
    /// underneath, so Back returns to it unchanged.
    settings: Option<Entity<super::settings::SettingsView>>,
    /// What had focus on the route when Settings opened.
    settings_return: Option<FocusHandle>,
    /// The welcome page, while it is open.
    welcome: Option<Entity<super::settings::SettingsView>>,
    welcome_subscription: Option<Subscription>,
    /// What had focus before the welcome opened.
    welcome_return: Option<FocusHandle>,
    /// The automatic first-run check ran (once per start).
    welcome_checked: bool,
    /// Names a collection, while it is open.
    naming: Option<Entity<super::collection_sheet::CollectionSheet>>,
    naming_subscription: Option<Subscription>,
    _subscriptions: Vec<Subscription>,
}
impl MainWindow {
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn quit_cancel_is_focused(&self, window: &Window) -> bool {
        self.cancel_focus.is_focused(window)
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let coordinator = cx.new(AppCoordinator::new);
        super::settings::install(&coordinator, cx);
        Self::with_coordinator(coordinator, window, cx)
    }
    pub(crate) fn with_coordinator(
        coordinator: Entity<AppCoordinator>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        super::quit::install(&coordinator, window.window_handle(), cx);
        crate::controllers::lifecycle::install_native_visibility(window, cx);
        let transfers = cx.new(|cx| super::transfers::Transfers::new(coordinator.clone(), cx));
        let browse = cx.new(|cx| Browse::new(coordinator.clone(), cx));
        let search = cx.new(|cx| {
            let mut s = SearchField::new(window, cx).shortcut_hint(SEARCH_HINT);
            s.set_placeholder(Scope::Browse.search_placeholder(), cx);
            s
        });
        let editor = search.read(cx).input();
        let toasts = cx.new(|_| ToastHost::new());
        let subscriptions = vec![
            cx.observe(&toasts, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() && this.on_browse() {
                    this.browse
                        .update(cx, |b, cx| b.window_activated(window, cx));
                }
            }),
            cx.subscribe_in(
                &coordinator,
                window,
                |this, _, event: &CoordinatorEvent, window, cx| {
                    if matches!(event, CoordinatorEvent::OpenStreamPicker) {
                        this.open_stream_picker(window, cx);
                    }
                    this.welcome_event(event, window, cx);
                    match event {
                        CoordinatorEvent::NameCollection => this.open_naming(window, cx),
                        CoordinatorEvent::OpenSettings => this.open_settings(None, window, cx),
                        CoordinatorEvent::OpenSettingsAt(destination) => {
                            this.open_settings(Some(*destination), window, cx)
                        }
                        CoordinatorEvent::About => this.open_about(window, cx),
                        CoordinatorEvent::Landed(page) => this.land(*page, window, cx),
                        _ => {}
                    }
                },
            ),
            cx.subscribe(&coordinator, |this, _, event: &CoordinatorEvent, cx| {
                if matches!(
                    event,
                    CoordinatorEvent::App(crate::app::AppEvent {
                        outcome: crate::app::AppOutcome::PlaybackStarted { .. }
                            | crate::app::AppOutcome::ExternalHandoff { .. }
                            | crate::app::AppOutcome::SessionRelaunched { .. },
                        ..
                    })
                ) {
                    this.launch_pulse += 1;
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &editor,
                window,
                |this, _, event: &TextInputEvent, window, cx| {
                    // An empty field gives its place back; text keeps it open.
                    if matches!(event, TextInputEvent::Cancelled | TextInputEvent::Blurred)
                        && this.search.read(cx).text(cx).is_empty()
                        && std::mem::take(&mut this.search_open)
                    {
                        cx.notify();
                    }
                    if matches!(event, TextInputEvent::Cancelled) {
                        let browse = this.browse.clone();
                        window.defer(cx, move |window, cx| {
                            browse.update(cx, |b, cx| b.restore_focus(window, cx))
                        });
                    }
                },
            ),
            cx.observe(&coordinator, |this, coordinator, cx| {
                let query = coordinator.read(cx).query.clone();
                // My Kinema keeps its own search text; Browse's query never overwrites it.
                if query != this.observed_query && this.browse.read(cx).scope() == Scope::Browse {
                    this.observed_query = query.clone();
                    if this.search.read(cx).text(cx) != query {
                        this.search.update(cx, |s, cx| s.set_text(query, cx));
                    }
                }
                this.sync_toasts(cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &search,
                window,
                |this, search, event: &SearchFieldEvent, window, cx| {
                    // Routed by the scope showing *now*: a debounce that outlived a scope
                    // switch carries the other scope's text and is a no-op there.
                    let text = search.read(cx).text(cx).to_owned();
                    let submitted = *event == SearchFieldEvent::Submitted;
                    match this.browse.read(cx).scope() {
                        // Discover has no search: the text continues in Browse.
                        Scope::Discover if text.trim().is_empty() => {}
                        Scope::Discover => {
                            this.coordinator
                                .update(cx, |c, cx| c.load(c.kind, text, false, cx));
                            this.switch_scope(Scope::Browse, window, cx);
                        }
                        // Overview has no search: the text continues in All.
                        Scope::MyKinema if this.browse.read(cx).overview() => {
                            if !text.trim().is_empty() {
                                this.browse.update(cx, |b, cx| {
                                    b.set_tab(Tab::Grid(LibrarySource::All), cx);
                                    b.set_library(b.library_filters(), &text, cx);
                                });
                            }
                        }
                        Scope::MyKinema => {
                            let (filters, same) = {
                                let browse = this.browse.read(cx);
                                (browse.library_filters(), browse.library_search() == text)
                            };
                            if !same || submitted {
                                this.browse
                                    .update(cx, |b, cx| b.set_library(filters, &text, cx));
                            }
                        }
                        Scope::Browse => {
                            if submitted || this.coordinator.read(cx).query != text {
                                this.coordinator
                                    .update(cx, |c, cx| c.load(c.kind, text, false, cx));
                            }
                        }
                    }
                },
            ),
            cx.subscribe_in(
                &browse,
                window,
                |this, _, request: &BrowseRequest, window, cx| match request {
                    BrowseRequest::ShowBrowse => this.switch_scope(Scope::Browse, window, cx),
                    BrowseRequest::ClearLibraryFilters => this.clear_library(cx),
                    BrowseRequest::TabChanged => this.sync_search(cx),
                },
            ),
            cx.subscribe_in(&browse, window, |this, _, event: &OpenTitle, window, cx| {
                this.open_title(event.title.clone(), window, cx);
                if let (Some(next), Route::Detail(detail)) = (event.play, &this.route) {
                    detail.update(cx, |d, cx| d.play_next(next, cx));
                }
            }),
        ];
        let weak = coordinator.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            if let Some(coordinator) = weak.upgrade() {
                crate::controllers::lifecycle::close_main(&coordinator, window, cx);
            } else {
                cx.quit();
            }
            false
        });
        let focus = cx.focus_handle();
        browse.update(cx, |b, cx| b.restore_focus(window, cx));
        Self {
            focus,
            observed_query: String::new(),
            coordinator,
            browse,
            transfers,
            transfers_popover: Rc::new(RefCell::new(None)),
            search,
            toasts,
            route: Route::Browse,
            detail_subscription: None,
            launch_pulse: 0,
            notifications_popover: Rc::new(RefCell::new(None)),
            menu: None,
            more_focus: cx.focus_handle().tab_stop(true),
            search_open: false,
            menu_subscription: None,
            chooser: None,
            cancel_focus: cx.focus_handle().tab_stop(true),
            settings: None,
            settings_return: None,
            welcome: None,
            welcome_subscription: None,
            welcome_return: None,
            welcome_checked: false,
            naming: None,
            naming_subscription: None,
            _subscriptions: subscriptions,
        }
    }
}

impl MainWindow {
    /// Shows the page the coordinator chose to open on.
    fn land(&mut self, page: LandingPage, window: &mut Window, cx: &mut Context<Self>) {
        let scope = match page {
            LandingPage::MyKinema => Scope::MyKinema,
            LandingPage::Discover => Scope::Discover,
            LandingPage::Browse => return,
        };
        self.switch_scope(scope, window, cx);
    }

    fn header_fit(&self, window: &Window, cx: &App) -> HeaderFit {
        let m = theme::metrics(cx);
        let width = window_frame::content_size(window, cx).width;
        let scope = self.browse.read(cx).scope();
        let filtered = self
            .active_filters(scope, cx)
            .is_some_and(|(_, active)| active > 0);
        header_fit(width, &m, header_chrome(window, cx), filtered)
    }

    /// Focuses search, opening the field first where it is a button.
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = true;
        self.search.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    /// Clears search and returns the row to its other controls.
    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.search.update(cx, |s, cx| s.set_text("", cx));
        self.browse.update(cx, |b, cx| b.restore_focus(window, cx));
        cx.notify();
    }

    /// Close goes through the main-window close route (quit confirmation
    /// while sessions are active), like the window manager's close.
    fn window_controls(&self) -> WindowControls {
        let coordinator = self.coordinator.downgrade();
        WindowControls::new().on_close(move |window, cx| {
            if let Some(coordinator) = coordinator.upgrade() {
                crate::controllers::lifecycle::close_main(&coordinator, window, cx);
            } else {
                cx.quit();
            }
        })
    }
}

/// What the window frame takes from the header row (see `header_fit`).
fn header_chrome(window: &Window, cx: &App) -> Chrome {
    let m = theme::metrics(cx);
    let frame = window_frame::frame_kind(window, cx);
    let leading = frame.leading_inset(window);
    let lights = (leading - m.page_inset.x).max(Pixels::ZERO);
    let controls = frame.draws_controls() && !window.is_fullscreen();
    let drawn = if controls {
        use theme::layout::header::{CONTROLS_RULE_MARGIN, TRAILING_GAP};
        // Three buttons, the rule, and the slot gaps before and after it.
        m.icon_target * 3.
            + TRAILING_GAP * 2.
            + theme::size::HAIRLINE
            + CONTROLS_RULE_MARGIN * 2.
            + s::S8 * 2.
    } else {
        Pixels::ZERO
    };
    Chrome {
        width: lights + drawn,
        controls,
        leading,
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let scope = self.browse.read(cx).scope();
        self.sync_toasts(cx);
        let in_detail = self.settings.is_none() && matches!(self.route, Route::Detail(_));
        let inset = if in_detail {
            super::detail::page_inset(
                crate::ui::blocks::window_frame::content_size(window, cx).width,
                m.page_inset.x,
            )
        } else {
            m.page_inset.x
        };
        let fit = self.header_fit(window, cx);
        // Phone buttons pad their glyphs, so the row reaches further out.
        let header_inset = if fit.phone {
            theme::layout::header::COMPACT_INSET
        } else {
            inset
        };
        let compact = !fit.labels;
        // Detail's and Settings' headers hold only Back beside the tools, so
        // they fold at phone width alone.
        let tools = if fit.phone || (fit.folded && self.on_browse()) {
            self.folded_group(cx)
        } else {
            self.global_group(compact, cx)
        };
        let controls = self.window_controls().close_only(fit.phone);
        let search_shown =
            fit.search_button && (self.search_open || !self.search.read(cx).text(cx).is_empty());
        let toolbar = if let Some(welcome) = &self.welcome {
            Toolbar::new()
                .inset(header_inset)
                .leading(LogoMark)
                .leading(
                    div()
                        .text_at(TextRole::Title, &m)
                        .weight(Weight::Semibold)
                        .child("Kinema"),
                )
                .trailing(Self::skip_welcome_button(welcome))
                .window_controls(controls)
        } else if let Some(settings) = &self.settings {
            Toolbar::new()
                .inset(header_inset)
                .leading(self.settings_heading(settings.read(cx).title(window), window, cx))
                .trailing(tools)
                .window_controls(controls)
        } else if in_detail {
            let on_streams =
                matches!(&self.route, Route::Detail(d) if d.read(cx).on_streams_page());
            let (back_name, back_label) = if on_streams {
                ("Back to details", "Back to details".to_owned())
            } else {
                ("Back to browse", format!("Back to {}", scope_face(scope).1))
            };
            Toolbar::new()
                .inset(header_inset)
                .leading(
                    // A quiet title-bar icon like the global tools; the
                    // tooltip names the destination, the accessible name
                    // keeps the plain Back wording.
                    div()
                        .flex_none()
                        .debug_selector(|| "detail-back".into())
                        .child(
                            Button::icon_button("detail-back", IconName::ArrowLeft, back_label)
                                .name(back_name)
                                .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                        ),
                )
                .trailing(tools)
                .window_controls(controls)
        } else if search_shown {
            Toolbar::new()
                .inset(header_inset)
                .center_fills()
                .center(self.search.clone())
                .when_some(self.filters_control(scope, true, cx), Toolbar::trailing)
                .trailing(self.close_search_button(cx))
                .window_controls(controls)
        } else if fit.search_button {
            Toolbar::new()
                .inset(header_inset)
                .tight(fit.tight)
                .map(|toolbar| {
                    if fit.phone {
                        toolbar
                            .leading(self.scope_chip(scope, fit.tight, cx))
                            .leading(self.kind_chip(scope, cx))
                    } else {
                        toolbar
                            .leading(self.scope_control(scope, cx))
                            .leading(self.kind_control(scope, true, cx))
                    }
                })
                .trailing(self.search_button(cx))
                .when_some(self.filters_control(scope, true, cx), Toolbar::trailing)
                .trailing(tools)
                .window_controls(controls)
        } else {
            Toolbar::new()
                .inset(header_inset)
                .center_width(SEARCH_WIDTH, SEARCH_MIN_WIDTH)
                .when(!compact, |toolbar| toolbar.leading(LogoMark))
                .leading(self.scope_control(scope, cx))
                .leading(self.kind_control(scope, compact, cx))
                .center(self.search.clone())
                .when_some(self.filters_control(scope, compact, cx), Toolbar::trailing)
                .trailing(tools)
                .window_controls(controls)
        };
        // The welcome is a `SettingsView` too, and covers both.
        let settings_view = self.welcome.as_ref().or(self.settings.as_ref());
        let scrolled: ScrollProbe = match (settings_view, &self.route) {
            (Some(settings), _) => {
                let settings = settings.clone();
                Rc::new(move |cx| settings.read(cx).scrolled_under_header())
            }
            (None, Route::Browse) => {
                let browse = self.browse.clone();
                Rc::new(move |cx| browse.read(cx).scrolled_under_header())
            }
            (None, Route::Detail(detail)) => {
                let detail = detail.clone();
                Rc::new(move |cx| detail.read(cx).scrolled_under_header())
            }
        };
        let toolbar = toolbar.scrolled(scrolled);
        let body = match (settings_view, &self.route) {
            (Some(settings), _) => settings.clone().into_any_element(),
            (None, Route::Browse) => self.browse.clone().into_any_element(),
            (None, Route::Detail(detail)) => detail.clone().into_any_element(),
        };
        let confirmation = self.coordinator.read(cx).quit_requested
            && self.coordinator.read(cx).needs_quit_confirmation();
        let corners = window_frame::frame_corners(window, cx);
        let root = div()
            .id("v3-main")
            .track_focus(&self.focus)
            .key_context("KinemaMain")
            .on_action(cx.listener(|this, _: &V3Search, window, cx| {
                if this.modal_open() {
                    return;
                }
                this.discard_settings();
                if !matches!(this.route, Route::Browse) {
                    this.leave_detail(window, cx);
                }
                this.open_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &V3Refresh, _, cx| {
                this.refresh(cx);
            }))
            .on_action(cx.listener(|this, _: &V3Local, window, cx| {
                if !this.modal_open() {
                    this.open_local(window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &V3Transfers, window, cx| {
                if this.coordinator.read(cx).quit_requested || this.modal_open() {
                    return;
                }
                let handle = this.transfers_popover.borrow().clone();
                if let Some(handle) = handle {
                    handle.show(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &V3Back, window, cx| {
                // GPUI resolves the Main Escape binding before the sheet's raw
                // key handler. A modal quit request must win over route Back.
                if this.coordinator.read(cx).quit_requested {
                    crate::controllers::lifecycle::cancel(cx);
                    this.coordinator.update(cx, |c, cx| {
                        c.quit_requested = false;
                        cx.notify();
                    });
                } else if let Some(welcome) = this.welcome.clone() {
                    welcome.update(cx, |view, cx| view.welcome_back(cx));
                } else if !this.on_browse() && !this.modal_open() {
                    this.back(window, cx);
                }
            }))
            .on_action(|_: &V3NextFocus, window, cx| window.focus_next(cx))
            .on_action(|_: &V3PreviousFocus, window, cx| window.focus_prev(cx))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let modifiers = event.keystroke.modifiers;
                if this.on_browse()
                    && !this.modal_open()
                    && !modifiers.control
                    && !modifiers.platform
                    && !modifiers.alt
                    && !this
                        .search
                        .read(cx)
                        .focus_handle(cx)
                        .contains_focused(window, cx)
                    && let Some(text) = event
                        .keystroke
                        .key_char
                        .as_ref()
                        .filter(|text| !text.chars().any(char::is_control))
                {
                    let query = format!("{}{text}", this.search.read(cx).text(cx));
                    this.search_open = true;
                    this.search.update(cx, |s, cx| {
                        s.set_text(query, cx);
                        s.focus(window, cx);
                    });
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .text_color(p.ink_1)
            .text(TextRole::Body)
            .child(window_frame::rounded_to_frame(
                div().absolute().inset_0().bg(p.canvas),
                corners,
            ))
            // The title bar, then the page below it: content never scrolls
            // under the header.
            .child(toolbar)
            .child(div().relative().flex_1().min_h_0().child(body))
            .child({
                // One toast region per window: top-right, just below the header
                // (never over it), aligned with the header's right edge.
                div()
                    .absolute()
                    .top(m.toolbar_height() + s::S8)
                    .left(inset)
                    .right(inset)
                    .flex()
                    .justify_end()
                    .child(self.toasts.clone())
            })
            .when_some(self.naming.clone(), |el, naming| el.child(naming))
            .when(confirmation, |el| {
                el.child(super::quit::confirmation_for_close(
                    self.coordinator.clone(),
                    self.cancel_focus.clone(),
                    self.coordinator.read(cx).active_sessions(),
                    crate::controllers::lifecycle::is_close_fallback(cx),
                ))
            });
        WindowFrame::new().child(root)
    }
}
