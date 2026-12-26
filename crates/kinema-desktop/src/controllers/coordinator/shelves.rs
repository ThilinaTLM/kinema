//! My Kinema as shown: the shelves derived from the watch history, the user's
//! collections, and which page the app opens on.
//!
//! The catalog worker answers from storage. One request runs at a time; a change
//! that arrives meanwhile asks once more. Cards never move under the user: while
//! the page is touched, an answer only moves the titles the user acted on.
use super::*;
use crate::catalog::{
    library::{Collection, LibraryEntry, ShelvesPage, ShelvesRequest},
    show_refresh::ShowRefreshRequest,
};
use kinema_core::{
    library::{
        CollectionId, CollectionKey, EpisodeId, LibraryKind, TitleId, reserved_collection_name,
        same_collection_name,
    },
    shelves::{Placement, Shelf},
};
use std::time::Duration;

/// Titles read per shelf: more than one line of the widest window.
const PER_SHELF: usize = 30;
/// Ends the refresh rounds even if attempts cannot be recorded.
const MAX_ROUNDS: u8 = 12;
/// The app opens without an answer after this, for example during an upgrade.
const LANDING_LIMIT: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShelfView {
    pub shelf: Shelf,
    pub total: usize,
    pub titles: Vec<BrowseTitle>,
}

/// What the name being asked for is for.
#[derive(Clone)]
pub(crate) enum CollectionNaming {
    /// A new collection, optionally with its first title.
    New(Option<Box<BrowseTitle>>),
    Rename(CollectionId),
}

/// The page the app opens on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandingPage {
    MyKinema,
    Discover,
    Browse,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Landing {
    #[default]
    Undecided,
    Asking,
    Decided,
}

struct RefreshRound {
    request: ShowRefreshRequest,
    generation: u64,
    number: u8,
}

#[derive(Default)]
pub(crate) struct MyKinema {
    pub rows: Vec<ShelfView>,
    /// Built-ins first, then custom ones by creation.
    pub collections: Vec<Collection>,
    /// The last read failed. Loaded rows stay.
    pub problem: Option<String>,
    pub kind: LibraryKind,
    loaded: bool,
    /// Where each known title stands. Newer facts reach cards that stay put.
    placements: std::collections::HashMap<TitleId, Placement>,
    /// A collection the user just created, for the view to open.
    created: Option<CollectionId>,
    naming: Option<CollectionNaming>,
    /// My Kinema is the open tab (possibly behind Detail).
    shown: bool,
    touched: bool,
    /// The next answer replaces the rows even if the page is touched.
    fresh: bool,
    /// Titles the user acted on since the last answer.
    acted: Vec<TitleId>,
    generation: u64,
    busy: bool,
    /// Something changed after the running request was sent.
    again: bool,
    landing: Landing,
    refresh_generation: u64,
    refresh: Option<RefreshRound>,
    queued: Option<ShowRefreshRequest>,
}

