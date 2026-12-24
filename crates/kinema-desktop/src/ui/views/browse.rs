//! The Home screen: Discover rows, the provider grid (Browse) and My Kinema.
//! Virtualized poster grids with stable loaded cards and static loading rows,
//! over a fixed brand wash.
mod discover;
pub(crate) mod filters;
mod layout;
pub(crate) mod library;
mod my_kinema;
use crate::controllers::coordinator::{
    AppCoordinator, BrowseTitle, CollectionNaming, PersonalLoad, PersonalView,
};
pub(crate) use crate::ui::primitives::menu_item;
use crate::{
    artwork::{self, ArtworkState},
    ui::blocks::StateView,
    ui::blocks::ViewState,
    ui::blocks::poster_card::{
        CardOpened, MembershipRequested, MembershipRetry, PlayRequested, PosterCard,
        RemoveRequested,
    },
    ui::blocks::skeleton_card::SkeletonCard,
    ui::motion::{Axis, SmoothWheel},
    ui::primitives::Section,
    ui::primitives::alert::{Alert, AlertTone},
    ui::primitives::button::{Button, ButtonVariant},
    ui::primitives::icon::IconName,
    ui::primitives::menu::MenuItem,
    ui::primitives::toast::ToastSpec,
    ui::primitives::{GridSpec, grid_columns},
    ui::theme::typography::{TextRole, TypeExt},
    ui::theme::{self, Mode, opacity, theme},
};
use gpui::{prelude::*, *};
use kinema_core::{
    MediaKind,
    browse_filters::BrowseFilters,
    discover::RowKey,
    library::CollectionKey,
    search_groups::{GROUP_ORDER, GroupFooter, GroupView, SearchView, group_index, search_view},
};
use layout::{GroupRow, LoadingLayout, card_rows, discover_rows, navigate_rows, search_rows};
use library::{CardFace, ScopeContext, card_face, membership_status, movie_watched, refocus};
pub(crate) use library::{LibraryFilters, Scope, Tab};
use std::{cmp::Ordering, collections::HashSet, ops::Range, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Provider,
    Title,
    Year,
    Rating,
}
impl Sort {
    pub fn options() -> Vec<(Self, SharedString)> {
        vec![
            (Self::Provider, "Popular".into()),
            (Self::Title, "Title A–Z".into()),
            (Self::Year, "Newest".into()),
            (Self::Rating, "Rating".into()),
        ]
    }
}
pub(crate) fn rating_order(a: Option<f32>, b: Option<f32>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => b.total_cmp(&a),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}
/// Poster columns and width for a window `width` wide with `inset` px page
/// sides: posters about `preferred` wide, at least two per row, stretched to
/// end flush with the insets (fractional widths, so no sliver is left at the
/// edge).
pub(crate) fn columns(width: f32, preferred: f32, inset: Pixels) -> (usize, f32) {
    let available = (width - 2. * f32::from(inset)).max(0.);
    let spec = GridSpec::preferred(px(preferred), theme::layout::GRID_GAP)
        .min_columns(2)
        .fractional();
    let fit = grid_columns(px(available), spec);
    (fit.cols, f32::from(fit.item))
}
/// Peak alpha of the (amber, violet) corner glows. Not artwork-derived.
fn brand_wash_alphas(mode: Mode) -> (f32, f32) {
    match mode {
        Mode::Dark => opacity::BRAND_WASH_DARK,
        Mode::Light => opacity::BRAND_WASH_LIGHT,
    }
}
fn navigate(
    current: Option<usize>,
    key: &str,
    cols: usize,
    count: usize,
    page_rows: usize,
) -> Option<usize> {
    if count == 0
        || !matches!(
            key,
            "left"
                | "right"
                | "up"
                | "down"
                | "home"
                | "end"
                | "loaded-home"
                | "loaded-end"
                | "pageup"
                | "pagedown"
        )
    {
        return None;
    }
    let Some(i) = current.filter(|i| *i < count) else {
        return Some(match key {
            "loaded-end" => count - 1,
            "end" => cols.max(1).min(count) - 1,
            _ => 0,
        });
    };
    let cols = cols.max(1);
    Some(match key {
        "left" => i.saturating_sub(1),
        "right" => (i + 1).min(count - 1),
        "up" => i.saturating_sub(cols).max(if i < cols { i } else { 0 }),
        "down" => {
            if i / cols < (count - 1) / cols {
                (i + cols).min(count - 1)
            } else {
                i
            }
        }
        "home" => (i / cols) * cols,
        "end" => (((i / cols) + 1) * cols - 1).min(count - 1),
        "loaded-home" => 0,
        "loaded-end" => count - 1,
        "pageup" => i.saturating_sub(cols * page_rows.max(1)),
        "pagedown" => (i + cols * page_rows.max(1)).min(count - 1),
        _ => return None,
    })
}
#[derive(Clone)]
pub(crate) struct OpenTitle {
    pub title: BrowseTitle,
    /// Play what is next as soon as the title is ready: the episode, or the movie.
    pub play: Option<Option<(u32, u32)>>,
}
impl OpenTitle {
    fn details(title: BrowseTitle) -> Self {
        Self { title, play: None }
    }
}
impl EventEmitter<OpenTitle> for Browse {}
/// Empty-state actions the window handles because it owns the toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowseRequest {
    ShowBrowse,
    ClearLibraryFilters,
    /// My Kinema shows another tab: its search text and filters changed.
    TabChanged,
}
impl EventEmitter<BrowseRequest> for Browse {}

/// The last write a card initiated, kept so a failure can offer Retry.
#[derive(Clone)]
pub(crate) enum CardWrite {
    Collected(BrowseTitle, CollectionKey, bool),
    ContinueHidden(BrowseTitle),
    Watched(BrowseTitle, bool),
    Dismissed(BrowseTitle, bool),
}

/// Everything the card context menu depends on; a change rebuilds the menu.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MenuSig {
    /// The collections it is in; `None` while unknown.
    member: Option<Vec<CollectionKey>>,
    collections: CustomCollections,
    /// It is in Continue watching.
    continues: bool,
    /// What is next was stopped partway.
    resumes: bool,
    watched: Option<bool>,
    pending: bool,
    failed: bool,
    dismissed: bool,
    /// The card is on the Discover page.
    discover: bool,
}
/// The user's own collections and their names.
type CustomCollections = Rc<[(CollectionKey, SharedString)]>;
impl MenuSig {
    fn of(
        view: &PersonalView,
        scope: Scope,
        face: &CardFace,
        collections: CustomCollections,
    ) -> Self {
        Self {
            collections,
            continues: face.continues,
            resumes: face.progress.is_some(),
            discover: scope == Scope::Discover,
            dismissed: matches!(&view.state, PersonalLoad::Ready(t) if t.dismissed),
            member: match &view.state {
                PersonalLoad::Ready(t) => Some(t.collections.iter().map(|c| c.key).collect()),
                _ => None,
            },
            watched: movie_watched(view),
            pending: view.pending,
            failed: matches!(view.state, PersonalLoad::Failed(_)),
        }
    }
}

/// What the grid shows; a change resets scroll and selection. Browse facets
/// are part of it because a new facet set is a new result list.
type Subject = (
    Scope,
    MediaKind,
    String,
    Option<(Tab, LibraryFilters)>,
    Option<BrowseFilters>,
);

/// Everything the cells are derived from. While it is unchanged, a frame (one
/// scroll step, one hover) reuses the cells instead of comparing every loaded
/// title again.
#[derive(Clone, PartialEq)]
struct SyncKey {
    /// Coordinator notifications seen: titles, personal state, settings.
    revision: u64,
    subject: Subject,
    sort: Sort,
    /// Discover rows show a number of cards that depends on both.
    discover_cols: usize,
    expanded: HashSet<RowKey>,
}

