//! Title-bar header slots: scope/kind/filter/global controls.
use super::*;

/// Header controls. Every view composes the same primitives (see
/// `ui::blocks::toolbar`), so only the slot contents differ between routes.
impl MainWindow {
    /// Discover/Browse/My Kinema as text tabs with the lamp underline; the
    /// selected tab is the current scope.
    pub(super) fn scope_control(&self, scope: Scope, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        div()
            .flex_none()
            .debug_selector(|| "scope-toggle".into())
            .child(
                Tabs::new(
                    "scope",
                    [Scope::Discover, Scope::Browse, Scope::MyKinema]
                        .map(|scope| (scope, SharedString::from(scope_face(scope).1))),
                    scope,
                )
                .label("Scope")
                .on_change(move |next: &Scope, window, cx| {
                    let next = *next;
                    let _ = weak.update(cx, |this, cx| this.switch_scope(next, window, cx));
                }),
            )
            .into_any_element()
    }

    /// The kind the page `scope` shows; every page keeps its own choice.
    pub(super) fn shown_kind(&self, scope: Scope, cx: &App) -> LibraryKind {
        match scope {
            Scope::Discover => match self.coordinator.read(cx).discover.kind {
                None => LibraryKind::All,
                Some(MediaKind::Movie) => LibraryKind::Movies,
                Some(MediaKind::Series) => LibraryKind::Series,
            },
            Scope::Browse => self.coordinator.read(cx).kind,
            Scope::MyKinema => self.browse.read(cx).library_filters().kind,
        }
    }

    pub(super) fn show_kind(&mut self, scope: Scope, kind: LibraryKind, cx: &mut Context<Self>) {
        match scope {
            Scope::Discover => {
                let kind = match kind {
                    LibraryKind::All => None,
                    LibraryKind::Movies => Some(MediaKind::Movie),
                    LibraryKind::Series => Some(MediaKind::Series),
                };
                self.coordinator
                    .update(cx, |c, cx| c.set_discover_kind(kind, cx));
            }
            Scope::Browse => {
                let query = self.search.read(cx).text(cx).to_owned();
                self.coordinator
                    .update(cx, |c, cx| c.load(kind, query, false, cx));
            }
            Scope::MyKinema => self.update_filters(cx, |f| f.set_kind(kind)),
        }
    }

    /// All/Movies/Series, always visible; glyphs only in a compact header.
    pub(super) fn kind_control(
        &self,
        scope: Scope,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.entity().downgrade();
        let id = match scope {
            Scope::Discover => "discover-kind",
            Scope::Browse => "kind",
            Scope::MyKinema => "library-kind",
        };
        Segmented::new(
            id,
            LibraryFilters::kind_options(),
            self.shown_kind(scope, cx),
        )
        .icons(if compact {
            LibraryFilters::kind_options()
                .iter()
                .map(|(kind, _)| kind_icon(*kind))
                .collect()
        } else {
            Vec::new()
        })
        .icon_only(compact)
        .label("Kind")
        .size(crate::ui::theme::ControlSize::Md)
        .on_change(move |kind: &LibraryKind, _, cx| {
            let kind = *kind;
            let _ = weak.update(cx, |this, cx| this.show_kind(scope, kind, cx));
        })
        .into_any_element()
    }

    /// Phone header: the page as a menu chip; a glyph with a caret in a tight
    /// row, so it still reads as the page menu beside the kind glyph.
    pub(super) fn scope_chip(
        &self,
        scope: Scope,
        tight: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (icon, label) = scope_face(scope);
        let face = ToolbarChip::new(icon, label);
        self.menu_chip(
            HeaderMenu::Scope,
            "scope-chip",
            format!("Page: {label}"),
            if tight {
                face.compact_menu()
            } else {
                face.text_only().chevron(true)
            },
            cx,
        )
    }

    /// Phone header: All/Movies/Series as a glyph that opens a menu.
    pub(super) fn kind_chip(&self, scope: Scope, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.shown_kind(scope, cx);
        let label = LibraryFilters::kind_options()
            .into_iter()
            .find(|(option, _)| *option == kind)
            .map(|(_, label)| label)
            .unwrap_or_default();
        self.menu_chip(
            HeaderMenu::Kind,
            "kind-chip",
            format!("Kind: {label}"),
            ToolbarChip::new(kind_icon(kind), label).compact(true),
            cx,
        )
    }

