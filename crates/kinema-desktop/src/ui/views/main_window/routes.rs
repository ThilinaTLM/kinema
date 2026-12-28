//! Route transitions, scope switching and personal-collection actions.
use super::*;

impl MainWindow {
    pub(super) fn open_title(
        &mut self,
        title: BrowseTitle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        title.log_navigation("detail");
        self.discard_settings();
        if matches!(self.route, Route::Browse) {
            self.browse
                .update(cx, |b, cx| b.remember_context(window, cx));
            // Behind a title nothing is under the user's hand.
            self.coordinator
                .update(cx, |c, _| c.note_my_kinema_touched(false));
        }
        // Retire the old view/subscription before its shared resources change.
        // Browse stays mounted as an entity, preserving its selection and scroll.
        self.detail_subscription = None;
        self.route = Route::Browse;
        self.coordinator
            .update(cx, |c, cx| c.cancel_title_requests(cx));
        let coordinator = self.coordinator.clone();
        let detail = cx.new(|cx| Detail::new(coordinator, title, cx));
        self.detail_subscription = Some(cx.subscribe_in(
            &detail,
            window,
            |this, source, event: &OpenDetailTitle, window, cx| {
                if matches!(&this.route, Route::Detail(current) if current == source) {
                    this.open_title(event.0.clone(), window, cx);
                }
            },
        ));
        self.route = Route::Detail(detail);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// A player window needs a stream chosen for its next or previous episode:
    /// bring the main window forward on that series' stream list, closest
    /// matches first. The pick plays into the player window.
    pub(super) fn open_stream_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.coordinator.read(cx).stream_picker().cloned() else {
            return;
        };
        let kinema_core::sources::PlaybackTarget::Episode { series, .. } = &picker.target else {
            return;
        };
        let Ok(catalog_title) = kinema_core::catalog::CatalogTitle::new(
            series.clone(),
            MediaKind::Series,
            picker.title.as_str(),
            None,
        ) else {
            self.coordinator
                .update(cx, |c, cx| c.close_stream_picker(cx));
            return;
        };
        crate::controllers::lifecycle::restore_current(window, cx);
        self.open_title(BrowseTitle::Cinemeta(catalog_title), window, cx);
        if let Route::Detail(detail) = &self.route {
            detail.update(cx, |d, cx| d.open_window_picker(cx));
        }
    }