struct Cell {
    title: BrowseTitle,
    card: Entity<PosterCard>,
    sig: Option<MenuSig>,
    _subscriptions: Vec<Subscription>,
}
pub(crate) struct Browse {
    coordinator: Entity<AppCoordinator>,
    cells: Vec<Cell>,
    /// Bumped by every coordinator notification.
    revision: u64,
    /// What `cells` was last built from; `None` rebuilds on the next frame.
    synced: Option<SyncKey>,
    pub sort: Sort,
    scroll: UniformListScrollHandle,
    wheel: SmoothWheel,
    focus: FocusHandle,
    selected: Option<String>,
    cols: usize,
    page_request_generation: Option<u64>,
    /// Last visible IMDb IDs reported for enrichment; avoids per-frame calls.
    last_visible: crate::controllers::enrichment::VisibleCards,
    subject: Subject,
    scope: Scope,
    /// Remembered view per scope (indexed by `Scope::index`); My Kinema's search lives here.
    contexts: [ScopeContext; 3],
    library: LibraryFilters,
    /// The open tab of My Kinema.
    tab: Tab,
    overview_scroll: ScrollHandle,
    overview_wheel: SmoothWheel,
    /// Row to scroll to once the restored scope has cards again.
    pending_scroll: Option<usize>,
    artwork_generation: u64,
    /// Browse is showing grouped search results (both kinds).
    search_mode: bool,
    /// Scroller for grouped search; its direct children are `search_rows`.
    search_scroll: ScrollHandle,
    search_wheel: SmoothWheel,
    /// Cards per group in `cells` (Movies first, then Series) in search mode.
    group_sizes: [usize; 2],
    /// Discover rows that show all their titles.
    expanded: HashSet<RowKey>,
    /// Columns of this frame, and cards per Discover row in `cells`.
    discover_cols: usize,
    discover_sizes: Vec<usize>,
    /// The page last shown; a rebuilt one starts from the top.
    discover_revision: u64,
    discover_scroll: ScrollHandle,
    discover_wheel: SmoothWheel,
    /// Rows of the last grouped search or Discover render, for keyboard and visibility.
    group_rows: Vec<GroupRow>,
    /// Browse kind last seen in search mode; a change scrolls to its group.
    search_kind: MediaKind,
    /// Group whose header should be scrolled to once rows are laid out.
    pending_group: Option<usize>,
    _observation: Subscription,
}
impl Browse {
    /// How far the grid has scrolled under the floating header.
    pub(crate) fn scrolled_under_header(&self) -> Pixels {
        if self.grouped() {
            return (-self.group_scroll().offset().y).max(Pixels::ZERO);
        }
        (-self.scroll.0.borrow().base_handle.offset().y).max(Pixels::ZERO)
    }
    /// Headed groups instead of the flat grid: Discover, Overview and search
    /// results.
    fn grouped(&self) -> bool {
        self.search_mode || self.overview() || self.scope == Scope::Discover
    }
    fn group_scroll(&self) -> &ScrollHandle {
        if self.scope == Scope::Discover {
            &self.discover_scroll
        } else if self.overview() {
            &self.overview_scroll
        } else {
            &self.search_scroll
        }
    }
    pub fn new(coordinator: Entity<AppCoordinator>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&coordinator, |this: &mut Self, _, cx| {
            this.revision += 1;
            this.follow_collections(cx);
            cx.notify();
        });
        Self {
            coordinator,
            cells: Vec::new(),
            revision: 0,
            synced: None,
            sort: Sort::default(),
            scroll: UniformListScrollHandle::new(),
            wheel: SmoothWheel::new(),
            focus: cx.focus_handle(),
            selected: None,
            cols: 2,
            page_request_generation: None,
            last_visible: Default::default(),
            subject: (Scope::Browse, MediaKind::Movie, String::new(), None, None),
            scope: Scope::Browse,
            contexts: Default::default(),
            library: LibraryFilters::default(),
            tab: Tab::default(),
            overview_scroll: ScrollHandle::new(),
            overview_wheel: SmoothWheel::new(),
            pending_scroll: None,
            artwork_generation: artwork::begin_generation("v3-browse", cx),
            search_mode: false,
            search_scroll: ScrollHandle::new(),
            search_wheel: SmoothWheel::new(),
            group_sizes: [0; 2],
            expanded: HashSet::new(),
            discover_cols: 2,
            discover_sizes: Vec::new(),
            discover_revision: 0,
            discover_scroll: ScrollHandle::new(),
            discover_wheel: SmoothWheel::new(),
            group_rows: Vec::new(),
            search_kind: MediaKind::Movie,
            pending_group: None,
            _observation: observation,
        }
    }
    /// Fixed brand wash over the canvas: identical for every scope and
    /// never derived from artwork. GPUI has no radial gradient, so each glow is a
    /// diagonal linear fade anchored in its corner.
    fn brand_wash(&self, cx: &App) -> impl IntoElement {
        let p = *theme::palette(cx);
        let (amber, violet) = brand_wash_alphas(theme(cx).mode);
        let glow = |angle: f32, color: Hsla, alpha: f32, reach: f32| {
            div().absolute().inset_0().bg(linear_gradient(
                angle,
                linear_color_stop(color.opacity(alpha), 0.),
                linear_color_stop(theme::transparent(color), reach),
            ))
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(p.canvas)
            .child(glow(135., p.accent, amber, 0.62))
            .child(glow(225., p.brand_wash, violet, 0.62))
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn card_keys(&self) -> Vec<String> {
        self.cells.iter().map(|c| c.title.key()).collect()
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn card_for_test(&self, index: usize) -> Entity<PosterCard> {
        self.cells[index].card.clone()
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn focused_key(&self, window: &Window, cx: &App) -> Option<String> {
        self.focused_cell(window, cx)
            .map(|i| self.cells[i].title.key())
    }
    pub(crate) fn scope(&self) -> Scope {
        self.scope
    }
    pub(crate) fn library_filters(&self) -> LibraryFilters {
        self.library
    }
    pub(crate) fn library_search(&self) -> &str {
        &self.contexts[Scope::MyKinema.index()].search
    }
    fn first_visible_row(&self) -> usize {
        self.scroll.0.borrow().base_handle.logical_scroll_top().0
    }
    fn focused_cell(&self, window: &Window, cx: &App) -> Option<usize> {
        self.cells
            .iter()
            .position(|c| c.card.read(cx).focus_handle(cx).is_focused(window))
    }
    /// Snapshot of this scope's selection, scroll and focus, taken before the
    /// window leaves it for Detail or the other scope.
    pub(crate) fn remember_context(&mut self, window: &Window, cx: &App) {
        let card_focused = self.focused_cell(window, cx).is_some();
        let row = self.first_visible_row();
        let ctx = &mut self.contexts[self.scope.index()];
        ctx.selected = self.selected.clone();
        ctx.scroll_row = row;
        ctx.card_focused = card_focused || ctx.card_focused && self.selected.is_some();
    }
    /// Switch scope, restoring the target scope's own selection and scroll.
    pub(crate) fn set_scope(&mut self, scope: Scope, window: &Window, cx: &mut Context<Self>) {
        self.enter_scope(scope, true, window, cx);
    }
    /// Native fixture seam: show the All grid for `filters`/`search` without a local read
    /// that would replace the seeded results.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn show_library_fixture(
        &mut self,
        filters: LibraryFilters,
        search: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.library = filters;
        self.tab = Tab::Grid(Default::default());
        self.contexts[Scope::MyKinema.index()].search = search.to_owned();
        self.enter_scope(Scope::MyKinema, false, window, cx);
        self.subject = self.current_subject(cx);
    }
    fn enter_scope(&mut self, scope: Scope, reload: bool, window: &Window, cx: &mut Context<Self>) {
        if scope == self.scope {
            return;
        }
        self.remember_context(window, cx);
        self.scope = scope;
        let ctx = self.contexts[scope.index()].clone();
        self.selected = ctx.selected;
        self.pending_scroll = Some(ctx.scroll_row).filter(|row| *row > 0);
        // Cards belong to one scope; the other's list is rebuilt from its source.
        self.cells.clear();
        self.synced = None;
        self.subject = self.current_subject(cx);
        self.last_visible = Default::default();
        self.page_request_generation = None;
        self.group_rows.clear();
        if scope != Scope::Discover {
            self.coordinator.update(cx, |c, _| c.close_discover());
        }
        if scope != Scope::MyKinema {
            self.coordinator.update(cx, |c, _| c.close_my_kinema());
        }
        if reload {
            match scope {
                Scope::Discover => self.coordinator.update(cx, |c, cx| {
                    c.note_discover_touched(false);
                    c.open_discover(cx);
                }),
                Scope::MyKinema => {
                    self.coordinator.update(cx, |c, cx| c.open_my_kinema(cx));
                    if self.tab != Tab::Overview {
                        self.reload_library(cx);
                    }
                }
                Scope::Browse => self.revisit(cx),
            }
        }
        cx.notify();
    }
    /// The provider grid is shown again: start over from the top when its
    /// titles are old or a refresh was waiting.
    fn revisit(&mut self, cx: &mut Context<Self>) {
        if self.coordinator.update(cx, |c, cx| c.revisit_browse(cx)) {
            self.selected = None;
            self.pending_scroll = None;
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }
    /// The user scrolled the grid or focused a card, so its cards must stay put.
    fn touched(&self, window: &Window, cx: &App) -> bool {
        self.scrolled_under_header() > Pixels::ZERO || self.focused_cell(window, cx).is_some()
    }
    /// The window came back to the foreground, possibly after a long time.
    pub(crate) fn window_activated(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.touched(window, cx) {
            return;
        }
        match self.scope {
            Scope::Discover => self.coordinator.update(cx, |c, cx| c.open_discover(cx)),
            Scope::Browse => self.revisit(cx),
            Scope::MyKinema => self.coordinator.update(cx, |c, cx| c.revisit_my_kinema(cx)),
        }
    }
    fn current_subject(&self, cx: &App) -> Subject {
        let state = self.coordinator.read(cx);
        match self.scope {
            Scope::Discover => (Scope::Discover, MediaKind::Movie, String::new(), None, None),
            Scope::Browse => (
                Scope::Browse,
                // Search covers both kinds: the kind control is not its subject.
                if state.searching() {
                    MediaKind::Movie
                } else {
                    state.kind
                },
                state.query.clone(),
                None,
                state
                    .browse_filters_apply()
                    .then(|| state.browse_filters().clone()),
            ),
            Scope::MyKinema => (
                Scope::MyKinema,
                MediaKind::Movie,
                self.library_search().to_owned(),
                Some((self.tab, self.library)),
                None,
            ),
        }
    }
    pub(crate) fn reload_library(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.tab.source() else {
            return;
        };
        let query = self.library.query(source, self.library_search());
        self.coordinator
            .update(cx, |c, cx| c.load_library(query, cx));
    }
    /// Apply new grid filters and search; results come from a fresh local query.
    pub(crate) fn set_library(
        &mut self,
        mut filters: LibraryFilters,
        search: &str,
        cx: &mut Context<Self>,
    ) {
        filters.set_kind(filters.kind);
        self.library = filters;
        self.contexts[Scope::MyKinema.index()].search = search.to_owned();
        self.coordinator
            .update(cx, |c, cx| c.set_my_kinema_kind(filters.kind, cx));
        if self.scope == Scope::MyKinema {
            self.reload_library(cx);
        }
        cx.notify();
    }
    pub(crate) fn clear_library_filters(&mut self, cx: &mut Context<Self>) {
        self.library.kind = Default::default();
        self.library.status = Default::default();
        self.contexts[Scope::MyKinema.index()].search.clear();
        self.reload_library(cx);
        cx.notify();
    }
    /// Issue a card-initiated write with the clicked title's identity.
    pub(crate) fn write(&mut self, write: CardWrite, cx: &mut Context<Self>) {
        // A rejected write is recorded by the coordinator as the latest failure
        // (with its exact Retry), which the window's single toast presents.
        let _ = self.coordinator.update(cx, |c, cx| match &write {
            CardWrite::Collected(t, key, saved) => c.set_collected(t, *key, *saved, cx),
            CardWrite::ContinueHidden(t) => c.set_continue_hidden(t, true, cx),
            CardWrite::Watched(t, watched) => c.set_movie_watched(t, *watched, cx),
            CardWrite::Dismissed(t, dismissed) => c.set_dismissed(t, *dismissed, cx),
        });
    }
    pub fn restore_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cell) = self
            .cells
            .iter()
            .find(|c| Some(c.title.key()) == self.selected)
        {
            cell.card.update(cx, |card, cx| card.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let subject = self.current_subject(cx);
        // Plain flags for the next page result; nothing needs a redraw.
        let touched = self.touched(window, cx);
        // While another window is in front, such as a player, nothing here is
        // under the user's hand.
        let in_front = window.is_window_active();
        self.coordinator.update(cx, |c, _| match self.scope {
            Scope::Discover => c.note_discover_touched(touched),
            Scope::Browse => c.note_browse_touched(touched),
            Scope::MyKinema => c.note_my_kinema_touched(touched && in_front),
        });
        let key = SyncKey {
            revision: self.revision,
            subject: subject.clone(),
            sort: self.sort,
            discover_cols: self.discover_cols,
            expanded: self.expanded.clone(),
        };
        if self.synced.as_ref() == Some(&key) {
            return;
        }
        self.synced = Some(key);
        if self.scope == Scope::Discover {
            let revision = self.coordinator.read(cx).discover.revision;
            if revision != self.discover_revision {
                self.discover_revision = revision;
                self.discover_scroll.set_offset(Point::default());
            }
            let rows = self.discover_titles(cx);
            self.discover_sizes = rows.iter().map(Vec::len).collect();
        }
        if self.overview() {
            let rows = self.overview_titles(cx);
            self.discover_sizes = rows.iter().map(Vec::len).collect();
        }
        let state = self.coordinator.read(cx);
        let search_mode = self.scope == Scope::Browse && state.searching();
        let search_groups =
            search_mode.then(|| GROUP_ORDER.map(|kind| state.search.group(kind).titles.clone()));
        let browse_kind = state.kind;
        let mut titles = match self.scope {
            Scope::Discover => self.discover_titles(cx).concat(),
            Scope::Browse => state.titles.clone(),
            Scope::MyKinema if self.tab == Tab::Overview => self.overview_titles(cx).concat(),
            Scope::MyKinema => state.library_titles.clone(),
        };
        // A same-query grid reload (or a failed one) with no rows yet keeps the
        // loaded cards, their focus and scroll instead of flashing an empty grid.
        let keep = self.scope == Scope::MyKinema
            && !self.overview()
            && titles.is_empty()
            && (state.library.busy() || state.library.error().is_some())
            && self.subject == subject
            && !self.cells.is_empty();
        if keep {
            self.finish_sync(cx);
            return;
        }
        let old_top = self.first_visible_row() * self.cols;
        let anchor = (self.subject == subject)
            .then(|| self.cells.get(old_top).map(|c| c.title.key()))
            .flatten();
        if search_mode && (!self.search_mode || browse_kind != self.search_kind) {
            // Entering search keeps its own scroll; a kind switch shows its group.
            if self.search_mode && self.subject == subject {
                self.pending_group = Some(group_index(browse_kind));
            }
            self.search_kind = browse_kind;
        }
        self.search_mode = search_mode;
        if self.subject != subject {
            self.subject = subject;
            self.selected = None;
            self.pending_scroll = None;
            self.pending_group = None;
            self.search_scroll.set_offset(Point::default());
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
            self.artwork_generation = artwork::begin_generation("v3-browse", cx);
            self.last_visible = Default::default();
        }

        // Provider facets order results server-side; the local sort only applies
        // where they cannot (search, or a provider without server-side filters).
        let sort = self.sort;
        let sort_titles = |titles: &mut Vec<BrowseTitle>| match sort {
            Sort::Provider => {}
            Sort::Title => titles.sort_by_key(|a| a.name().to_lowercase()),
            Sort::Year => titles.sort_by_key(|a| std::cmp::Reverse(a.year())),
            Sort::Rating => titles.sort_by(|a, b| {
                rating_order(
                    a.card_score().map(|s| s.value),
                    b.card_score().map(|s| s.value),
                )
            }),
        };
        if let Some(groups) = search_groups {
            // Grouped search sorts within each group; groups keep their order.
            self.group_sizes = [groups[0].len(), groups[1].len()];
            titles = groups
                .into_iter()
                .flat_map(|mut group| {
                    sort_titles(&mut group);
                    group
                })
                .collect();
        } else if self.scope == Scope::Browse && !self.coordinator.read(cx).browse_filters_apply() {
            sort_titles(&mut titles);
        }
        if self.cells.iter().map(|c| &c.title).eq(titles.iter()) {
            self.finish_sync(cx);
            return;
        }
        let old_keys: Vec<String> = self.cells.iter().map(|c| c.title.key()).collect();
        let focused_key = self.focused_cell(window, cx).map(|i| old_keys[i].clone());
        let mut fresh: Vec<BrowseTitle> = Vec::new();
        let mut old = std::mem::take(&mut self.cells);
        self.cells = titles
            .into_iter()
            .enumerate()
            .map(|(index, title)| {
                if let Some(i) = old.iter().position(|c| c.title == title) {
                    return old.remove(i);
                }
                let card = old
                    .iter()
                    .position(|c| c.title.key() == title.key())
                    .map(|i| old.remove(i).card)
                    .unwrap_or_else(|| {
                        cx.new(|cx| PosterCard::new(index, title.name().to_owned(), window, cx))
                    });
                card.update(cx, |card, cx| {
                    card.set_title(title.name().to_owned());
                    card.set_score(title.card_score());
                    card.year = title
                        .year()
                        .map(|y| y.to_string())
                        .unwrap_or_default()
                        .into();
                    card.series = title.kind() == MediaKind::Series;
                    let mut facts = Vec::new();
                    if let Some(year) = title.year() {
                        facts.push(year.to_string());
                    }
                    if card.series {
                        if let Some(n) = title.seasons() {
                            facts.push(format!("{n} seasons"));
                        }
                    } else if let Some(n) = title.runtime() {
                        facts.push(format!("{n} min"));
                    }
                    card.facts = facts.join(" · ").into();
                    card.genres = title
                        .genres()
                        .iter()
                        .take(2)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · ")
                        .into();
                    card.synopsis = title.overview().unwrap_or_default().to_owned().into();
                    cx.notify();
                });
                if !old_keys.contains(&title.key()) && !matches!(title, BrowseTitle::Local(_)) {
                    fresh.push(title.clone());
                }
                let mut subscriptions = Vec::new();
                let opened = title.clone();
                subscriptions.push(cx.subscribe(&card, move |this, _, _: &CardOpened, cx| {
                    this.selected = Some(opened.key());
                    cx.emit(OpenTitle::details(opened.clone()));
                }));
                let clicked = title.clone();
                subscriptions.push(cx.subscribe(
                    &card,
                    move |this, _, event: &MembershipRequested, cx| {
                        this.selected = Some(clicked.key());
                        let write = CardWrite::Collected(
                            clicked.clone(),
                            CollectionKey::Watchlist,
                            event.0,
                        );
                        this.write(write, cx);
                    },
                ));
                let played = title.clone();
                subscriptions.push(cx.subscribe(&card, move |this, _, _: &PlayRequested, cx| {
                    this.play_next(&played, cx);
                }));
                let removed = title.clone();
                subscriptions.push(
                    cx.subscribe(&card, move |this, _, _: &RemoveRequested, cx| {
                        this.write(CardWrite::ContinueHidden(removed.clone()), cx);
                    }),
                );
                let retried = title.clone();
                subscriptions.push(
                    cx.subscribe(&card, move |this, _, _: &MembershipRetry, cx| {
                        let title = retried.clone();
                        this.coordinator
                            .update(cx, |c, cx| c.load_personal(&[title], cx));
                    }),
                );
                Cell {
                    title,
                    card,
                    sig: None,
                    _subscriptions: subscriptions,
                }
            })
            .collect();
        if let Some(key) = anchor
            && let Some(index) = self.cells.iter().position(|c| c.title.key() == key)
            && index != old_top
        {
            self.scroll
                .scroll_to_item_strict(index / self.cols, ScrollStrategy::Top);
        }
        // Keep focus by title; when the focused card left the list, move to the
        // next card, else the previous, else the grid (the empty state follows).
        let new_keys: Vec<String> = self.cells.iter().map(|c| c.title.key()).collect();
        let tracked = focused_key.clone().or_else(|| self.selected.clone());
        if let Some(key) = tracked
            && !new_keys.contains(&key)
        {
            let target = refocus(&old_keys, &new_keys, &key);
            self.selected = target.map(|i| new_keys[i].clone());
            if focused_key.is_some() {
                match target {
                    Some(i) => self.cells[i]
                        .card
                        .update(cx, |card, cx| card.focus(window, cx)),
                    None => self.focus.focus(window, cx),
                }
            }
        }
        if !fresh.is_empty() {
            let coordinator = self.coordinator.clone();
            cx.defer(move |cx| coordinator.update(cx, |c, cx| c.load_personal(&fresh, cx)));
        }
        self.finish_sync(cx);
    }
    /// Shared per-frame tail: card state from the coordinator, then pending scroll.
    fn finish_sync(&mut self, cx: &mut Context<Self>) {
        let views: Vec<PersonalView> = {
            let state = self.coordinator.read(cx);
            self.cells
                .iter()
                .map(|c| state.personal(&c.title))
                .collect()
        };
        let weak = cx.entity().downgrade();
        let scope = self.scope;
        let now = crate::controllers::coordinator::unix_millis();
        // Where the user stands with a title is My Kinema's subject only.
        let faces: Vec<CardFace> = {
            let state = &self.coordinator.read(cx).my_kinema;
            self.cells
                .iter()
                .map(|cell| {
                    state
                        .placement(&cell.title)
                        .filter(|_| scope == Scope::MyKinema)
                        .map(|placement| card_face(placement, now))
                        .unwrap_or_default()
                })
                .collect()
        };
        let collections: CustomCollections = {
            let state = &self.coordinator.read(cx).my_kinema;
            state
                .collections
                .iter()
                .filter(|collection| collection.key.custom().is_some())
                .map(|collection| {
                    (
                        collection.key,
                        state.collection_label(collection.key).into(),
                    )
                })
                .collect()
        };
        for ((cell, view), face) in self.cells.iter_mut().zip(views).zip(faces) {
            let status = membership_status(&view);
            let sig = MenuSig::of(&view, scope, &face, collections.clone());
            cell.card.update(cx, |card, cx| {
                if card.membership != status {
                    card.membership = status;
                    cx.notify();
                }
                let shown = CardFace {
                    caption: card.caption.clone(),
                    progress: card.progress,
                    continues: card.continues,
                };
                if shown != face {
                    card.caption = face.caption;
                    card.progress = face.progress;
                    card.continues = face.continues;
                    cx.notify();
                }
            });
            if cell.sig.as_ref() != Some(&sig) {
                let items = card_menu(weak.clone(), self.coordinator.clone(), &cell.title, &sig);
                cell.sig = Some(sig);
                cell.card.update(cx, |card, cx| {
                    card.menu = items;
                    cx.notify();
                });
            }
        }
        if let Some(row) = self.pending_scroll
            && !self.cells.is_empty()
        {
            self.pending_scroll = None;
            self.scroll.scroll_to_item_strict(
                row.min((self.cells.len() - 1) / self.cols),
                ScrollStrategy::Top,
            );
        }
    }
    /// Opens a title and plays what Continue watching offers for it.
    fn play_next(&mut self, title: &BrowseTitle, cx: &mut Context<Self>) {
        self.selected = Some(title.key());
        let next = self
            .coordinator
            .read(cx)
            .my_kinema
            .placement(title)
            .and_then(|placement| placement.next);
        cx.emit(OpenTitle {
            title: title.clone(),
            play: next.map(|next| next.episode),
        });
    }
}

fn action_item(
    label: &str,
    disabled_reason: Option<&str>,
    handler: impl Fn(&mut Window, &mut App) + 'static,
) -> MenuItem {
    MenuItem::action(label.to_owned(), handler)
        .disabled_because(disabled_reason.map(|r| r.to_owned().into()))
}

/// Context menu for one card; collection and watched commands act on the clicked title.
fn card_menu(
    browse: WeakEntity<Browse>,
    coordinator: Entity<AppCoordinator>,
    title: &BrowseTitle,
    sig: &MenuSig,
) -> Vec<MenuItem> {
    let weak = browse.clone();
    let open = title.clone();
    let mut items = vec![menu_item("Open details", move |_, cx| {
        let _ = weak.update(cx, |this, cx| {
            this.selected = Some(open.key());
            cx.emit(OpenTitle::details(open.clone()));
        });
    })];
    if title.kind() == MediaKind::Movie && title.imdb().is_some() {
        let weak = browse.clone();
        let movie = title.clone();
        items.push(menu_item("Find streams", move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.selected = Some(movie.key());
                if let Some(id) = movie.imdb() {
                    this.coordinator.update(cx, |c, cx| {
                        if let Some(settings) = &c.settings {
                            c.sources(
                                settings.indexer,
                                kinema_core::sources::PlaybackTarget::Movie(id.clone()),
                                cx,
                            );
                        }
                    });
                }
                cx.emit(OpenTitle::details(movie.clone()));
            });
        }));
    }
    let blocked = if sig.pending {
        Some("Saving…")
    } else if sig.failed {
        Some("Saved state unavailable")
    } else if sig.member.is_none() {
        Some("Checking saved state…")
    } else {
        None
    };
    if sig.continues {
        let weak = browse.clone();
        let target = title.clone();
        items.insert(
            0,
            menu_item(
                if sig.resumes { "Resume" } else { "Play next" },
                move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.play_next(&target, cx));
                },
            ),
        );
        let weak = browse.clone();
        let target = title.clone();
        items.push(
            action_item("Remove from Continue watching", blocked, move |_, cx| {
                let write = CardWrite::ContinueHidden(target.clone());
                let _ = weak.update(cx, |this, cx| this.write(write, cx));
            })
            .shortcut("Del"),
        );
    }
    let collect = |label: String, key: CollectionKey, saved: bool| {
        let weak = browse.clone();
        let target = title.clone();
        action_item(&label, blocked, move |_, cx| {
            let write = CardWrite::Collected(target.clone(), key, !saved);
            let _ = weak.update(cx, |this, cx| this.write(write, cx));
        })
    };
    let member = |key| sig.member.as_ref().is_some_and(|keys| keys.contains(&key));
    for (key, name) in [
        (CollectionKey::Watchlist, "Watchlist"),
        (CollectionKey::Favorites, "Favorites"),
    ] {
        let saved = member(key);
        let label = if saved {
            format!("Remove from {name}")
        } else {
            format!("Add to {name}")
        };
        items.push(collect(label, key, saved));
    }
    let mut own: Vec<MenuItem> = sig
        .collections
        .iter()
        .map(|(key, name)| collect(name.to_string(), *key, member(*key)).checked(member(*key)))
        .collect();
    if !own.is_empty() {
        own.push(MenuItem::Separator);
    }
    let namer = coordinator.clone();
    let first = title.clone();
    own.push(action_item("New collection", blocked, move |_, cx| {
        let naming = CollectionNaming::New(Some(Box::new(first.clone())));
        namer.update(cx, |c, cx| c.name_collection(naming, cx));
    }));
    items.push(MenuItem::Submenu {
        label: "Collections".into(),
        items: own,
    });
    if title.kind() == MediaKind::Movie {
        let watched = sig.watched.unwrap_or(false);
        let weak = browse.clone();
        let target = title.clone();
        items.push(action_item(
            super::detail::labels::mark(watched),
            blocked,
            move |_, cx| {
                let target = target.clone();
                let _ = weak.update(cx, |this, cx| {
                    this.write(CardWrite::Watched(target, !watched), cx)
                });
            },
        ));
    }
    if sig.discover || sig.dismissed {
        let dismiss = !sig.dismissed;
        let weak = browse.clone();
        let target = title.clone();
        items.push(action_item(
            if dismiss {
                "Not interested"
            } else {
                "Show in Discover again"
            },
            blocked,
            move |_, cx| {
                let target = target.clone();
                let _ = weak.update(cx, |this, cx| {
                    this.write(CardWrite::Dismissed(target, dismiss), cx)
                });
            },
        ));
    }
    if sig.failed {
        let retry = title.clone();
        let coordinator = coordinator.clone();
        items.push(action_item("Retry saved state", None, move |_, cx| {
            let retry = retry.clone();
            coordinator.update(cx, |c, cx| c.load_personal(&[retry], cx));
        }));
    }
    let copy = title.name().to_owned();
    items.push(menu_item("Copy title", move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
    }));
    if let Some(id) = title.imdb() {
        let id = id.as_str().to_owned();
        let external = id.clone();
        items.push(menu_item("Copy IMDb ID", move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(id.clone()))
        }));
        items.push(menu_item("Open on IMDb", move |_, cx| {
            cx.open_url(&format!("https://www.imdb.com/title/{external}/"))
        }));
    }
    let refresh_title = title.clone();
    items.push(menu_item("Refresh metadata", move |_, cx| {
        coordinator.update(cx, |c, cx| c.title_details(&refresh_title, true, cx))
    }));
    items
}
impl Browse {
    /// Stale results: loaded cards stay on screen after a failed request, and a
    /// sticky toast names the failure and offers Retry.
    pub(crate) fn toast_spec(&self, cx: &mut Context<Self>) -> Option<ToastSpec> {
        if self.scope == Scope::Discover {
            return self.discover_toast(cx);
        }
        if self.overview() {
            return self.overview_toast(cx);
        }
        let library = self.scope == Scope::MyKinema;
        let error = {
            let state = self.coordinator.read(cx);
            if library {
                state.library.error().map(str::to_owned)
            } else {
                state.collection.error().map(str::to_owned)
            }
        };
        let error = error.filter(|_| !self.cells.is_empty())?;
        let coordinator = self.coordinator.clone();
        let weak = cx.entity().downgrade();
        Some(
            ToastSpec::new(
                if library {
                    "browse-stale-library"
                } else {
                    "browse-stale-page"
                },
                AlertTone::Warning,
                "Showing previous results",
            )
            .body(error)
            .action("Retry", move |_, cx| {
                if library {
                    // A failed page keeps loaded cards; reload only if none remain.
                    if coordinator.read(cx).library_titles.is_empty() {
                        let _ = weak.update(cx, |b, cx| b.reload_library(cx));
                    } else {
                        coordinator.update(cx, |c, cx| c.next_library_page(cx));
                    }
                } else {
                    coordinator.update(cx, |c, cx| c.retry_page(cx))
                }
            }),
        )
    }
}