impl MyKinema {
    pub(crate) fn busy(&self) -> bool {
        self.busy
    }
    pub(crate) fn loaded(&self) -> bool {
        self.loaded
    }
    pub(crate) fn placement(&self, title: &BrowseTitle) -> Option<&Placement> {
        match title {
            BrowseTitle::Local(local) => self.placements.get(&local.title_id),
            _ => None,
        }
    }
    /// The created collection, once the page lists it.
    pub(crate) fn take_created(&mut self) -> Option<CollectionId> {
        let listed = |id: &mut CollectionId| {
            self.collections
                .iter()
                .any(|collection| collection.key.custom() == Some(*id))
        };
        self.created.take_if(listed)
    }
    pub(super) fn acted_on(&mut self, title: TitleId) {
        self.acted.push(title);
    }
    pub(super) fn created(&mut self, id: CollectionId) {
        self.created = Some(id);
    }
    /// A deleted collection leaves the page at once.
    pub(super) fn deleted(&mut self, id: CollectionId) {
        self.collections
            .retain(|collection| collection.key.custom() != Some(id));
    }
    pub(super) fn place(&mut self, title: TitleId, placement: Placement) {
        self.placements.insert(title, placement);
    }
    /// What the user calls this collection.
    pub(crate) fn collection_label(&self, key: CollectionKey) -> String {
        match key {
            CollectionKey::Watchlist => "Watchlist".into(),
            CollectionKey::Favorites => "Favorites".into(),
            CollectionKey::Custom(_) => self
                .collections
                .iter()
                .find(|collection| collection.key == key)
                .and_then(|collection| collection.name.clone())
                .unwrap_or_else(|| "Collection".into()),
        }
    }
    /// Why `name` cannot be used, if it cannot. `except` is being renamed.
    pub(crate) fn name_problem(
        &self,
        name: &str,
        except: Option<CollectionId>,
    ) -> Option<&'static str> {
        let Some(name) = kinema_core::library::collection_name(name) else {
            return Some(if name.trim().is_empty() {
                "Enter a name."
            } else {
                "This name is too long."
            });
        };
        let taken = self
            .collections
            .iter()
            .filter(|collection| collection.key.custom() != except)
            .filter_map(|collection| collection.name.as_deref())
            .any(|taken| same_collection_name(taken, &name));
        (taken || reserved_collection_name(&name))
            .then_some("You already have a collection with this name.")
    }
    fn apply(&mut self, rows: Vec<ShelfView>, collections: Vec<Collection>) {
        self.loaded = true;
        self.problem = None;
        self.collections = collections;
        let acted = std::mem::take(&mut self.acted);
        if std::mem::take(&mut self.fresh) || self.rows.is_empty() || !self.touched {
            self.rows = rows;
        } else {
            for title in acted {
                move_card(&mut self.rows, &rows, title);
            }
        }
    }
}

/// Wall clock in Unix milliseconds, the unit of personal records.
pub(crate) fn unix_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}

fn is(title: &BrowseTitle, id: TitleId) -> bool {
    matches!(title, BrowseTitle::Local(local) if local.title_id == id)
}

/// Puts one title where the newer page has it and leaves every other card alone.
fn move_card(shown: &mut Vec<ShelfView>, newer: &[ShelfView], title: TitleId) {
    let target = newer.iter().find_map(|row| {
        let at = row.titles.iter().position(|card| is(card, title))?;
        Some((row, at))
    });
    let stays = |shelf| target.is_some_and(|(row, _)| row.shelf == shelf);
    for row in shown.iter_mut() {
        if !stays(row.shelf) {
            row.titles.retain(|card| !is(card, title));
        }
        row.total = newer
            .iter()
            .find(|new| new.shelf == row.shelf)
            .map_or(0, |new| new.total);
    }
    shown.retain(|row| !row.titles.is_empty());
    let Some((row, at)) = target else { return };
    let card = row.titles[at].clone();
    match shown.iter_mut().find(|shown| shown.shelf == row.shelf) {
        Some(shown) => {
            if !shown.titles.iter().any(|card| is(card, title)) {
                shown.titles.insert(at.min(shown.titles.len()), card);
            }
        }
        None => {
            let place = shown.partition_point(|shown| order(shown.shelf) < order(row.shelf));
            shown.insert(
                place,
                ShelfView {
                    titles: vec![card],
                    ..row.clone()
                },
            );
        }
    }
}

fn order(shelf: Shelf) -> usize {
    Shelf::ALL
        .iter()
        .position(|other| *other == shelf)
        .unwrap_or(0)
}