    /// Native fixture seam for production My Kinema captures: seeds saved results
    /// and personal state, selects the All grid and mirrors the toolbar, with no worker read.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn show_library_fixture(
        &mut self,
        titles: Vec<(BrowseTitle, crate::controllers::coordinator::PersonalTitle)>,
        filters: LibraryFilters,
        search: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.coordinator.update(cx, |c, cx| {
            let mut shown = Vec::new();
            for (title, personal) in titles {
                c.fixture_personal(&title, personal, Vec::new());
                shown.push(title);
            }
            let generation = c.library.begin(true);
            c.library_titles = shown.clone();
            c.library_has_more = false;
            c.library.fetched(generation, shown, 0);
            cx.notify();
        });
        self.browse.update(cx, |b, cx| {
            b.show_library_fixture(filters, search, window, cx)
        });
        self.search.update(cx, |s, cx| {
            s.set_placeholder(Scope::MyKinema.search_placeholder(), cx);
            s.set_text(search, cx);
        });
        cx.notify();
    }
    /// Native fixture seam: Overview with `titles` spread over every shelf.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn show_overview_fixture(
        &mut self,
        titles: Vec<(BrowseTitle, crate::controllers::coordinator::PersonalTitle)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::catalog::library::Collection;
        use crate::controllers::coordinator::ShelfView;
        use kinema_core::{
            library::{CollectionId, CollectionKey},
            shelves::{DAY_MS, NextUp, Placement, Position, Shelf},
        };
        let now = crate::controllers::coordinator::unix_millis();
        let mut placements = Vec::new();
        let mut rows = Vec::new();
        let mut rest = titles.clone().into_iter();
        for (shelf, count, total) in [
            (Shelf::Continue, 4, 4),
            (Shelf::Watchlist, 4, 42),
            (Shelf::CaughtUp, 2, 2),
            (Shelf::Watched, 2, 2),
        ] {
            let shown: Vec<_> = rest.by_ref().take(count).collect();
            if shown.is_empty() {
                continue;
            }
            for (index, (title, personal)) in shown.iter().enumerate() {
                let index = index as i64;
                let next = (shelf == Shelf::Continue).then(|| NextUp {
                    episode: (title.kind() == MediaKind::Series).then_some((2, 4)),
                    position: (index != 3).then_some(Position {
                        at_ms: (index + 1) * 24 * 60_000,
                        duration_ms: Some(118 * 60_000),
                        updated_at: now,
                    }),
                    new_episode: index == 3,
                });
                placements.push((
                    personal.title_id,
                    Placement {
                        shelf: Some(shelf),
                        next,
                        next_air_day: (shelf == Shelf::CaughtUp)
                            .then_some(now / DAY_MS + 1 + index * 40),
                        ..Placement::default()
                    },
                ));
            }
            rows.push(ShelfView {
                shelf,
                total,
                titles: shown.into_iter().map(|(title, _)| title).collect(),
            });
        }
        let named = [
            (1, CollectionKey::Watchlist, None),
            (2, CollectionKey::Favorites, None),
        ]
        .into_iter()
        .chain(CollectionId::new(3).map(|id| {
            (
                3,
                CollectionKey::Custom(id),
                Some("Horror night".to_owned()),
            )
        }));
        let collections = named
            .map(|(id, key, name)| Collection {
                id,
                key,
                name,
                created_at: 0,
                count: 0,
            })
            .collect();
        self.coordinator.update(cx, |c, cx| {
            for (title, personal) in titles {
                c.fixture_personal(&title, personal, Vec::new());
            }
            c.fixture_my_kinema(rows, collections, placements);
            cx.notify();
        });
        self.switch_scope(Scope::MyKinema, window, cx);
    }
    /// Native fixture seam: open the seeded Discover page.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn show_discover_fixture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.switch_scope(Scope::Discover, window, cx);
    }
    /// Switch scope; each scope keeps its own search text, filters,
    /// scroll and selection, so only the visible scope's state is shown.
    pub(super) fn switch_scope(
        &mut self,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.browse.read(cx).scope() == scope {
            return;
        }
        self.browse
            .update(cx, |b, cx| b.set_scope(scope, window, cx));
        self.sync_search(cx);
    }
    /// The search field shows the text of the page that is open now.
    pub(super) fn sync_search(&mut self, cx: &mut Context<Self>) {
        let scope = self.browse.read(cx).scope();
        let (text, placeholder) = match scope {
            Scope::MyKinema => (
                self.browse.read(cx).library_search().to_owned(),
                scope.search_placeholder(),
            ),
            Scope::Discover => (String::new(), scope.search_placeholder()),
            Scope::Browse => (
                self.coordinator.read(cx).query.clone(),
                scope.search_placeholder(),
            ),
        };
        self.search.update(cx, |s, cx| {
            s.set_placeholder(placeholder, cx);
            if s.text(cx) != text {
                s.set_text(text, cx);
            }
        });
        cx.notify();
    }
    pub(super) fn update_filters(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut LibraryFilters),
    ) {
        let (before, search) = {
            let browse = self.browse.read(cx);
            (browse.library_filters(), browse.library_search().to_owned())
        };
        let mut filters = before;
        change(&mut filters);
        if filters == before {
            return;
        }
        self.browse
            .update(cx, |b, cx| b.set_library(filters, &search, cx));
        cx.notify();
    }
    pub(super) fn clear_library(&mut self, cx: &mut Context<Self>) {
        self.browse.update(cx, |b, cx| b.clear_library_filters(cx));
        self.search.update(cx, |s, cx| s.set_text("", cx));
        cx.notify();
    }
    /// Every toast the main window should show now, derived from state: the
    /// global notice, the personal-state notice, the library export outcome,
    /// the Transfers cleanup result and the current route's conditions. See `ui::primitives::toast`.
    pub(super) fn toast_specs(&self, cx: &mut Context<Self>) -> Vec<ToastSpec> {
        let mut specs = Vec::new();
        let (notice, topic) = {
            let c = self.coordinator.read(cx);
            (c.notice.clone(), c.notice_topic)
        };
        if let Some(message) = notice {
            let coordinator = self.coordinator.downgrade();
            let seen = message.clone();
            let tone = if topic.is_info() {
                AlertTone::Info
            } else {
                AlertTone::Warning
            };
            specs.push(
                ToastSpec::new("app-notice", tone, topic.label())
                    .body(message)
                    .on_closed(move |cx| {
                        let _ = coordinator.update(cx, |c, cx| c.dismiss_notice(&seen, cx));
                    }),
            );
        }
        specs.extend(self.personal_toast(cx));
        specs.extend(self.export_toast(cx));
        specs.extend(self.transfers.update(cx, |t, cx| t.toast_spec(cx)));
        match &self.route {
            Route::Browse => specs.extend(self.browse.update(cx, |b, cx| b.toast_spec(cx))),
            Route::Detail(detail) => specs.extend(detail.update(cx, |d, cx| d.toast_specs(cx))),
        }
        specs
    }

    /// Hand the derived toasts to the host. Called from render and from the
    /// coordinator observer, so timers start even before the next frame.
    pub(super) fn sync_toasts(&mut self, cx: &mut Context<Self>) {
        let specs = self.toast_specs(cx);
        self.toasts.update(cx, |host, cx| host.sync(specs, cx));
    }

    /// The library export outcome: a confirmation that expires, or a sticky
    /// failure. Nothing shows while the export runs (Settings shows progress).
    fn export_toast(&self, cx: &mut Context<Self>) -> Option<ToastSpec> {
        use crate::controllers::coordinator::ExportStatus;
        let status = self.coordinator.read(cx).library_export_status()?.clone();
        let (tone, label, message) = match &status {
            ExportStatus::Running => return None,
            ExportStatus::Done(message) => (AlertTone::Success, "Personal data exported", message),
            ExportStatus::Failed(message) => (AlertTone::Error, "Export failed", message),
        };
        let coordinator = self.coordinator.downgrade();
        let spec = ToastSpec::new("library-export", tone, label)
            .body(message.clone())
            .on_closed({
                let status = status.clone();
                move |cx| {
                    let _ = coordinator.update(cx, |c, cx| c.dismiss_library_export(&status, cx));
                }
            });
        Some(if tone == AlertTone::Success {
            spec.timeout(timing::TOAST_TIMEOUT)
        } else {
            spec
        })
    }

    /// The one global personal-state toast: confirmation (with Undo after a
    /// removal) or the latest failure (with the coordinator's exact Retry).
    /// Only confirmations expire; every failure (retryable or not) stays until
    /// Retry, the close button or a newer outcome replaces it.
    fn personal_toast(&self, cx: &mut Context<Self>) -> Option<ToastSpec> {
        let (message, label, failed, retry, undo) = {
            let c = self.coordinator.read(cx);
            let failed = c.personal_notice_failed();
            (
                c.personal_notice.clone()?,
                c.personal_notice_label.clone(),
                failed,
                failed && c.can_retry_personal_write(),
                !failed && c.can_undo_personal_write(),
            )
        };
        let tone = match (failed, undo) {
            (true, _) => AlertTone::Error,
            (_, true) => AlertTone::Info,
            _ => AlertTone::Success,
        };
        let close = {
            let coordinator = self.coordinator.downgrade();
            let seen = message.clone();
            move |cx: &mut App| {
                let _ = coordinator.update(cx, |c, cx| {
                    if c.personal_notice.as_deref() == Some(seen.as_str()) {
                        c.dismiss_personal_notice(cx);
                    }
                });
            }
        };
        let label = label.unwrap_or(match tone {
            AlertTone::Error => "Couldn’t save change".into(),
            _ => "Saved".into(),
        });
        let mut spec = ToastSpec::new("personal-notice", tone, label)
            .body(message)
            .on_closed(close);
        if retry || undo {
            let coordinator = self.coordinator.downgrade();
            spec = spec.action(if retry { "Retry" } else { "Undo" }, move |_, cx| {
                let _ = coordinator.update(cx, |c, cx| {
                    let result = if retry {
                        c.retry_personal_write(cx)
                    } else {
                        c.undo_personal_write(cx)
                    };
                    if let Err(error) = result {
                        c.report_personal_failure(error, cx);
                    }
                });
            });
        }
        if !failed {
            spec = spec.timeout(if undo {
                timing::TOAST_ACTION_TIMEOUT
            } else {
                timing::TOAST_TIMEOUT
            });
        }
        Some(spec)
    }

    pub(super) fn open_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!("UI local file chooser requested");
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open local file".into()),
        });
        let coordinator = self.coordinator.clone();
        self.chooser = Some(
            cx.spawn_in(window, async move |_, cx| match receiver.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = coordinator.update(cx, |c, cx| {
                            c.command(crate::app::AppAction::PlayLocal { path }, cx)
                        });
                    }
                }
                Ok(Ok(None)) => {}
                _ => {
                    coordinator.update(cx, |c, cx| {
                        tracing::warn!(
                            category = "file_chooser",
                            "The local file chooser could not be opened"
                        );
                        c.set_notice(
                            crate::controllers::coordinator::NoticeTopic::Files,
                            "The local file chooser could not be opened.",
                        );
                        cx.notify();
                    });
                }
            }),
        );
    }

    /// Opens the header menu `which`, or closes whichever is open.
    pub(super) fn toggle_menu(
        &mut self,
        which: HeaderMenu,
        pointer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A menu still playing its exit does not swallow the next press.
        if let Some((open, menu)) = &self.menu
            && menu.read(cx).is_open(cx)
        {
            let same = *open == which;
            menu.update(cx, |menu, cx| menu.dismiss(window, cx));
            if same {
                return;
            }
        }
        let scope = self.browse.read(cx).scope();
        let items = match which {
            HeaderMenu::Scope => self.scope_items(scope, cx),
            HeaderMenu::Kind => self.kind_items(scope, cx),
            HeaderMenu::More => self.more_items(window, cx),
        };
        let label = match which {
            HeaderMenu::Scope => "Page",
            HeaderMenu::Kind => "Kind",
            HeaderMenu::More => "More",
        };
        let menu = cx.new(|cx| {
            Menu::new(items, window, cx)
                .label(label)
                .opened_by_pointer(pointer)
        });
        self.menu_subscription = Some(cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        }));
        self.menu = Some((which, menu));
        cx.notify();
    }

    fn scope_items(&self, current: Scope, cx: &mut Context<Self>) -> Vec<MenuItem> {
        [Scope::Discover, Scope::Browse, Scope::MyKinema]
            .into_iter()
            .map(|scope| {
                let weak = cx.entity().downgrade();
                let (icon, label) = scope_face(scope);
                menu_item_icon(label, icon, move |window, cx| {
                    let _ = weak.update(cx, |this, cx| this.switch_scope(scope, window, cx));
                })
                .checked(scope == current)
            })
            .collect()
    }

    fn kind_items(&self, scope: Scope, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let current = self.shown_kind(scope, cx);
        LibraryFilters::kind_options()
            .into_iter()
            .map(|(kind, label)| {
                let weak = cx.entity().downgrade();
                menu_item_icon(label, super::header::kind_icon(kind), move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.show_kind(scope, kind, cx));
                })
                .checked(kind == current)
            })
            .collect()
    }

    fn more_items(&self, window: &Window, cx: &mut Context<Self>) -> Vec<MenuItem> {
        let weak = cx.entity().downgrade();
        let local = weak.clone();
        let refresh = weak.clone();
        let quit = self.coordinator.clone();
        let mut items = Vec::new();
        let fit = self.header_fit(window, cx);
        if fit.phone || (fit.folded && self.on_browse()) {
            let coordinator = self.coordinator.read(cx);
            let transfers = TransferStatus::new(
                coordinator.transfer_summary(),
                coordinator.transfer_bytes_per_second(),
                true,
            );
            let transfers_label = match coordinator.transfer_summary() {
                kinema_core::transfer_rate::TransferSummary::Idle => "Transfers".to_owned(),
                _ => transfers.description(),
            };
            let open = |handle: &Rc<RefCell<Option<PopoverHandle>>>| {
                let handle = handle.clone();
                move |window: &mut Window, cx: &mut App| {
                    let popover = handle.borrow().clone();
                    if let Some(popover) = popover {
                        popover.show(window, cx);
                    }
                }
            };
            let unread = self.toasts.read(cx).unread_count();
            let settings = self.coordinator.clone();
            items.extend([
                menu_item_icon(
                    transfers_label,
                    IconName::Transfers,
                    open(&self.transfers_popover),
                ),
                menu_item_icon(
                    NotificationBell::description(unread),
                    IconName::Bell,
                    open(&self.notifications_popover),
                ),
            ]);
            if self.settings.is_none() {
                items.push(menu_item_icon(
                    "Settings",
                    IconName::Settings,
                    move |_, cx| settings.update(cx, |c, cx| c.open_settings(cx)),
                ));
            }
            items.push(MenuItem::Separator);
        }
        items.push(menu_item_icon(
            "Open local file",
            IconName::Folder,
            move |w, cx| {
                let _ = local.update(cx, |s, cx| s.open_local(w, cx));
            },
        ));
        // Settings has nothing to refresh.
        if self.settings.is_none() {
            items.push(menu_item_icon(
                "Refresh",
                IconName::Refresh,
                move |_, cx| {
                    let _ = refresh.update(cx, |s, cx| s.refresh(cx));
                },
            ));
        }
        items.extend([
            menu_item_icon("About Kinema", IconName::Info, move |_, cx| {
                let _ = weak.update(cx, |s, cx| {
                    s.coordinator.update(cx, |c, cx| c.about(cx));
                });
            }),
            menu_item_icon("Quit", IconName::Power, move |window, cx| {
                crate::ui::views::quit::request(&quit, window, cx);
            }),
        ]);
        items
    }
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        // Settings has nothing to refresh; never reload a page out of sight.
        if self.settings.is_some() {
            return;
        }
        match &self.route {
            Route::Browse if self.browse.read(cx).scope() == Scope::MyKinema => {
                self.browse.update(cx, |b, cx| b.reload_library(cx));
                self.coordinator.update(cx, |c, cx| c.revisit_my_kinema(cx));
            }
            Route::Browse if self.browse.read(cx).scope() == Scope::Discover => {
                self.coordinator.update(cx, |c, cx| c.refresh_discover(cx))
            }
            Route::Browse => self
                .coordinator
                .update(cx, |c, cx| c.load(c.kind, c.query.clone(), true, cx)),
            Route::Detail(detail) => detail.update(cx, |d, cx| d.refresh(cx)),
        }
    }
    /// Back one step: out of Settings, or Streams page -> detail page -> Browse.
    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!("UI back requested");
        if let Some(settings) = self.settings.clone() {
            if !settings.update(cx, |s, cx| s.go_back(window, cx)) {
                self.close_settings(window, cx);
            }
            return;
        }
        if let Route::Detail(detail) = &self.route
            && detail.clone().update(cx, |d, cx| d.go_back(cx))
        {
            return;
        }
        self.leave_detail(window, cx);
    }
    pub(super) fn leave_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!(route = "browse", "UI route changed");
        self.detail_subscription = None;
        self.route = Route::Browse;
        crate::artwork::begin_generation("v3-detail", cx);
        self.coordinator
            .update(cx, |c, cx| c.cancel_title_requests(cx));
        // Detail may have acquired metadata that changes derived watch status, sort
        // or titles; re-run the same local query (no remote request, loaded range
        // retained by the coordinator) before focus returns to the grid.
        if self.browse.read(cx).scope() == Scope::MyKinema {
            self.browse.update(cx, |b, cx| b.reload_library(cx));
            self.coordinator.update(cx, |c, cx| c.revisit_my_kinema(cx));
        }
        self.browse.update(cx, |b, cx| b.restore_focus(window, cx));
        cx.notify();
    }
}
