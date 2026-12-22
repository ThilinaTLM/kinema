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
        if matches!(self.route, Route::Browse) {
            self.browse
                .update(cx, |b, cx| b.remember_context(window, cx));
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
        crate::controllers::lifecycle::show_main(cx);
        self.open_title(BrowseTitle::Cinemeta(catalog_title), window, cx);
        if let Route::Detail(detail) = &self.route {
            detail.update(cx, |d, cx| d.open_window_picker(cx));
        }
    }

    /// Native fixture seam for production Library captures: seeds saved results and
    /// personal state, selects Library and mirrors the toolbar, with no worker read.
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
            s.set_placeholder(Scope::Library.search_placeholder(), cx);
            s.set_text(search, cx);
        });
        cx.notify();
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
        let (text, placeholder) = match scope {
            Scope::Library => (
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
            ExportStatus::Done(message) => (AlertTone::Success, "Library exported", message),
            ExportStatus::Failed(message) => (AlertTone::Error, "Library export failed", message),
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
                c.personal_notice_label,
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
            AlertTone::Error => "Couldn’t save change",
            _ => "Library updated",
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

    pub(super) fn overflow(&mut self, pointer: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = &self.menu {
            menu.update(cx, |menu, cx| menu.dismiss(window, cx));
            return;
        }
        let weak = cx.entity().downgrade();
        let local = weak.clone();
        let refresh = cx.entity().downgrade();
        let quit = self.coordinator.clone();
        let items = vec![
            menu_item_icon("Open local file", IconName::Folder, move |w, cx| {
                let _ = local.update(cx, |s, cx| s.open_local(w, cx));
            }),
            menu_item_icon("Refresh", IconName::Refresh, move |_, cx| {
                let _ = refresh.update(cx, |s, cx| s.refresh(cx));
            }),
            menu_item_icon("About Kinema", IconName::Info, move |_, cx| {
                let _ = weak.update(cx, |s, cx| {
                    s.coordinator.update(cx, |c, cx| c.about(cx));
                });
            }),
            menu_item_icon("Quit", IconName::Power, move |window, cx| {
                crate::ui::views::quit::request(&quit, window, cx);
            }),
        ];
        let menu = cx.new(|cx| Menu::new(items, window, cx).opened_by_pointer(pointer));
        self.menu_subscription = Some(cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        }));
        self.menu = Some(menu);
        cx.notify();
    }
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        match &self.route {
            Route::Browse if self.browse.read(cx).scope() == Scope::Library => {
                self.browse.update(cx, |b, cx| b.reload_library(cx))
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
    /// Back one step: Streams page -> detail page -> Browse.
    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!("UI back requested");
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
        if self.browse.read(cx).scope() == Scope::Library {
            self.browse.update(cx, |b, cx| b.reload_library(cx));
        }
        self.browse.update(cx, |b, cx| b.restore_focus(window, cx));
        cx.notify();
    }
}