impl AppCoordinator {
    pub(crate) fn my_kinema_shown(&self) -> bool {
        self.my_kinema.shown
    }
    /// The view reports whether the user scrolled the page or focused a card.
    pub(crate) fn note_my_kinema_touched(&mut self, touched: bool) {
        self.my_kinema.touched = touched;
    }
    /// My Kinema was opened: read it again and look for new episodes.
    pub(crate) fn open_my_kinema(&mut self, cx: &mut Context<Self>) {
        self.my_kinema.landing = Landing::Decided;
        self.my_kinema.shown = true;
        self.my_kinema.fresh = true;
        self.load_shelves(cx);
        self.refresh_shows(None);
    }
    pub(crate) fn close_my_kinema(&mut self) {
        self.my_kinema.shown = false;
        self.my_kinema.touched = false;
    }
    pub(crate) fn name_collection(&mut self, naming: CollectionNaming, cx: &mut Context<Self>) {
        self.my_kinema.naming = Some(naming);
        cx.emit(CoordinatorEvent::NameCollection);
    }
    pub(crate) fn take_naming(&mut self) -> Option<CollectionNaming> {
        self.my_kinema.naming.take()
    }
    /// The window came back untouched, or the user left a title's page.
    pub(crate) fn revisit_my_kinema(&mut self, cx: &mut Context<Self>) {
        if self.my_kinema.shown {
            self.open_my_kinema(cx);
        }
    }
    pub(crate) fn set_my_kinema_kind(&mut self, kind: LibraryKind, cx: &mut Context<Self>) {
        if self.my_kinema.kind != kind {
            self.my_kinema.kind = kind;
            self.my_kinema.fresh = true;
            self.load_shelves(cx);
        }
    }
    /// Personal records or show details changed in storage. A page that is not
    /// shown is read when it opens.
    pub(super) fn shelves_changed(&mut self, cx: &mut Context<Self>) {
        if self.my_kinema.shown {
            self.load_shelves(cx);
        }
    }
    /// The list of collections changed. Every poster menu offers them.
    pub(super) fn collections_changed(&mut self, cx: &mut Context<Self>) {
        self.load_shelves(cx);
    }
    /// A run ended or finished its title: the page follows, touched or not,
    /// because the user caused it from another window.
    pub(super) fn shelves_after_playback(&mut self, cx: &mut Context<Self>) {
        self.my_kinema.fresh = true;
        self.shelves_changed(cx);
        if let Some(query) = self.library_query().filter(|_| self.my_kinema.shown) {
            self.load_library(query, cx);
        }
    }
    fn load_shelves(&mut self, cx: &mut Context<Self>) {
        if self.fixture.is_some() {
            return;
        }
        if self.my_kinema.busy {
            self.my_kinema.again = true;
            return;
        }
        self.my_kinema.generation += 1;
        let request = ShelvesRequest {
            kind: self.my_kinema.kind,
            per_shelf: PER_SHELF,
        };
        match self.submit_shelves(request, self.my_kinema.generation) {
            Ok(()) => self.my_kinema.busy = true,
            Err(error) => self.my_kinema.problem = Some(error),
        }
        cx.notify();
    }
    pub(super) fn apply_shelves(
        &mut self,
        generation: u64,
        result: Result<ShelvesPage, String>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.my_kinema.generation {
            return;
        }
        self.my_kinema.busy = false;
        let again = std::mem::take(&mut self.my_kinema.again);
        match result {
            Ok(page) => {
                let rows = page
                    .rows
                    .into_iter()
                    .map(|row| ShelfView {
                        shelf: row.shelf,
                        total: row.total,
                        titles: row.entries.into_iter().map(|e| self.adopt(e)).collect(),
                    })
                    .collect::<Vec<_>>();
                let continues = rows.iter().any(|row| row.shelf == Shelf::Continue);
                self.my_kinema.apply(rows, page.collections);
                if self.my_kinema.landing == Landing::Asking {
                    self.land(continues, cx);
                }
            }
            Err(error) => {
                self.my_kinema.problem = Some(error);
                if self.my_kinema.landing == Landing::Asking {
                    self.land(false, cx);
                }
            }
        }
        if again {
            self.load_shelves(cx);
        }
    }
    /// Remembers one stored title and its personal state.
    pub(super) fn adopt(&mut self, entry: LibraryEntry) -> BrowseTitle {
        self.my_kinema
            .place(entry.personal.title_id, entry.placement);
        self.adopt_personal(&entry.metadata, entry.personal);
        BrowseTitle::Local(LocalBrowseTitle::new(entry.metadata))
    }

    // ── the page the app opens on ──