    fn menu_chip(
        &self,
        which: HeaderMenu,
        id: &'static str,
        name: String,
        face: ToolbarChip,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.menu.as_ref().is_some_and(|(menu, _)| *menu == which);
        div()
            .relative()
            .debug_selector(move || id.into())
            .child(
                Pressable::new(id, Role::Button)
                    .name(name)
                    .expanded(open)
                    .rounded(crate::ui::theme::radius::CONTROL)
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        this.toggle_menu(which, !event.is_keyboard(), window, cx)
                    }))
                    .child(face.open(open)),
            )
            .children(self.menu_overlay(which, Placement::BOTTOM_START, cx))
            .into_any_element()
    }

    /// The open header menu, when it is `which`; anchored to its parent.
    fn menu_overlay(&self, which: HeaderMenu, placement: Placement, cx: &App) -> Option<Anchored> {
        let (open, menu) = self.menu.as_ref()?;
        (*open == which).then(|| {
            Anchored::parent("header-menu")
                .placement(placement)
                .presentation(menu.read(cx).presentation())
                .child(menu.clone())
        })
    }

    /// The row of a header without room for the search field, while search is
    /// closed: a button that opens it over the row.
    pub(super) fn search_button(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .debug_selector(|| "open-search".into())
            .child(
                Button::icon_button("open-search", IconName::Search, "Search")
                    .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx))),
            )
            .into_any_element()
    }

    pub(super) fn close_search_button(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .debug_selector(|| "close-search".into())
            .child(
                Button::icon_button("close-search", IconName::Close, "Close search")
                    .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx))),
            )
            .into_any_element()
    }

    /// The scope's Filters popover and how many filters are active; `None`
    /// where the rows are fixed (Discover, Overview).
    pub(super) fn active_filters(&self, scope: Scope, cx: &App) -> Option<(&'static str, usize)> {
        match scope {
            Scope::Discover => None,
            Scope::MyKinema if self.browse.read(cx).overview() => None,
            Scope::MyKinema => Some((
                "library-filters",
                filters::library_active(&self.browse.read(cx).library_filters()),
            )),
            Scope::Browse => {
                let c = self.coordinator.read(cx);
                Some((
                    "browse-filters",
                    filters::browse_active(
                        self.filter_mode(cx),
                        c.browse_filters(),
                        self.browse.read(cx).sort,
                    ),
                ))
            }
        }
    }

    /// One Filters chip per filterable scope; its popover holds every advanced option.
    pub(super) fn filters_control(
        &self,
        scope: Scope,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let weak = cx.entity().downgrade();
        let (selector, active) = self.active_filters(scope, cx)?;
        let browse = self.browse.clone();
        let coordinator = self.coordinator.clone();
        let mode = self.filter_mode(cx);
        let chip = div()
            .debug_selector(move || selector.into())
            .child(
                Popover::new(selector)
                    .label("Filters")
                    .align(PopoverAlign::End)
                    .trigger_with(move |open| {
                        ToolbarChip::new(IconName::Filters, "Filters")
                            .count(active)
                            .open(open)
                            .compact(compact)
                    })
                    .content_with(move |_, _, cx| match scope {
                        Scope::Discover => div().into_any_element(),
                        Scope::MyKinema => {
                            let current = browse.read(cx).library_filters();
                            let source = browse.read(cx).tab().source().unwrap_or_default();
                            filters::library_panel(source, current, move |next, _, cx| {
                                let _ = weak
                                    .update(cx, |this, cx| this.update_filters(cx, |f| *f = next));
                            })
                            .into_any_element()
                        }
                        Scope::Browse => {
                            let c = coordinator.read(cx);
                            let apply_to = coordinator.clone();
                            let sort_in = browse.clone();
                            BrowsePanel {
                                mode,
                                kind: c.kind,
                                filters: c.browse_filters().clone(),
                                local: browse.read(cx).sort,
                                apply: Rc::new(move |next, _, cx| {
                                    apply_to.update(cx, |c, cx| c.set_browse_filters(next, cx))
                                }),
                                apply_local: Rc::new(move |sort: Sort, _, cx| {
                                    sort_in.update(cx, |b, cx| {
                                        b.sort = sort;
                                        cx.notify();
                                    })
                                }),
                            }
                            .render()
                            .into_any_element()
                        }
                    }),
            )
            .into_any_element();
        Some(chip)
    }

    pub(super) fn filter_mode(&self, cx: &App) -> FilterMode {
        let c = self.coordinator.read(cx);
        if c.browse_filters_apply() {
            FilterMode::Provider
        } else if c.provider() == ProviderId::Tmdb {
            FilterMode::Searching
        } else {
            FilterMode::Unsupported
        }
    }

    /// Transfers, notifications, Settings and the app menu: quiet ghost
    /// icons, same place in every view. Open local file and Refresh live in
    /// the app menu (and on Ctrl+O / F5).
    pub(super) fn global_group(&self, compact: bool, cx: &mut Context<Self>) -> ToolbarGroup {
        let m = theme::metrics(cx);
        let coordinator = self.coordinator.read(cx);
        let summary = coordinator.transfer_summary();
        let speed = coordinator.transfer_bytes_per_second();
        let transfer_trigger = div().child(TransferStatus::new(summary, speed, compact));
        let transfer_trigger = if self.launch_pulse > 0 {
            transfer_trigger.animate_with(
                ("transfer-launch", self.launch_pulse),
                DISCLOSE,
                cx,
                |el, t| {
                    el.opacity(opacity::CONTENT_FADE_MIN + (1. - opacity::CONTENT_FADE_MIN) * t)
                },
            )
        } else {
            transfer_trigger.into_any_element()
        };
        ToolbarGroup::new()
            .debug_selector("toolbar-global")
            .child(
                Popover::new("transfers")
                    .align(PopoverAlign::End)
                    .label("Transfers")
                    .on_handle({
                        let handle = self.transfers_popover.clone();
                        move |popover| *handle.borrow_mut() = Some(popover)
                    })
                    .trigger(icon_cell(transfer_trigger, &m))
                    .content(self.transfers.clone()),
            )
            .child({
                let unread = self.toasts.read(cx).unread_count();
                let host = self.toasts.clone();
                let opened = self.toasts.clone();
                Popover::new("notifications")
                    .align(PopoverAlign::End)
                    .label(NotificationBell::description(unread))
                    .on_open(move |_, cx| opened.update(cx, |h, cx| h.open_log(cx)))
                    .trigger_with(move |open| NotificationBell::new(unread, open))
                    .content_with(move |_, _, cx| super::super::notifications::panel(host, cx))
            })
            // Not on the page it opens.
            .when(self.settings.is_none(), |group| {
                let coordinator = self.coordinator.clone();
                group.child(
                    Button::icon_button("settings", IconName::Settings, "Settings").on_click(
                        move |_, _, cx| coordinator.update(cx, |c, cx| c.open_settings(cx)),
                    ),
                )
            })
            .child(
                // The app menu hangs off its button, end-aligned, like the
                // Transfers and notification panels beside it.
                div()
                    .relative()
                    .child(self.more_button("More", cx))
                    .children(self.menu_overlay(HeaderMenu::More, Placement::BOTTOM_END, cx)),
            )
    }

    fn more_button(&self, label: impl Into<SharedString>, cx: &mut Context<Self>) -> Button {
        Button::icon_button("overflow", IconName::MoreHorizontal, label)
            .focus_handle(self.more_focus.clone())
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.toggle_menu(HeaderMenu::More, !event.is_keyboard(), window, cx)
            }))
    }

    /// The global tools of a header without room for them: only ⋯, whose menu
    /// starts with Transfers, Notifications and Settings. Its dot and name
    /// keep unread notifications and running transfers visible; both panels
    /// open from ⋯.
    pub(super) fn folded_group(&self, cx: &mut Context<Self>) -> ToolbarGroup {
        let p = *theme::palette(cx);
        let summary = self.coordinator.read(cx).transfer_summary();
        let speed = self.coordinator.read(cx).transfer_bytes_per_second();
        let unread = self.toasts.read(cx).unread_count();
        let running = summary != kinema_core::transfer_rate::TransferSummary::Idle;
        let mut label = "More".to_owned();
        if unread > 0 {
            label = format!("{label} · {}", NotificationBell::description(unread));
        }
        if running {
            let transfers = TransferStatus::new(summary, speed, true).description();
            label = format!("{label} · {transfers}");
        }
        let transfers = {
            let handle = self.transfers_popover.clone();
            Popover::new("transfers-folded")
                .untriggered(self.more_focus.clone())
                .align(PopoverAlign::End)
                .label("Transfers")
                .on_handle(move |popover| *handle.borrow_mut() = Some(popover))
                .content(self.transfers.clone())
        };
        let notifications = {
            let handle = self.notifications_popover.clone();
            let host = self.toasts.clone();
            let opened = self.toasts.clone();
            Popover::new("notifications-folded")
                .untriggered(self.more_focus.clone())
                .align(PopoverAlign::End)
                .label("Notifications")
                .on_handle(move |popover| *handle.borrow_mut() = Some(popover))
                .on_open(move |_, cx| opened.update(cx, |h, cx| h.open_log(cx)))
                .content_with(move |_, _, cx| super::super::notifications::panel(host, cx))
        };
        let layer = || div().absolute().inset_0();
        ToolbarGroup::new().debug_selector("toolbar-global").child(
            div()
                .relative()
                .child(self.more_button(label, cx))
                .when(unread > 0 || running, |el| el.child(activity_dot(&p)))
                .child(layer().child(transfers))
                .child(layer().child(notifications))
                .children(self.menu_overlay(HeaderMenu::More, Placement::BOTTOM_END, cx)),
        )
    }
}

pub(super) fn kind_icon(kind: LibraryKind) -> IconName {
    match kind {
        LibraryKind::All => IconName::Layers,
        LibraryKind::Movies => IconName::Film,
        LibraryKind::Series => IconName::Tv,
    }
}

pub(super) fn scope_face(scope: Scope) -> (IconName, &'static str) {
    match scope {
        Scope::Discover => (IconName::Compass, "Discover"),
        Scope::Browse => (IconName::Film, "Browse"),
        Scope::MyKinema => (IconName::Library, "My Kinema"),
    }
}
