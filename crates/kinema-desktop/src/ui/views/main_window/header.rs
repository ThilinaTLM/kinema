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

    /// Movies/Series (Browse) or All/Movies/Series (Discover, My Kinema), always
    /// visible; glyphs only in a compact header.
    pub(super) fn kind_control(
        &self,
        scope: Scope,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.entity().downgrade();
        if scope != Scope::Browse {
            let discover = scope == Scope::Discover;
            let kind = if discover {
                match self.coordinator.read(cx).discover.kind {
                    None => LibraryKind::All,
                    Some(MediaKind::Movie) => LibraryKind::Movies,
                    Some(MediaKind::Series) => LibraryKind::Series,
                }
            } else {
                self.browse.read(cx).library_filters().kind
            };
            let id = if discover {
                "discover-kind"
            } else {
                "library-kind"
            };
            return Segmented::new(id, LibraryFilters::kind_options(), kind)
                .icons(if compact {
                    vec![IconName::Layers, IconName::Film, IconName::Tv]
                } else {
                    Vec::new()
                })
                .icon_only(compact)
                .label("Kind")
                .size(crate::ui::theme::ControlSize::Md)
                .on_change(move |kind: &LibraryKind, _, cx| {
                    let kind = *kind;
                    let _ = weak.update(cx, |this, cx| {
                        if !discover {
                            return this.update_filters(cx, |f| f.set_kind(kind));
                        }
                        let kind = match kind {
                            LibraryKind::All => None,
                            LibraryKind::Movies => Some(MediaKind::Movie),
                            LibraryKind::Series => Some(MediaKind::Series),
                        };
                        this.coordinator
                            .update(cx, |c, cx| c.set_discover_kind(kind, cx));
                    });
                })
                .into_any_element();
        }
        Segmented::new(
            "kind",
            [
                (MediaKind::Movie, "Movies".into()),
                (MediaKind::Series, "Series".into()),
            ],
            self.coordinator.read(cx).kind,
        )
        .icons(if compact {
            vec![IconName::Film, IconName::Tv]
        } else {
            Vec::new()
        })
        .icon_only(compact)
        .label("Kind")
        .size(crate::ui::theme::ControlSize::Md)
        .on_change(move |kind, _, cx| {
            let kind = *kind;
            let _ = weak.update(cx, |this, cx| {
                let query = this.search.read(cx).text(cx).to_owned();
                this.coordinator
                    .update(cx, |c, cx| c.load(kind, query, false, cx));
            });
        })
        .into_any_element()
    }

    /// One Filters chip per filterable scope; its popover holds every advanced option.
    pub(super) fn filters_control(
        &self,
        scope: Scope,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.entity().downgrade();
        let (selector, active) = match scope {
            // The rows of Discover and Overview are fixed; nothing to filter.
            Scope::Discover => return div().into_any_element(),
            Scope::MyKinema if self.browse.read(cx).overview() => {
                return div().into_any_element();
            }
            Scope::MyKinema => (
                "library-filters",
                filters::library_active(&self.browse.read(cx).library_filters()),
            ),
            Scope::Browse => {
                let c = self.coordinator.read(cx);
                (
                    "browse-filters",
                    filters::browse_active(
                        self.filter_mode(cx),
                        c.browse_filters(),
                        self.browse.read(cx).sort,
                    ),
                )
            }
        };
        let browse = self.browse.clone();
        let coordinator = self.coordinator.clone();
        let mode = self.filter_mode(cx);
        div()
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
            .into_any_element()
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
    pub(super) fn global_group(&self, window: &Window, cx: &mut Context<Self>) -> ToolbarGroup {
        let m = theme::metrics(cx);
        let coordinator = self.coordinator.read(cx);
        let summary = coordinator.transfer_summary();
        let speed = coordinator.transfer_bytes_per_second();
        let compact = crate::ui::blocks::window_frame::content_size(window, cx).width
            < theme::layout::thresholds::HEADER_COMPACT_BELOW;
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
            .child(
                Button::icon_button("settings", IconName::Settings, "Settings").on_click({
                    let coordinator = self.coordinator.clone();
                    move |_, _, cx| coordinator.update(cx, |c, cx| c.open_settings(cx))
                }),
            )
            .child(
                // The app menu hangs off its button, end-aligned, like the
                // Transfers and notification panels beside it.
                div()
                    .relative()
                    .child(
                        Button::icon_button("overflow", IconName::MoreHorizontal, "More").on_click(
                            cx.listener(|this, event: &ClickEvent, window, cx| {
                                this.overflow(!event.is_keyboard(), window, cx)
                            }),
                        ),
                    )
                    .when_some(self.menu.clone(), |el, menu| {
                        el.child(
                            Anchored::parent("overflow-menu")
                                .placement(Placement::BOTTOM_END)
                                .presentation(menu.read(cx).presentation())
                                .child(menu),
                        )
                    }),
            )
    }
}

pub(super) fn scope_face(scope: Scope) -> (IconName, &'static str) {
    match scope {
        Scope::Discover => (IconName::Compass, "Discover"),
        Scope::Browse => (IconName::Film, "Browse"),
        Scope::MyKinema => (IconName::Library, "My Kinema"),
    }
}