/// Placeholder cards for one row of posters.
fn skeleton_row(cols: usize, width: f32) -> AnyElement {
    div()
        .h(px(width * theme::layout::poster::POSTER_ASPECT))
        .flex()
        .gap(theme::layout::GRID_GAP)
        .children((0..cols).map(|_| SkeletonCard::new(width).into_any_element()))
        .into_any_element()
}

/// Headed groups, shared by search results, Discover and Overview.
impl Browse {
    /// Requests artwork and enrichment for the rows on screen and returns the
    /// cards that may show their artwork.
    fn prepare_rows(
        &mut self,
        rows: &[GroupRow],
        row_height: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<usize> {
        let overscan = theme::layout::browse::SEARCH_OVERSCAN_ROWS;
        let scroll = self.group_scroll();
        // Visible children come from the previous layout; until the rows are
        // laid out, assume the first screenful.
        let visible = if !rows.is_empty() && scroll.children_count() == rows.len() {
            scroll.top_item().saturating_sub(overscan)
                ..(scroll.bottom_item() + 1 + overscan).min(rows.len())
        } else {
            let screen =
                (f32::from(crate::ui::blocks::window_frame::content_size(window, cx).height)
                    / row_height)
                    .ceil() as usize;
            0..rows.len().min(screen + 2 + overscan)
        };
        let visible_cards: Vec<usize> = rows[visible]
            .iter()
            .filter_map(|row| match row {
                GroupRow::Cards(range) => Some(range.clone()),
                _ => None,
            })
            .flatten()
            .filter(|i| *i < self.cells.len())
            .collect();
        let keys = visible_cards
            .iter()
            .filter_map(|i| self.cells[*i].title.poster_url())
            .filter_map(|url| artwork::ArtworkKey::new(artwork::ArtworkKind::Poster, url))
            .collect();
        artwork::request_window("v3-browse", self.artwork_generation, keys, cx);
        let ids = crate::controllers::enrichment::VisibleCards::of(
            visible_cards.iter().map(|i| &self.cells[*i].title),
        );
        if ids != self.last_visible {
            self.last_visible.clone_from(&ids);
            let coordinator = self.coordinator.clone();
            cx.defer(move |cx| {
                coordinator.update(cx, |c, cx| c.note_visible_titles(ids, cx));
            });
        }
        visible_cards
    }

    fn cards_row(
        &self,
        range: Range<usize>,
        visible_cards: &[usize],
        width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut cards = Vec::with_capacity(range.len());
        for index in range {
            let Some(cell) = self.cells.get(index) else {
                continue;
            };
            let image = if visible_cards.contains(&index) {
                cell.title.poster_url().and_then(|url| {
                    match artwork::lookup_or_request("v3-browse", self.artwork_generation, url, cx)
                    {
                        ArtworkState::Ready(image) => Some(image),
                        _ => None,
                    }
                })
            } else {
                None
            };
            #[cfg(feature = "ui-probe")]
            let image = self
                .coordinator
                .read(cx)
                .fixture_art
                .get(&cell.title.key())
                .cloned()
                .or(image);
            cell.card.update(cx, |card, cx| {
                // Cached views re-render only when notified.
                if card.set_layout(width, image) {
                    cx.notify();
                }
            });
            cards.push(
                div()
                    .id(("poster-cell", index))
                    .flex_none()
                    .w(px(width))
                    .child(PosterCard::cached_in(&cell.card, width))
                    .into_any_element(),
            );
        }
        div()
            .h(px(width * 1.5))
            .flex()
            .gap(theme::layout::GRID_GAP)
            .children(cards)
            .into_any_element()
    }

    /// The scroller; `children` are its direct children, one per group row.
    fn group_list(
        &mut self,
        id: &'static str,
        children: Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = theme::metrics(cx);
        let scroll = self.group_scroll().clone();
        let wheel = if self.scope == Scope::Discover {
            &mut self.discover_wheel
        } else if self.scope == Scope::MyKinema {
            &mut self.overview_wheel
        } else {
            &mut self.search_wheel
        };
        let wheel = wheel.listener(&scroll, Axis::Y, window, cx);
        div()
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .on_scroll_wheel(wheel)
            // Rows scroll under the transparent header; the inset keeps the
            // first header clear of it at scroll top.
            .pt(m.page_top())
            .pb(m.page_inset.y)
            .px(m.page_inset.x)
            .flex()
            .flex_col()
            .gap(theme::layout::GRID_GAP)
            .children(children)
            .into_any_element()
    }
}

/// Group heading and the plural noun used in its notices.
fn group_label(kind: MediaKind) -> (&'static str, &'static str) {
    match kind {
        MediaKind::Movie => ("Movies", "movies"),
        MediaKind::Series => ("Series", "series"),
    }
}

impl Browse {
    /// Grouped search: Movies then Series, each with its own loading,
    /// failure, empty and "show more" state. Returns the element and whether
    /// it is the scrolling list (which insets itself under the header).
    fn search_content(
        &mut self,
        cols: usize,
        width: f32,
        row_height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, bool) {
        let state = self.coordinator.read(cx);
        let query = state.query.trim().to_owned();
        let errors =
            GROUP_ORDER.map(|kind| state.search.group(kind).resource.error().map(str::to_owned));
        let first_error = state.search.error().map(str::to_owned);
        let coordinator = self.coordinator.clone();
        let views = match search_view(state.search.statuses()) {
            SearchView::NoMatches => {
                self.group_rows.clear();
                let element = div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(StateView::new("search-empty", ViewState::Empty).empty(
                        IconName::Search,
                        format!("No movies or series match “{query}”"),
                        Some("Check the spelling or try a different search.".into()),
                    ))
                    .child(
                        Button::new("search-clear", "Clear search").on_click(move |_, _, cx| {
                            coordinator.update(cx, |c, cx| c.load(c.kind, String::new(), true, cx))
                        }),
                    )
                    .into_any_element();
                return (element, false);
            }
            SearchView::Unavailable => {
                // Both kinds failed: a service failure, never "no results".
                self.group_rows.clear();
                let element = StateView::new("search-error", ViewState::Error)
                    .message(first_error.unwrap_or_else(|| "Search failed.".into()))
                    .on_retry(move |_, cx| coordinator.update(cx, |c, cx| c.retry_search(None, cx)))
                    .into_any_element();
                return (element, false);
            }
            SearchView::Groups(views) => views,
        };
        let rows = search_rows(views, self.group_sizes, cols);
        let visible_cards = self.prepare_rows(&rows, row_height, window, cx);
        if let Some(group) = self.pending_group
            && self.search_scroll.children_count() == rows.len()
        {
            self.pending_group = None;
            let header = rows.iter().position(|r| *r == GroupRow::Header(group));
            if let (Some(first), Some(target)) = (
                self.search_scroll.bounds_for_item(0),
                header.and_then(|ix| self.search_scroll.bounds_for_item(ix)),
            ) {
                let distance = (target.top() - first.top()).max(Pixels::ZERO);
                let y = distance.min(self.search_scroll.max_offset().y);
                self.search_scroll.set_offset(point(Pixels::ZERO, -y));
            }
        }
        let p = *theme::palette(cx);
        let mut children = Vec::with_capacity(rows.len());
        for row in &rows {
            let element = match row {
                GroupRow::Header(group) => {
                    let kind = GROUP_ORDER[*group];
                    let count = self.group_sizes[*group];
                    let mut section = Section::new(group_label(kind).0).overline();
                    if count > 0 {
                        section = section.count(count);
                    }
                    div()
                        .id(("search-group", *group))
                        .when(*group > 0, |el| {
                            el.pt(theme::layout::browse::SEARCH_GROUP_GAP)
                        })
                        .child(section)
                        .into_any_element()
                }
                GroupRow::Skeleton(_) => skeleton_row(cols, width),
                GroupRow::Notice(group) => {
                    let kind = GROUP_ORDER[*group];
                    let noun = group_label(kind).1;
                    if views[*group] == GroupView::Failed {
                        let coordinator = self.coordinator.clone();
                        div()
                            .max_w(theme::layout::browse::SEARCH_NOTICE_MAX_WIDTH)
                            .child(
                                Alert::new(AlertTone::Error, format!("Couldn’t search {noun}"))
                                    .body(errors[*group].clone().unwrap_or_default())
                                    .action(
                                        Button::new(("search-retry", *group), "Retry").on_click(
                                            move |_, _, cx| {
                                                coordinator.update(cx, |c, cx| {
                                                    c.retry_search(Some(kind), cx)
                                                })
                                            },
                                        ),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_2)
                            .child(format!("No {noun} match “{query}”."))
                            .into_any_element()
                    }
                }
                GroupRow::Footer(group) => {
                    let kind = GROUP_ORDER[*group];
                    let noun = group_label(kind).1;
                    let coordinator = self.coordinator.clone();
                    match views[*group] {
                        GroupView::Results {
                            footer: GroupFooter::Failed,
                        } => div()
                            .max_w(theme::layout::browse::SEARCH_NOTICE_MAX_WIDTH)
                            .child(
                                Alert::new(
                                    AlertTone::Warning,
                                    format!("Couldn’t load more {noun}"),
                                )
                                .body(errors[*group].clone().unwrap_or_default())
                                .action(
                                    Button::new(("search-retry-more", *group), "Retry").on_click(
                                        move |_, _, cx| {
                                            coordinator
                                                .update(cx, |c, cx| c.retry_search(Some(kind), cx))
                                        },
                                    ),
                                ),
                            )
                            .into_any_element(),
                        _ => div()
                            .flex()
                            .child(
                                Button::new(("search-more", *group), format!("Show more {noun}"))
                                    .variant(ButtonVariant::Secondary)
                                    .on_click(move |_, _, cx| {
                                        coordinator
                                            .update(cx, |c, cx| c.more_search_results(kind, cx))
                                    }),
                            )
                            .into_any_element(),
                    }
                }
                GroupRow::Cards(range) => self.cards_row(range.clone(), &visible_cards, width, cx),
            };
            children.push(element);
        }
        self.group_rows = rows;
        let element = self.group_list("v3-search-groups", children, window, cx);
        (element, true)
    }
}

impl Render for Browse {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let preferred = self
            .coordinator
            .read(cx)
            .settings
            .as_ref()
            .map(|s| s.poster_size.preferred_width())
            .unwrap_or(172.);
        let (cols, width) = columns(
            f32::from(crate::ui::blocks::window_frame::content_size(window, cx).width),
            preferred,
            m.page_inset.x,
        );
        self.discover_cols = cols;
        self.sync(window, cx);
        if cols != self.cols {
            let anchor = self.scroll.0.borrow().base_handle.logical_scroll_top().0 * self.cols;
            self.cols = cols;
            self.scroll
                .scroll_to_item_strict(anchor / cols, ScrollStrategy::Top);
        }
        let row_height = width * 1.5 + f32::from(theme::layout::GRID_GAP);
        let groups = if self.scope == Scope::Discover {
            Some(self.discover_content(cols, width, row_height, window, cx))
        } else if self.overview() {
            Some(self.overview_content(cols, width, row_height, window, cx))
        } else {
            self.search_mode
                .then(|| self.search_content(cols, width, row_height, window, cx))
        };
        let state = self.coordinator.read(cx);
        let scope = self.scope;
        let library = scope == Scope::MyKinema;
        let has_more = library && state.library_has_more;
        let count = self.cells.len();
        let (busy, append_in_flight, generation, error, query) = if library {
            (
                state.library.busy(),
                state.library.busy() && has_more && count > 0,
                state.library.generation(),
                state.library.error().map(str::to_owned),
                self.library_search().to_owned(),
            )
        } else {
            (
                state.collection.busy(),
                state.append_in_flight(),
                state.collection.generation(),
                state.collection.error().map(str::to_owned),
                state.query.clone(),
            )
        };
        let filtered = library && self.library.is_filtered(&query);
        let mut is_list = !(count == 0 && !busy);
        let top_inset = m.page_top();
        let content = if let Some((content, list)) = groups {
            is_list = list;
            content
        } else if count == 0 && !busy {
            let coordinator = self.coordinator.clone();
            let weak_retry = cx.entity().downgrade();
            if let Some(message) = error.clone() {
                // A failed request is never presented as "no results".
                StateView::new("browse-error", ViewState::Error)
                    .message(message)
                    .on_retry(move |_, cx| {
                        if library {
                            let _ = weak_retry.update(cx, |b, cx| b.reload_library(cx));
                        } else {
                            coordinator
                                .update(cx, |c, cx| c.load(c.kind, c.query.clone(), true, cx))
                        }
                    })
                    .into_any_element()
            } else if library {
                let weak = cx.entity().downgrade();
                let (title, hint, label, request) = if filtered {
                    (
                        "No titles match",
                        "Try different words or relax the filters.",
                        "Clear search and filters",
                        BrowseRequest::ClearLibraryFilters,
                    )
                } else {
                    let (title, hint) = self.empty_grid();
                    (title, hint, "Open Browse", BrowseRequest::ShowBrowse)
                };
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(StateView::new("library-empty", ViewState::Empty).empty(
                        IconName::Bookmark,
                        title,
                        Some(hint.into()),
                    ))
                    .child(
                        Button::new("library-action", label).on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |_, cx| cx.emit(request));
                        }),
                    )
                    .into_any_element()
            } else {
                let (title, hint) = if query.is_empty() {
                    (
                        "Nothing to show here".to_owned(),
                        Some("This collection has no titles right now.".into()),
                    )
                } else {
                    (
                        format!("No titles match “{query}”"),
                        Some("Check the spelling or try a different search.".into()),
                    )
                };
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(StateView::new("browse-empty", ViewState::Empty).empty(
                        IconName::Search,
                        title,
                        hint,
                    ))
                    .when(!query.is_empty(), |el| {
                        el.child(Button::new("collection-action", "Clear search").on_click(
                            move |_, _, cx| {
                                coordinator
                                    .update(cx, |c, cx| c.load(c.kind, String::new(), true, cx))
                            },
                        ))
                    })
                    .into_any_element()
            }
        } else {
            let layout = LoadingLayout::new(
                count,
                cols,
                (f32::from(crate::ui::blocks::window_frame::content_size(window, cx).height)
                    / row_height)
                    .ceil() as usize
                    + 2,
                busy,
                append_in_flight,
            );
            let rows = layout.rows();
            // My Kinema pages stop at the end of the local result set.
            let failed = error.is_some() || (library && !has_more);
            let wheel =
                self.wheel
                    .listener(&self.scroll.0.borrow().base_handle, Axis::Y, window, cx);
            uniform_list(
                "v3-poster-grid",
                rows,
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    // GPUI also invokes the renderer with one measurement row.
                    // Only the multi-row viewport pass may evict offscreen art.
                    for (i, cell) in this.cells.iter().enumerate() {
                        if range.len() > 1 && (i < range.start * cols || i >= range.end * cols) {
                            cell.card.update(cx, |card, cx| {
                                if card.set_art(None) {
                                    cx.notify();
                                }
                            });
                        }
                    }
                    if range.len() > 1 {
                        let keys = (range.start..range.end)
                            .chain(range.end..range.end.saturating_add(2).min(rows))
                            .chain(range.start.saturating_sub(2)..range.start)
                            .flat_map(|row| row * cols..(row + 1) * cols)
                            .filter_map(|index| this.cells.get(index))
                            .filter_map(|cell| cell.title.poster_url())
                            .filter_map(|url| {
                                artwork::ArtworkKey::new(artwork::ArtworkKind::Poster, url)
                            })
                            .collect();
                        artwork::request_window("v3-browse", this.artwork_generation, keys, cx);
                    }
                    if range.len() > 1 {
                        // Visible rows only; a changed set is debounced by the
                        // coordinator, never submitted from this render pass.
                        let ids = crate::controllers::enrichment::VisibleCards::of(
                            (range.start * cols..(range.end * cols).min(count))
                                .filter_map(|index| this.cells.get(index))
                                .map(|cell| &cell.title),
                        );
                        if ids != this.last_visible {
                            this.last_visible.clone_from(&ids);
                            let coordinator = this.coordinator.clone();
                            cx.defer(move |cx| {
                                coordinator.update(cx, |c, cx| c.note_visible_titles(ids, cx));
                            });
                        }
                    }
                    if layout.should_request(
                        &range,
                        busy,
                        failed,
                        generation,
                        this.page_request_generation,
                    ) {
                        // Renderers also run during measurement. Defer mutation until
                        // after layout, and admit at most one request per generation.
                        this.page_request_generation = Some(generation);
                        let coordinator = this.coordinator.clone();
                        cx.defer(move |cx| {
                            coordinator.update(cx, |c, cx| {
                                if library {
                                    if c.library.generation() == generation {
                                        c.next_library_page(cx);
                                    }
                                } else if c.collection.generation() == generation {
                                    c.next_page(cx);
                                }
                            });
                        });
                    }
                    range
                        .map(|row| {
                            let mut cards = Vec::new();
                            if row >= layout.title_rows {
                                return div()
                                    .h(px(row_height))
                                    .flex()
                                    .gap(theme::layout::GRID_GAP)
                                    .children(
                                        (0..layout.skeleton_count().min(cols))
                                            .map(|_| SkeletonCard::new(width).into_any_element()),
                                    );
                            }
                            for index in row * cols..((row + 1) * cols).min(count) {
                                let cell = &this.cells[index];
                                let image = cell.title.poster_url().and_then(|url| {
                                    match artwork::lookup_or_request(
                                        "v3-browse",
                                        this.artwork_generation,
                                        url,
                                        cx,
                                    ) {
                                        ArtworkState::Ready(image) => Some(image),
                                        _ => None,
                                    }
                                });
                                #[cfg(feature = "ui-probe")]
                                let image = this
                                    .coordinator
                                    .read(cx)
                                    .fixture_art
                                    .get(&cell.title.key())
                                    .cloned()
                                    .or(image);
                                cell.card.update(cx, |card, cx| {
                                    // Cached views re-render only when notified.
                                    if card.set_layout(width, image) {
                                        cx.notify();
                                    }
                                });
                                cards.push(
                                    div()
                                        .id(("poster-cell", index))
                                        .flex_none()
                                        .w(px(width))
                                        .child(PosterCard::cached_in(&cell.card, width))
                                        .into_any_element(),
                                );
                            }
                            // While appending, the partial last row is completed
                            // with placeholders so the loading block reads as one grid.
                            if row + 1 == layout.title_rows && layout.skeleton_rows > 0 {
                                let missing = cols * layout.title_rows - count;
                                cards.extend(
                                    (0..missing)
                                        .map(|_| SkeletonCard::new(width).into_any_element()),
                                );
                            }
                            div()
                                .h(px(row_height))
                                .flex()
                                .gap(theme::layout::GRID_GAP)
                                .children(cards)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .on_scroll_wheel(wheel)
            // Rows scroll under the transparent header; the inset keeps the
            // first row clear of it at scroll top.
            .pt(top_inset)
            .pb(m.page_inset.y)
            .px(m.page_inset.x)
            .size_full()
            .into_any_element()
        };
        // Non-list states start below the floating header; the list insets itself
        // so its rows can scroll under it.
        let content = if is_list {
            content
        } else {
            div()
                .size_full()
                .px(m.page_inset.x)
                .pb(m.page_inset.y)
                .pt(m.page_top())
                .child(content)
                .into_any_element()
        };
        div()
            .id("v3-browse")
            .track_focus(&self.focus)
            .key_context("KinemaBrowse")
            .size_full()
            .min_h_0()
            .relative()
            .flex()
            .flex_col()
            .bg(p.canvas)
            .text_color(p.ink_1)
            .text(TextRole::Body)
            .child(self.brand_wash(cx))
            .child(self.wheel.probe(&self.scroll.0.borrow().base_handle))
            .child(self.search_wheel.probe(&self.search_scroll))
            .child(self.discover_wheel.probe(&self.discover_scroll))
            .child(self.overview_wheel.probe(&self.overview_scroll))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let current = this
                    .cells
                    .iter()
                    .position(|c| c.card.read(cx).focus_handle(cx).is_focused(window))
                    .or_else(|| {
                        this.cells
                            .iter()
                            .position(|c| Some(c.title.key()) == this.selected)
                    });
                let key = event.keystroke.key.as_str();
                let key = if event.keystroke.modifiers.control || event.keystroke.modifiers.platform
                {
                    match key {
                        "home" => "loaded-home",
                        "end" => "loaded-end",
                        _ => key,
                    }
                } else {
                    key
                };
                if key == "enter" {
                    if let Some(i) = current {
                        cx.emit(OpenTitle::details(this.cells[i].title.clone()));
                        cx.stop_propagation();
                    }
                    return;
                }
                let page_rows =
                    (f32::from(crate::ui::blocks::window_frame::content_size(window, cx).height)
                        / row_height)
                        .floor() as usize;
                let target = if this.grouped() {
                    navigate_rows(current, key, &card_rows(&this.group_rows), page_rows)
                } else {
                    navigate(current, key, cols, this.cells.len(), page_rows)
                };
                if let Some(i) = target.filter(|i| *i < this.cells.len()) {
                    let key = this.cells[i].title.key();
                    this.selected = Some(key.clone());
                    if this.grouped() {
                        if let Some(child) = this.group_rows.iter().position(
                            |row| matches!(row, GroupRow::Cards(range) if range.contains(&i)),
                        ) {
                            this.group_scroll().scroll_to_item(child);
                        }
                    } else {
                        this.scroll.scroll_to_item(i / cols, ScrollStrategy::Top);
                    }
                    this.cells[i]
                        .card
                        .update(cx, |card, cx| card.focus(window, cx));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .children(library.then(|| self.my_kinema_tabs(cx)))
            .child(div().flex_1().min_h_0().child(content))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn grid_fills_width() {
        let inset = theme::Metrics::pointer().page_inset.x;
        let (n, w) = columns(1280., 172., inset);
        assert_eq!(n, 6);
        assert!((n as f32 * w + (n - 1) as f32 * 12. + 40. - 1280.).abs() < 0.01);
        assert_eq!(columns(100., 172., inset).0, 2);
    }
    #[::core::prelude::v1::test]
    fn brand_wash_is_faint_and_dimmer_in_light() {
        let (dark_amber, dark_violet) = brand_wash_alphas(Mode::Dark);
        let (light_amber, light_violet) = brand_wash_alphas(Mode::Light);
        assert_eq!((dark_amber, dark_violet), (0.16, 0.10));
        assert!(light_amber < dark_amber && light_violet < dark_violet);
    }
    #[::core::prelude::v1::test]
    fn sort_labels_are_user_facing() {
        let labels: Vec<_> = Sort::options().into_iter().map(|(_, l)| l).collect();
        assert_eq!(labels, ["Popular", "Title A–Z", "Newest", "Rating"]);
    }
    #[::core::prelude::v1::test]
    fn unknown_is_last_zero_is_numeric() {
        let mut ratings = [None, Some(0.), Some(8.1)];
        ratings.sort_by(|a, b| rating_order(*a, *b));
        assert_eq!(ratings, [Some(8.1), Some(0.), None]);
    }
    #[::core::prelude::v1::test]
    fn keyboard_edges_and_pages() {
        assert_eq!(navigate(None, "end", 6, 14, 2), Some(5));
        assert_eq!(navigate(Some(7), "home", 6, 14, 2), Some(6));
        assert_eq!(navigate(Some(7), "end", 6, 14, 2), Some(11));
        assert_eq!(navigate(Some(7), "loaded-home", 6, 14, 2), Some(0));
        assert_eq!(navigate(None, "loaded-end", 6, 14, 2), Some(13));
        assert_eq!(navigate(Some(11), "down", 6, 14, 2), Some(13));
        assert_eq!(navigate(Some(13), "down", 6, 14, 2), Some(13));
        assert_eq!(navigate(Some(1), "pagedown", 6, 14, 2), Some(13));
        assert_eq!(navigate(Some(0), "left", 6, 14, 2), Some(0));
        assert_eq!(navigate(None, "home", 6, 0, 2), None);
    }
}
