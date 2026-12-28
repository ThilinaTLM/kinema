//! The My Kinema page: tabs for the shelves and collections, and Overview with
//! one line of posters per shelf. The grids are the shared poster grid.
use super::*;
use crate::{
    controllers::coordinator::{CollectionNaming, ShelfView},
    ui::primitives::Tabs,
};
use kinema_core::{
    discover::RowState,
    library::{CollectionKey, LibraryKind, LibrarySource},
};
use library::{Tab, shelf_label};

impl Browse {
    pub(crate) fn tab(&self) -> Tab {
        self.tab
    }
    /// Overview is the open page.
    pub(crate) fn overview(&self) -> bool {
        self.scope == Scope::MyKinema && self.tab == Tab::Overview
    }
    /// Opens another tab. Each starts from its own default order and without a
    /// search; Movies or Series stays chosen.
    pub(crate) fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.library = LibraryFilters {
            kind: self.library.kind,
            ..LibraryFilters::default()
        };
        self.contexts[Scope::MyKinema.index()] = Default::default();
        self.selected = None;
        self.pending_scroll = None;
        self.cells.clear();
        self.group_rows.clear();
        self.synced = None;
        self.subject = self.current_subject(cx);
        self.last_visible = Default::default();
        self.page_request_generation = None;
        self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        self.reload_my_kinema(cx);
        cx.emit(BrowseRequest::TabChanged);
        cx.notify();
    }
    /// Reads the open tab from storage again.
    pub(super) fn reload_my_kinema(&mut self, cx: &mut Context<Self>) {
        if self.tab == Tab::Overview {
            self.coordinator.update(cx, |c, cx| {
                c.close_library();
                c.revisit_my_kinema(cx);
            });
        } else {
            self.reload_library(cx);
        }
    }
    /// Follows collections the user created or deleted.
    pub(super) fn follow_collections(&mut self, cx: &mut Context<Self>) {
        let created = self
            .coordinator
            .update(cx, |c, _| c.my_kinema.take_created());
        if self.scope != Scope::MyKinema {
            return;
        }
        if let Some(id) = created {
            let source = LibrarySource::Collection(CollectionKey::Custom(id));
            return self.set_tab(Tab::Grid(source), cx);
        }
        if let Tab::Grid(LibrarySource::Collection(key @ CollectionKey::Custom(_))) = self.tab {
            let state = &self.coordinator.read(cx).my_kinema;
            if state.loaded() && !state.collections.iter().any(|c| c.key == key) {
                self.set_tab(Tab::Overview, cx);
            }
        }
    }
    /// The titles Overview has cards for, in page order.
    pub(super) fn overview_titles(&self, cx: &App) -> Vec<Vec<BrowseTitle>> {
        let rows = &self.coordinator.read(cx).my_kinema.rows;
        rows.iter()
            .map(|row| row.titles[..row.titles.len().min(self.discover_cols)].to_vec())
            .collect()
    }

    /// The tab strip above the page.
    pub(super) fn my_kinema_tabs(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let m = theme::metrics(cx);
        let state = &self.coordinator.read(cx).my_kinema;
        let mut tabs: Vec<(Tab, SharedString)> = vec![(Tab::Overview, "Overview".into())];
        // A shelf opened with "See all" has a tab while it is open.
        if let Tab::Grid(LibrarySource::Shelf(shelf)) = self.tab {
            tabs.push((self.tab, shelf_label(shelf).into()));
        }
        tabs.push((Tab::Grid(LibrarySource::All), "All".into()));
        let mut keys: Vec<CollectionKey> = state.collections.iter().map(|c| c.key).collect();
        if keys.is_empty() {
            keys = vec![CollectionKey::Watchlist, CollectionKey::Favorites];
        }
        tabs.extend(keys.into_iter().map(|key| {
            (
                Tab::Grid(LibrarySource::Collection(key)),
                state.collection_label(key).into(),
            )
        }));
        let custom = match self.tab {
            Tab::Grid(LibrarySource::Collection(key)) => key
                .custom()
                .map(|id| (id, SharedString::from(state.collection_label(key)))),
            _ => None,
        };
        let weak = cx.entity().downgrade();
        let create = self.coordinator.clone();
        let actions = custom.map(|(id, name)| {
            let (rename, delete) = (self.coordinator.clone(), self.coordinator.clone());
            div()
                .flex_none()
                .flex()
                .gap(theme::space::S8)
                .child(
                    Button::new("collection-rename", "Rename")
                        .variant(ButtonVariant::Ghost)
                        .name(format!("Rename {name}"))
                        .on_click(move |_, _, cx| {
                            rename.update(cx, |c, cx| {
                                c.name_collection(CollectionNaming::Rename(id), cx)
                            })
                        }),
                )
                .child(
                    // No question first: the toast offers Undo.
                    Button::new("collection-delete", "Delete")
                        .variant(ButtonVariant::Ghost)
                        .name(format!("Delete {name}"))
                        .on_click(move |_, _, cx| {
                            // A rejected write shows in the window's toast.
                            let _ = delete.update(cx, |c, cx| c.delete_collection(id, cx));
                        }),
                )
        });
        // Phone width: Rename and Delete go under the tabs, not beside them.
        let phone = theme::layout::window_class(window).is_compact();
        let (beside, below) = if phone {
            (None, actions)
        } else {
            (actions, None)
        };
        let row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme::space::S8)
            .child(
                Tabs::new("my-kinema-tab", tabs, self.tab)
                    .label("My Kinema")
                    .scrollable()
                    .on_change(move |tab: &Tab, _, cx| {
                        let tab = *tab;
                        let _ = weak.update(cx, |this, cx| this.set_tab(tab, cx));
                    }),
            )
            .child(
                Button::icon_button("collection-new", IconName::Plus, "New collection").on_click(
                    move |_, _, cx| {
                        create.update(cx, |c, cx| {
                            c.name_collection(CollectionNaming::New(None), cx)
                        })
                    },
                ),
            )
            .child(div().flex_1())
            .children(beside);
        div()
            .id("my-kinema-tabs")
            .flex_none()
            .w_full()
            .px(m.page_inset.x)
            .pt(theme::space::S8)
            .child(row)
            .children(below)
            .into_any_element()
    }

    /// What an empty grid says: title, hint, and whether Browse can help.
    pub(super) fn empty_grid(&self) -> (&'static str, &'static str) {
        match self.tab.source() {
            Some(LibrarySource::Collection(CollectionKey::Watchlist)) => (
                "Your Watchlist is empty",
                "Add movies and series with the bookmark on their posters.",
            ),
            Some(LibrarySource::Collection(CollectionKey::Favorites)) => (
                "No favorites yet",
                "Use the heart on a title\u{2019}s page, or a poster\u{2019}s menu.",
            ),
            Some(LibrarySource::Collection(CollectionKey::Custom(_))) => (
                "This collection is empty",
                "Add titles from a poster\u{2019}s menu or a title\u{2019}s page.",
            ),
            Some(LibrarySource::Shelf(_)) => {
                ("Nothing here right now", "Titles move here as you watch.")
            }
            Some(LibrarySource::All) | None => (
                "Nothing here yet",
                "Titles you watch, or add to a collection, appear here.",
            ),
        }
    }

    /// Overview and whether it is the scrolling list (which insets itself).
    pub(super) fn overview_content(
        &mut self,
        cols: usize,
        width: f32,
        row_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let page = &self.coordinator.read(cx).my_kinema;
        let mut shown = page.rows.clone();
        if shown.is_empty() {
            if let Some(message) = page.problem.clone() {
                self.group_rows.clear();
                let coordinator = self.coordinator.clone();
                let error = StateView::new("my-kinema-error", ViewState::Error)
                    .message(message)
                    .on_retry(move |_, cx| coordinator.update(cx, |c, cx| c.revisit_my_kinema(cx)))
                    .into_any_element();
                return (error, false);
            }
            if page.loaded() && !page.busy() {
                let title = match page.kind {
                    LibraryKind::All => "Nothing here yet",
                    LibraryKind::Movies => "No movies here yet",
                    LibraryKind::Series => "No series here yet",
                };
                self.group_rows.clear();
                let weak = cx.entity().downgrade();
                let empty = div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        StateView::new("my-kinema-empty", ViewState::Empty).empty(
                            IconName::Bookmark,
                            title,
                            Some(
                                "Start watching something, or add it to your Watchlist with the \
                             bookmark on its poster."
                                    .into(),
                            ),
                        ),
                    )
                    .child(Button::new("my-kinema-browse", "Open Browse").on_click(
                        move |_, _, cx| {
                            let _ = weak.update(cx, |_, cx| cx.emit(BrowseRequest::ShowBrowse));
                        },
                    ))
                    .into_any_element();
                return (empty, false);
            }
            shown.push(ShelfView {
                shelf: kinema_core::shelves::Shelf::Continue,
                total: 0,
                titles: Vec::new(),
            });
        }
        let states: Vec<RowState> = shown
            .iter()
            .map(|row| {
                if row.titles.is_empty() {
                    RowState::Loading
                } else {
                    RowState::Ready
                }
            })
            .collect();
        let rows = discover_rows(&states, &self.discover_sizes, cols);
        let visible_cards = self.prepare_rows(&rows, row_height, window, cx);
        let mut children = Vec::with_capacity(rows.len());
        for row in &rows {
            children.push(match row {
                GroupRow::Header(index) => {
                    let row = &shown[*index];
                    let label = shelf_label(row.shelf);
                    let mut section = Section::new(label).overline();
                    if row.total > 0 {
                        section = section.count(row.total);
                    }
                    if row.total > cols {
                        let tab = Tab::of_shelf(row.shelf);
                        section = section.trailing(
                            Button::new(("shelf-all", *index), "See all")
                                .variant(ButtonVariant::Ghost)
                                .name(format!("See all: {label}"))
                                .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx))),
                        );
                    }
                    div()
                        .id(("shelf", *index))
                        .when(*index > 0, |el| {
                            el.pt(theme::layout::browse::SEARCH_GROUP_GAP)
                        })
                        .child(section)
                        .into_any_element()
                }
                GroupRow::Cards(range) => self.cards_row(range.clone(), &visible_cards, width, cx),
                GroupRow::Skeleton(_) | GroupRow::Notice(_) | GroupRow::Footer(_) => {
                    skeleton_row(cols, width)
                }
            });
        }
        self.group_rows = rows;
        let list = self.group_list("v3-my-kinema-rows", children, window, cx);
        (list, true)
    }

    /// A failed read keeps the loaded shelves and says so once.
    pub(super) fn overview_toast(&self, cx: &App) -> Option<ToastSpec> {
        let page = &self.coordinator.read(cx).my_kinema;
        let message = page.problem.clone().filter(|_| !page.rows.is_empty())?;
        let coordinator = self.coordinator.clone();
        Some(
            ToastSpec::new(
                "my-kinema-stale",
                AlertTone::Warning,
                "Showing previous results",
            )
            .body(message)
            .action("Retry", move |_, cx| {
                coordinator.update(cx, |c, cx| c.revisit_my_kinema(cx))
            }),
        )
    }
}