    /// True while the first page is not chosen yet.
    pub(super) fn landing(&self) -> bool {
        self.my_kinema.landing == Landing::Asking
    }
    /// The first settings arrived: ask whether there is something to continue.
    pub(super) fn begin_landing(&mut self, cx: &mut Context<Self>) {
        if self.my_kinema.landing != Landing::Undecided {
            return;
        }
        self.my_kinema.landing = Landing::Asking;
        self.load_shelves(cx);
        if !self.my_kinema.busy {
            return self.land(false, cx);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LANDING_LIMIT).await;
            let _ = this.update(cx, |c, cx| {
                if c.landing() {
                    tracing::debug!("Landing page decided without an answer");
                    c.land(false, cx);
                }
            });
        })
        .detach();
    }
    /// The user went somewhere before the page was chosen; a late answer must
    /// not move them.
    pub(super) fn cancel_landing(&mut self) {
        self.my_kinema.landing = Landing::Decided;
    }
    fn land(&mut self, continues: bool, cx: &mut Context<Self>) {
        self.my_kinema.landing = Landing::Decided;
        let page = if continues {
            self.my_kinema.shown = true;
            LandingPage::MyKinema
        } else if self.discover_available() {
            self.open_discover(cx);
            LandingPage::Discover
        } else {
            LandingPage::Browse
        };
        if page == LandingPage::Browse {
            self.load(self.kind, self.query.clone(), false, cx);
        } else {
            // Browse loads when it is opened; nothing is loading now. The flag is
            // set here too, because a load may have cleared it while landing.
            self.cancel_collection();
            self.browse_deferred = true;
            self.generation += 1;
            self.collection = Resource::with_base(self.generation * 1_000_000);
        }
        cx.emit(CoordinatorEvent::Landed(page));
        cx.notify();
    }

    // ── new episodes of the shows the user follows ──

    /// Refreshes details of unfinished shows that are a day old, or only the
    /// show of an episode the user just finished.
    pub(super) fn refresh_shows(&mut self, only: Option<EpisodeId>) {
        let Some(settings) = &self.settings else {
            return;
        };
        let providers: Vec<ProviderId> = settings
            .metadata_priority
            .order()
            .iter()
            .copied()
            .filter(|provider| self.provider_active(*provider))
            .collect();
        if self.fixture.is_some() || providers.is_empty() {
            return;
        }
        let request = ShowRefreshRequest { providers, only };
        match &self.my_kinema.refresh {
            // A pass over every show covers the one that just finished.
            Some(round) if round.request.only.is_none() => {}
            Some(_) => self.my_kinema.queued = Some(request),
            None => self.submit_show_refresh(request, 1),
        }
    }
    fn submit_show_refresh(&mut self, request: ShowRefreshRequest, number: u8) {
        self.my_kinema.refresh_generation += 1;
        let generation = self.my_kinema.refresh_generation;
        let Ok(worker) = &self.worker else { return };
        let submitted = worker.submit_metadata(MetadataRequest {
            generation,
            action: MetadataAction::Shows(request.clone()),
            mode: Mode::Load,
        });
        if submitted != Submit::Closed {
            self.my_kinema.refresh = Some(RefreshRound {
                request,
                generation,
                number,
            });
        }
    }
    /// Refreshing is quiet: a failure is recorded and waits for its next turn.
    pub(super) fn apply_show_refresh(&mut self, event: MetadataEvent) {
        let Some(round) = self
            .my_kinema
            .refresh
            .take_if(|round| round.generation == event.generation)
        else {
            return;
        };
        let remaining = match event.result {
            Ok(MetadataSnapshot::Shows { remaining }) => remaining,
            Ok(_) => 0,
            Err(error) => {
                tracing::warn!(message = error, "Show refresh failed");
                0
            }
        };
        if event.saved && event.refreshing {
            self.my_kinema.refresh = Some(round);
        } else if let Some(queued) = self.my_kinema.queued.take() {
            self.submit_show_refresh(queued, 1);
        } else if remaining > 0
            && round.number < MAX_ROUNDS
            && (self.my_kinema.shown || round.request.only.is_some())
        {
            self.submit_show_refresh(round.request, round.number + 1);
        }
    }

    /// Offline fixture: My Kinema shows `rows` and `collections`.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn fixture_my_kinema(
        &mut self,
        rows: Vec<ShelfView>,
        collections: Vec<Collection>,
        placements: Vec<(TitleId, Placement)>,
    ) {
        self.my_kinema.loaded = true;
        self.my_kinema.rows = rows;
        self.my_kinema.collections = collections;
        self.my_kinema.placements.extend(placements);
    }
}

#[cfg(test)]
#[path = "shelves_tests.rs"]
mod tests;
