//! Production title detail. Route-local selection; the shared coordinator owns I/O.
use crate::controllers::{
    coordinator::{AppCoordinator, BrowseTitle, CoordinatorEvent, PlaybackIntent},
    play_session::{PlaySession, PlaySessionEvent, format_bytes},
};
use crate::{
    artwork::{self, ArtworkKey, ArtworkKind, ArtworkState},
    ui::blocks::StateView,
    ui::blocks::ViewSelection,
    ui::blocks::select_view,
    ui::motion::{
        AnimateExt,
        transition::{COLUMN, CONTENT},
    },
    ui::primitives::Badge,
    ui::primitives::BadgeTone,
    ui::primitives::Section,
    ui::primitives::Skeleton,
    ui::primitives::adaptive,
    ui::primitives::button::{Button, ButtonSize, ButtonVariant},
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::menu::{ContextMenuExt, Select, SelectEvent},
    ui::primitives::menu_item,
    ui::primitives::scroll_area::ScrollArea,
    ui::primitives::tooltip::tooltip,
    ui::primitives::{Align, Cluster, GridColumns, GridSpec, ResponsiveGrid, Stack},
    ui::theme::{self, radius, space as s},
};
use gpui::{prelude::*, *};
use kinema_core::{
    MediaKind,
    catalog::CatalogEpisode,
    sources::{IndexerKind, PlaybackTarget, SourceCandidate},
};
mod continuity;
#[cfg(all(test, feature = "ui-probe-test"))]
mod continuity_tests;
mod episodes;
mod facts;
#[cfg(feature = "ui-probe")]
pub(crate) mod fixture_store;
#[cfg(feature = "ui-probe")]
mod fixtures;
#[cfg(feature = "ui-probe")]
pub(crate) use fixtures::{fixture_records, local_fixture_title};
mod hero;
#[cfg(all(test, feature = "ui-probe-test"))]
mod interaction_tests;
pub(crate) mod labels;
mod layout;
mod local;
mod personal;
mod progress;
mod recommendations;
#[cfg(all(test, feature = "ui-probe-test"))]
mod refresh_tests;
#[cfg(all(test, feature = "ui-probe-test"))]
mod scroll_cost_tests;
mod snapshot;
mod streams;
mod streams_page;
#[cfg(test)]
mod tests;
mod toasts;
#[cfg(all(test, feature = "ui-probe-test"))]
mod work;
use std::{cell::Cell, collections::HashMap, rc::Rc};

// Detail-specific geometry. Shared spacing, row, typography and chrome
// dimensions remain in ui::theme.
mod geometry {
    pub use crate::ui::theme::layout::detail::{
        CAST_MAX, CAST_MIN, EPISODE_CARD_MAX, EPISODE_CARD_MIN, EPISODE_GRID_GAP, FACT_LABEL_WIDTH,
        HERO_POSTER_SHORT, META_DOT, PAGE_MAX_WIDTH, SIMILAR_GAP, SIMILAR_MAX, SIMILAR_MIN,
        STREAMS_POSTER_WIDTH, STREAMS_POSTER_WIDTH_NARROW,
    };
    /// Skeleton row counts, roughly one screenful.
    pub const STREAM_SKELETON_ROWS: usize = 6;
    pub const EPISODE_SKELETON_CARDS: usize = 4;
}

pub(crate) use crate::settings::StreamQuality as Quality;
impl Quality {
    fn label(self) -> &'static str {
        match self {
            Quality::All => "All",
            Quality::Uhd => "4K",
            Quality::Hd => "1080p",
            Quality::Sd => "720p",
            Quality::Other => "Other",
        }
    }
}
fn indexer_name(indexer: IndexerKind) -> &'static str {
    match indexer {
        IndexerKind::Torrentio => "Torrentio",
        IndexerKind::Peerflix => "Peerflix",
    }
}
fn episode_marker(ep: &CatalogEpisode) -> String {
    format!("S{:02}E{:02}", ep.season, ep.number)
}
/// `2024-03-02T00:00:00Z` -> `2024-03-02`; unparseable values are not shown.
fn air_date(released: &str) -> Option<&str> {
    released
        .get(..10)
        .filter(|d| kinema_core::catalog_normalized::valid_date(d))
}
/// Coarse "N h ago" label for a Unix-second timestamp.
fn age_label(now: u64, at: u64) -> String {
    let secs = now.saturating_sub(at);
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86_399 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86_400),
    }
}
fn rating_label(score: f32) -> Option<String> {
    (score.is_finite() && score >= 0.).then(|| format!("{:.1}", score.min(10.)))
}
#[cfg(test)]
fn default_season(episodes: &[CatalogEpisode]) -> Option<u32> {
    choose_season(None, &episode_seasons(episodes))
}
fn episode_seasons(episodes: &[CatalogEpisode]) -> Vec<(u32, u32)> {
    let mut counts = std::collections::BTreeMap::new();
    for ep in episodes {
        *counts.entry(ep.season).or_insert(0) += 1;
    }
    counts.into_iter().collect()
}
fn choose_season(current: Option<u32>, options: &[(u32, u32)]) -> Option<u32> {
    let available = |n| options.iter().any(|(s, count)| *s == n && *count > 0);
    current
        .filter(|n| available(*n))
        .or_else(|| {
            options
                .iter()
                .filter(|(n, count)| *n > 0 && *count > 0)
                .map(|(n, _)| *n)
                .min()
        })
        .or_else(|| {
            options
                .iter()
                .filter(|(_, count)| *count > 0)
                .map(|(n, _)| *n)
                .min()
        })
}
/// TMDB identity of the similar-titles feed: a TMDB title, or a Local title
/// with a stored TMDB identity while TMDB is usable. Cinemeta has no such feed.
fn similar_source(title: &BrowseTitle, c: &AppCoordinator) -> Option<(MediaKind, u64)> {
    match title {
        BrowseTitle::Tmdb(t) => Some((t.kind, t.id)),
        BrowseTitle::Local(_) => c.local_similar_id(title).map(|id| (title.kind(), id)),
        BrowseTitle::Cinemeta(_) => None,
    }
}
/// Parent window subscribes before navigation; recommendations never construct a
/// second coordinator or mutate Browse's saved collection context.
#[derive(Clone)]
pub(crate) struct OpenDetailTitle(pub BrowseTitle);
impl EventEmitter<OpenDetailTitle> for Detail {}

/// Which full-width page the detail route is showing. Streams is a real
/// navigation step: Back returns to `Overview` with everything intact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Overview,
    Streams,
}

/// Side gutter of the page frame: the same horizontal inset as every
/// main-window page, for the active density.
fn gutter(cx: &App) -> Pixels {
    theme::metrics(cx).page_inset.x
}
/// Left edge shared by the detail content and its floating toolbar.
pub(super) fn page_inset(viewport: Pixels, gutter: Pixels) -> Pixels {
    (viewport - viewport.min(geometry::PAGE_MAX_WIDTH)) / 2. + gutter
}
/// Width of page content inside the shared frame for a window of `viewport`.
fn content_width(viewport: Pixels, gutter: Pixels) -> Pixels {
    viewport.min(geometry::PAGE_MAX_WIDTH) - gutter * 2.
}

pub(crate) struct Detail {
    coordinator: Entity<AppCoordinator>,
    title: BrowseTitle,
    indexer: Entity<Select<IndexerKind>>,
    season_options: Vec<(u32, u32)>,
    season: Option<u32>,
    requested_season: Option<(u64, u32)>,
    episode: Option<CatalogEpisode>,
    target: Option<PlaybackTarget>,
    page: Page,
    filter: Quality,
    stream_page: streams_page::StreamPage,
    selected: Option<usize>,
    stream_focus: Vec<FocusHandle>,
    episode_focus: HashMap<(u32, u32), FocusHandle>,
    /// Episode whose context menu opened last. Its card stays built while
    /// scrolled away, because the open menu lives in it.
    episode_menu: Option<(u32, u32)>,
    inline: Option<usize>,
    /// Inline playback session and the candidate index it plays; dropping
    /// it cancels its preparation/launch.
    play: Option<(usize, Entity<PlaySession>)>,
    play_subscriptions: Vec<Subscription>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    art_generation: u64,
    page_generation: u64,
    page_direction: f32,
    pending_stream_focus: bool,
    pending_return_focus: bool,
    /// "Play from beginning" chosen from a context menu, consumed by the next play.
    start_over_requested: bool,
    /// An episode being played from its stream memory (no stream list).
    direct: Option<continuity::Direct>,
    /// The stream list is ordered by closeness to a remembered release.
    ranking: Option<continuity::Ranking>,
    /// Pending Clear saved progress confirmation: `Some(None)` is the movie.
    clear_confirm: Option<Option<(u32, u32)>>,
    episode_return_focus: Option<(u32, u32)>,
    page_focus: FocusHandle,
    primary_focus: FocusHandle,
    scroll: ScrollHandle,
    streams_scroll: ScrollHandle,
    similar: recommendations::SimilarGrid,
    similar_cols: usize,
    /// Cast grid expanded past its two collapsed rows.
    cast_expanded: bool,
    /// Synchronous rejection: the exact rejected intent plus reason.
    write_error: Option<(personal::Write, String)>,
    /// Bulk season change waiting for its snapshot (applied immediately; no confirmation).
    season_confirm: Option<personal::SeasonConfirm>,
    /// The user picked a season (or acted on one); smart defaults no longer apply.
    season_chosen: bool,
    /// Season tile grid shows every season instead of the two-row window.
    season_expanded: bool,
    /// The user pressed Play on a Continue watching card: play this episode, or
    /// the movie, once the title is ready.
    play_next: Option<Option<(u32, u32)>>,
    /// Season whose overview is shown in full (collapses on season change).
    season_overview_open: Option<u32>,
    /// Whole-series watched change: seasons still to write, the wanted value,
    /// and whether any season was written yet.
    series_queue: Vec<u32>,
    series_watched: bool,
    series_applied: bool,
    season_focus: HashMap<u32, FocusHandle>,
    /// Episodes whose personal state has been requested (per canonical show).
    episode_personal_requested:
        std::collections::HashSet<(kinema_core::library::TitleId, u32, u32)>,
    #[cfg(feature = "ui-probe")]
    fixture_ambient: Option<artwork::ArtworkPalette>,
    /// Bumped whenever the coordinator notifies; keys the derived-data memos below.
    data_rev: u64,
    facts_memo: std::cell::RefCell<Option<(u64, Rc<facts::FactsView>)>>,
    episodes_memo: std::cell::RefCell<Option<EpisodesMemo>>,
    snapshot_memo: std::cell::RefCell<Option<Rc<snapshot::ShowSnapshot>>>,
    _subscriptions: Vec<Subscription>,
}
/// Revision, season and episode list of the last `Detail::episodes` derivation.
type EpisodesMemo = (u64, Option<u32>, Rc<Vec<CatalogEpisode>>);
impl Detail {
    /// How far the overview body has scrolled beneath the title-bar header
    /// (it firms up the header's bottom edge; zero on the Streams page).
    pub(crate) fn scrolled_under_header(&self) -> Pixels {
        if self.page == Page::Overview {
            (-self.scroll.offset().y).max(Pixels::ZERO)
        } else {
            Pixels::ZERO
        }
    }
    pub(crate) fn new(
        coordinator: Entity<AppCoordinator>,
        title: BrowseTitle,
        cx: &mut Context<Self>,
    ) -> Self {
        let active = coordinator
            .read(cx)
            .settings
            .as_ref()
            .map(|s| s.indexer)
            .unwrap_or(IndexerKind::Torrentio);
        let indexer = cx.new(|cx| {
            Select::new(
                active,
                vec![
                    (IndexerKind::Torrentio, "Torrentio".into()),
                    (IndexerKind::Peerflix, "Peerflix".into()),
                ],
                cx,
            )
        });
        let subscriptions = vec![
            cx.observe(&coordinator, |this, _, cx| {
                this.data_rev += 1;
                this.reconcile_metadata(cx);
                this.reconcile_similar(cx);
                this.ensure_episode_personal(cx);
                this.apply_season_request(cx);
                this.try_play_next(cx);
                cx.notify();
            }),
            cx.subscribe(&coordinator, |this, _, event: &CoordinatorEvent, cx| {
                this.apply_coordinator_event(event, cx)
            }),
            cx.subscribe(&indexer, |this, _, event: &SelectEvent<IndexerKind>, cx| {
                let SelectEvent::Changed(indexer) = event;
                this.reset_stream_selection();
                this.pending_stream_focus = true;
                if let (Page::Streams, Some(target)) = (this.page, this.target.clone()) {
                    this.coordinator
                        .update(cx, |c, cx| c.sources(*indexer, target, cx));
                }
                cx.notify();
            }),
        ];
        coordinator.update(cx, |c, cx| c.title_details(&title, false, cx));
        // Streams are only requested once the Streams page opens.
        let target = if title.kind() == MediaKind::Movie {
            title.imdb().cloned().map(PlaybackTarget::Movie)
        } else {
            None
        };
        if let Some((kind, id)) = similar_source(&title, coordinator.read(cx)) {
            coordinator.update(cx, |c, cx| c.load_similar(kind, id, 1, false, cx));
        }
        let art_generation = artwork::begin_title_generation("v3-detail", &title.key(), cx);
        let mut this = Self {
            coordinator,
            title,
            indexer,
            season_options: Vec::new(),
            season: None,
            requested_season: None,
            episode: None,
            target,
            page: Page::Overview,
            play_next: None,
            filter: Quality::All,
            stream_page: streams_page::StreamPage::default(),
            selected: None,
            stream_focus: Vec::new(),
            episode_focus: HashMap::new(),
            episode_menu: None,
            inline: None,
            play: None,
            play_subscriptions: Vec::new(),
            bounds: Rc::new(Cell::new(None)),
            art_generation,
            page_generation: 0,
            page_direction: 1.,
            pending_stream_focus: false,
            pending_return_focus: false,
            start_over_requested: false,
            direct: None,
            ranking: None,
            clear_confirm: None,
            episode_return_focus: None,
            page_focus: cx.focus_handle().tab_stop(true),
            primary_focus: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            streams_scroll: ScrollHandle::new(),
            similar: Default::default(),
            similar_cols: 6,
            cast_expanded: false,
            write_error: None,
            season_confirm: None,
            season_chosen: false,
            season_expanded: false,
            season_overview_open: None,
            series_queue: Vec::new(),
            series_watched: false,
            series_applied: false,
            season_focus: HashMap::new(),
            episode_personal_requested: Default::default(),
            #[cfg(feature = "ui-probe")]
            fixture_ambient: None,
            data_rev: 0,
            facts_memo: Default::default(),
            episodes_memo: Default::default(),
            snapshot_memo: Default::default(),
            _subscriptions: subscriptions,
        };
        this.reconcile_similar(cx);
        this.ensure_personal(cx);
        // Leaving the title ends a direct request and a waiting picker.
        cx.on_release(|this, cx| this.release_continuity(cx))
            .detach();
        this
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn name(&self) -> &str {
        self.title.name()
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn page(&self) -> Page {
        self.page
    }
    #[allow(dead_code, reason = "P3 reads the stable hero slot after layout")]
    pub(crate) fn hero_slot_bounds(&self) -> Option<Bounds<Pixels>> {
        self.bounds.get()
    }
    /// True while the Streams sub-page is showing (header Back returns to details).
    pub(crate) fn on_streams_page(&self) -> bool {
        self.page == Page::Streams
    }
    /// Back from the Streams page to the detail page; false on the detail page
    /// itself so the route can leave Detail instead.
    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.page != Page::Streams {
            return false;
        }
        self.close_streams(cx);
        true
    }

    /// Artwork lookup only queues bounded work; no decoding or palette sampling
    /// happens in the screen. Offline scenes never enqueue transport jobs.
    fn image(
        &self,
        url: Option<&str>,
        kind: ArtworkKind,
        fixture_key: &str,
        cx: &mut App,
    ) -> Option<std::sync::Arc<RenderImage>> {
        #[cfg(feature = "ui-probe")]
        if self.coordinator.read(cx).detail_is_fixture() {
            let c = self.coordinator.read(cx);
            return url
                .and_then(|u| c.fixture_art.get(u))
                .or_else(|| c.fixture_art.get(fixture_key))
                .cloned();
        }
        #[cfg(not(feature = "ui-probe"))]
        let _ = fixture_key;
        let key = ArtworkKey::new(kind, url?)?;
        if let Some(image) = artwork::get(&key, cx) {
            return Some(image);
        }
        artwork::request("v3-detail", self.art_generation, key, cx);
        None
    }
    /// Cinematic backdrop for the hero: the backdrop image when the provider has
    /// one, otherwise the poster. Only `Ready` is drawn; the request is queued
    /// under this screen's artwork generation.
    fn backdrop_state(
        &self,
        backdrop_url: Option<&str>,
        poster_url: Option<&str>,
        cx: &mut App,
    ) -> ArtworkState {
        #[cfg(feature = "ui-probe")]
        if self.coordinator.read(cx).detail_is_fixture() {
            let c = self.coordinator.read(cx);
            return backdrop_url
                .and_then(|u| c.fixture_art.get(u))
                .or_else(|| c.fixture_art.get(&format!("{}:backdrop", self.title.key())))
                .cloned()
                .map_or(ArtworkState::Failed, ArtworkState::Ready);
        }
        let key = backdrop_url
            .and_then(|url| ArtworkKey::new(ArtworkKind::Backdrop, url))
            .or_else(|| poster_url.and_then(|url| ArtworkKey::new(ArtworkKind::Poster, url)));
        match key {
            Some(key) => artwork::backdrop_or_request("v3-detail", self.art_generation, &key, cx),
            None => ArtworkState::Failed,
        }
    }
    /// Poster URL and ready backdrop image shared by the hero and the Streams
    /// page, so both draw the same artwork through one code path. A failed or
    /// pending backdrop is `None` (neutral canvas).
    fn hero_art(
        &self,
        title: &BrowseTitle,
        cx: &mut App,
    ) -> (Option<String>, Option<std::sync::Arc<RenderImage>>) {
        let (poster_url, backdrop_url) = {
            let c = self.coordinator.read(cx);
            let details = if matches!(self.title, BrowseTitle::Cinemeta(_)) {
                c.details.value()
            } else {
                None
            };
            let poster = details
                .and_then(|d| d.poster_url.as_deref())
                .or_else(|| title.poster_url())
                .map(str::to_owned);
            let backdrop = match &self.title {
                BrowseTitle::Cinemeta(_) => details.and_then(|d| d.background_url.clone()),
                BrowseTitle::Tmdb(_) => c.tmdb_details.value().and_then(|d| d.backdrop_url.clone()),
                BrowseTitle::Local(_) => self.local_backdrop(cx),
            };
            (poster, backdrop)
        };
        let backdrop = match self.backdrop_state(backdrop_url.as_deref(), poster_url.as_deref(), cx)
        {
            ArtworkState::Ready(image) => Some(image),
            _ => None,
        };
        (poster_url, backdrop)
    }
    /// Theme palette with this title's artwork wash applied to the surfaces.
    fn tinted_palette(&self, cx: &App) -> theme::Palette {
        theme::palette(cx).tinted(self.ambient_palette(cx), theme::theme(cx).mode)
    }
    fn ambient_palette(&self, cx: &App) -> Option<artwork::ArtworkPalette> {
        #[cfg(feature = "ui-probe")]
        if self.coordinator.read(cx).detail_is_fixture() {
            return self.fixture_ambient;
        }
        let c = self.coordinator.read(cx);
        let backdrop = match &self.title {
            BrowseTitle::Cinemeta(_) => c.details.value().and_then(|d| d.background_url.clone()),
            BrowseTitle::Tmdb(_) => c.tmdb_details.value().and_then(|d| d.backdrop_url.clone()),
            BrowseTitle::Local(_) => self.local_backdrop(cx),
        };
        backdrop
            .as_deref()
            .and_then(|url| ArtworkKey::new(ArtworkKind::Backdrop, url))
            .and_then(|key| artwork::ambient(&key, cx))
            .or_else(|| {
                self.display_title(cx)
                    .poster_url()
                    .and_then(|url| ArtworkKey::new(ArtworkKind::Poster, url))
                    .and_then(|key| artwork::ambient(&key, cx))
            })
    }
    fn display_title(&self, cx: &App) -> BrowseTitle {
        let c = self.coordinator.read(cx);
        match &self.title {
            BrowseTitle::Cinemeta(_) => c
                .details
                .value()
                .map(|d| BrowseTitle::Cinemeta(d.title.clone()))
                .unwrap_or_else(|| self.title.clone()),
            BrowseTitle::Tmdb(_) => c
                .tmdb_details
                .value()
                .map(|d| {
                    let mut t = d.title.clone();
                    t.imdb = d.imdb.clone();
                    BrowseTitle::Tmdb(t)
                })
                .unwrap_or_else(|| self.title.clone()),
            BrowseTitle::Local(_) => self
                .local_detail(cx)
                .map(|d| {
                    BrowseTitle::Local(crate::controllers::coordinator::LocalBrowseTitle::new(
                        d.metadata.clone(),
                    ))
                })
                .unwrap_or_else(|| self.title.clone()),
        }
    }
    fn reset_stream_selection(&mut self) {
        self.filter = Quality::All;
        self.selected = None;
        self.inline = None;
    }
    /// Drop the chosen episode and, with it, any streams page for it.
    fn clear_episode(&mut self, cx: &mut Context<Self>) {
        self.episode = None;
        if self.page == Page::Streams {
            self.end_ranking(cx);
        }
        if self.is_series() {
            self.target = None;
        }
        if self.page == Page::Streams {
            self.page = Page::Overview;
            self.page_generation += 1;
            self.page_direction = -1.;
            self.play = None;
            self.play_subscriptions.clear();
        }
        self.coordinator
            .update(cx, |c, cx| c.cancel_detail_sources(cx));
    }
    fn reconcile_metadata(&mut self, cx: &mut Context<Self>) {
        let title = self.display_title(cx);
        if title.kind() == MediaKind::Movie {
            if self.target.is_none()
                && let Some(id) = title.imdb().cloned()
            {
                self.target = Some(PlaybackTarget::Movie(id));
            }
            return;
        }
        let options = match &self.title {
            BrowseTitle::Cinemeta(_) => self
                .coordinator
                .read(cx)
                .details
                .value()
                .map(|d| episode_seasons(&d.episodes)),
            BrowseTitle::Tmdb(_) => self.coordinator.read(cx).tmdb_details.value().map(|d| {
                let mut v = d
                    .seasons
                    .iter()
                    .filter(|s| s.episode_count > 0)
                    .map(|s| (s.number, s.episode_count))
                    .collect::<Vec<_>>();
                v.sort_unstable();
                v.dedup_by_key(|s| s.0);
                v
            }),
            BrowseTitle::Local(_) => self.local_season_options(cx),
        };
        let Some(options) = options else {
            return;
        };
        // Explicit choices win; otherwise open on the next-up season. The default
        // locks once next-up is known so later toggling never moves the view.
        let next_up = self.next_up_in(&options, cx);
        let chosen = kinema_core::watch_progress::default_season(
            self.season.filter(|_| self.season_chosen),
            next_up,
            &options,
        )
        .or_else(|| choose_season(self.season, &options));
        if next_up.is_some() {
            self.season_chosen = true;
        }
        if self.season != chosen && !self.keeps_stream_page() {
            self.coordinator.update(cx, |c, cx| {
                c.cancel_detail_sources(cx);
                if chosen.is_none() {
                    c.cancel_tmdb_season(cx);
                }
            });
            self.season = chosen;
            self.clear_episode(cx);
            self.reset_stream_selection();
            self.requested_season = None;
        }
        self.season_options = options;
        self.ensure_season(false, cx);
        if let Some(ep) = &self.episode {
            let episodes = self.episodes(cx);
            if !self.keeps_stream_page()
                && !episodes
                    .iter()
                    .any(|e| e.season == ep.season && e.number == ep.number)
                && !self.coordinator.read(cx).tmdb_season.busy()
            {
                self.clear_episode(cx);
            }
        }
    }
    /// Fold the coordinator's current similar-titles page into the grid.
    fn reconcile_similar(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = self.coordinator.read(cx).similar.value().cloned() {
            self.similar.merge(&page);
        }
    }
    fn ensure_season(&mut self, refresh: bool, cx: &mut Context<Self>) {
        if let (BrowseTitle::Local(_), Some(season)) = (&self.title, self.season)
            && let Some(id) = self.local_tmdb(cx)
        {
            let identity = (id, season);
            if refresh || self.requested_season != Some(identity) {
                // False when TMDB is inactive: saved local rows simply remain.
                let title = self.title.clone();
                if self
                    .coordinator
                    .update(cx, |c, cx| c.load_local_season(&title, season, refresh, cx))
                {
                    self.requested_season = Some(identity);
                }
            }
        }
        if let (BrowseTitle::Tmdb(t), Some(season)) = (&self.title, self.season) {
            let identity = (t.id, season);
            if refresh || self.requested_season != Some(identity) {
                self.requested_season = Some(identity);
                self.coordinator.update(cx, |c, cx| {
                    c.load_tmdb_season(identity.0, identity.1, refresh, cx)
                });
            }
        }
    }
    fn select_season(&mut self, n: u32, cx: &mut Context<Self>) {
        if self.season == Some(n) {
            return;
        }
        self.season = Some(n);
        self.season_confirm = None;
        self.clear_episode(cx);
        self.reset_stream_selection();
        self.requested_season = None;
        self.ensure_season(false, cx);
        self.ensure_episode_personal(cx);
        cx.notify();
    }
    /// Open season's episodes, memoized per coordinator revision and season.
    fn episodes(&self, cx: &App) -> Rc<Vec<CatalogEpisode>> {
        let mut memo = self.episodes_memo.borrow_mut();
        if let Some((rev, season, list)) = memo.as_ref()
            && *rev == self.data_rev
            && *season == self.season
        {
            return list.clone();
        }
        let list = Rc::new(self.compute_episodes(cx));
        *memo = Some((self.data_rev, self.season, list.clone()));
        list
    }
    fn compute_episodes(&self, cx: &App) -> Vec<CatalogEpisode> {
        #[cfg(all(test, feature = "ui-probe-test"))]
        work::count(work::Section::EpisodeList, 1);
        let c = self.coordinator.read(cx);
        let episodes = match &self.title {
            BrowseTitle::Cinemeta(_) => c.details.value().map(|d| &d.episodes),
            BrowseTitle::Tmdb(t) => c
                .tmdb_season
                .value()
                .filter(|s| s.series_id == t.id && Some(s.season) == self.season)
                .map(|s| &s.episodes),
            BrowseTitle::Local(_) => None,
        };
        let mut episodes = episodes
            .into_iter()
            .flatten()
            .filter(|e| Some(e.season) == self.season)
            .cloned()
            .collect::<Vec<_>>();
        if let Some(season) = self.season.filter(|_| self.local_detail(cx).is_some()) {
            episodes.extend(self.local_season_episodes(season, cx));
        }
        episodes.sort_by_key(|e| e.number);
        episodes
    }
    /// The one explicit reload of the whole page: the hero Refresh, the header
    /// menu's Refresh and every metadata Retry. Provider data bypasses cache
    /// freshness (details with cast/credits, the open season's episodes, page 1
    /// of similar titles, the open stream list); personal state (Library,
    /// watched marks, season tallies, progress) and a Local title's saved
    /// projection are re-read from storage; artwork misses are retried. Each
    /// loader cancels its obsolete request and rejects late replies by
    /// generation; shown values stay until their replacement or failure lands.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.title.log_navigation("detail_refresh");
        // Read before the reloads below: a refresh never forgets who we are.
        let title_id = self.title_id(cx);
        artwork::refresh_misses("v3-detail", cx);
        self.art_generation = artwork::begin_title_generation("v3-detail", &self.title.key(), cx);
        self.coordinator
            .update(cx, |c, cx| c.title_details(&self.title, true, cx));
        self.ensure_season(true, cx);
        // Page 1 replaces the grid when it lands; the shown titles stay meanwhile.
        if let Some((kind, id)) = self.similar_source(cx) {
            self.coordinator
                .update(cx, |c, cx| c.load_similar(kind, id, 1, true, cx));
        }
        // Episodes first: their read needs the show identity the title read
        // may replace (a failed title read would leave episodes unread).
        self.episode_personal_requested.clear();
        self.ensure_episode_personal(cx);
        self.ensure_personal(cx);
        // Reloading details abandons a bulk season change's snapshot read;
        // ask again so the change completes (or fails visibly).
        if let Some(request) = self.season_confirm.clone().filter(|r| r.failure.is_none()) {
            match title_id {
                Some(id) => self
                    .coordinator
                    .update(cx, |c, cx| c.load_season_snapshot(id, request.season, cx)),
                None => {
                    self.series_queue.clear();
                    self.season_confirm = Some(personal::SeasonConfirm {
                        failure: Some(personal::TRACKING_UNAVAILABLE.to_owned()),
                        ..request
                    });
                }
            }
        }
        if let (Page::Streams, Some(target)) = (self.page, self.target.clone()) {
            let indexer = *self.indexer.read(cx).value();
            self.coordinator
                .update(cx, |c, cx| c.refresh_sources(indexer, target, cx));
        }
        cx.notify();
    }
    /// True while any load [`Self::refresh`] (or opening the page) started for
    /// this title is in flight: the hero Refresh button shows it as busy.
    pub(crate) fn refresh_busy(&self, cx: &App) -> bool {
        let c = self.coordinator.read(cx);
        let season_owned = match &self.title {
            BrowseTitle::Tmdb(_) => true,
            BrowseTitle::Local(_) => self.local_tmdb(cx).is_some(),
            BrowseTitle::Cinemeta(_) => false,
        };
        self.meta_status(cx).busy
            || (season_owned && c.tmdb_season.busy())
            || (self.similar_source(cx).is_some() && c.similar.busy())
            || (self.page == Page::Streams && c.sources.busy())
            || c.personal_read_in_flight(&self.title)
    }
    /// Movies: open the Streams page for the movie.
    fn open_streams(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        self.go_to_streams(target, cx);
    }
    /// Series: clicking an episode opens the Streams page for it.
    fn open_episode(&mut self, episode: CatalogEpisode, cx: &mut Context<Self>) {
        if let Some(series) = self.display_title(cx).imdb().cloned() {
            let target = PlaybackTarget::Episode {
                series,
                season: episode.season,
                episode: episode.number,
            };
            self.episode_return_focus = Some((episode.season, episode.number));
            self.episode = Some(episode);
            self.go_to_streams(target, cx);
        }
    }
    fn go_to_streams(&mut self, target: PlaybackTarget, cx: &mut Context<Self>) {
        tracing::debug!(route = "streams", ?target, "UI route changed");
        self.play_next = None;
        self.stream_page = streams_page::StreamPage::default();
        let active = self
            .coordinator
            .read(cx)
            .settings
            .as_ref()
            .map(|s| s.indexer)
            .unwrap_or(IndexerKind::Torrentio);
        self.indexer
            .update(cx, |select, cx| select.set_value(active, cx));
        self.target = Some(target.clone());
        self.page = Page::Streams;
        self.reset_stream_selection();
        self.pending_stream_focus = true;
        self.page_generation += 1;
        self.page_direction = 1.;
        let indexer = *self.indexer.read(cx).value();
        self.coordinator
            .update(cx, |c, cx| c.sources(indexer, target, cx));
        cx.notify();
    }
    fn close_streams(&mut self, cx: &mut Context<Self>) {
        self.start_over_requested = false;
        self.end_ranking(cx);
        self.stream_page = streams_page::StreamPage::default();
        tracing::debug!(route = "detail", "UI route changed");
        self.page = Page::Overview;
        self.play = None;
        self.play_subscriptions.clear();
        self.reset_stream_selection();
        self.episode = None;
        if self.is_series() {
            self.target = None;
        }
        self.pending_return_focus = true;
        self.page_generation += 1;
        self.page_direction = -1.;
        self.coordinator
            .update(cx, |c, cx| c.cancel_detail_sources(cx));
        // A season still loading when the page opened must be reissued,
        // without accepting its obsolete completion.
        self.requested_season = None;
        self.ensure_season(false, cx);
        cx.notify();
    }
    fn open_recommendation(&mut self, title: crate::tmdb::TmdbTitle, cx: &mut Context<Self>) {
        let intent = OpenDetailTitle(BrowseTitle::Tmdb(title));
        // Preserve provider scope even for externally injected fixture results.
        if matches!(&intent.0,BrowseTitle::Tmdb(t) if t.kind==self.title.kind()) {
            cx.emit(intent);
        }
    }
    /// "Show more" on the similar grid: reveal more rows, paging in more titles
    /// when the loaded ones run out.
    fn show_more_similar(&mut self, cx: &mut Context<Self>) {
        let cols = self.similar_cols;
        if let (Some(page), Some((kind, id))) =
            (self.similar.show_more(cols), self.similar_source(cx))
        {
            self.coordinator
                .update(cx, |c, cx| c.load_similar(kind, id, page, false, cx));
        }
        cx.notify();
    }
    /// Start an inline play session, preserving the active-account save generation.
    fn open_stream(
        &mut self,
        index: usize,
        intent: PlaybackIntent,
        switch: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let candidate = self
            .coordinator
            .read(cx)
            .sources
            .value()
            .and_then(|s| s.candidates.get(index))
            .cloned();
        if let (Some(target), Some(candidate)) = (self.target.clone(), candidate) {
            tracing::debug!(indexer = ?self.indexer.read(cx).value(), ?intent, quality = crate::controllers::coordinator::diagnostic_quality(candidate.quality.as_deref()), ?target, "UI stream chosen");
            self.stop_play(cx);
            let coordinator = self.coordinator.clone();
            let title = self.display_title(cx).name().to_owned();
            let episode_title = self.episode.as_ref().and_then(|e| e.name.clone());
            let session = cx.new(|cx| {
                PlaySession::new(
                    coordinator,
                    title,
                    episode_title,
                    target,
                    candidate,
                    intent,
                    cx,
                )
                .after_switch(switch)
            });
            self.play_subscriptions = vec![
                cx.subscribe(&session, |this, _, _: &DismissEvent, cx| this.stop_play(cx)),
                cx.subscribe(&session, move |this, _, event: &PlaySessionEvent, cx| {
                    if let PlaySessionEvent::Retry = event {
                        this.play_stream_row(index, None, cx);
                    }
                }),
                cx.observe(&session, |_, _, cx| cx.notify()),
            ];
            self.play = Some((index, session));
            self.selected = Some(index);
            cx.notify();
        }
    }
    /// Drop the inline session; its release hook cancels owned work.
    fn stop_play(&mut self, cx: &mut Context<Self>) {
        self.play_subscriptions.clear();
        if self.play.take().is_some() {
            cx.notify();
        }
    }
}

/// What the hero's primary button does and whether it is available.
enum PrimaryAction {
    /// Open the Streams page (movies).
    Streams,
    /// Scroll to the episodes (series).
    Episodes,
    /// Open the Streams page for the next episode to watch (series).
    Continue(u32, u32),
    /// Unavailable, with the reason shown as a tooltip.
    Blocked(&'static str),
}

impl Detail {
    fn similar_source(&self, cx: &App) -> Option<(MediaKind, u64)> {
        similar_source(&self.title, self.coordinator.read(cx))
    }
    fn is_series(&self) -> bool {
        self.title.kind() == MediaKind::Series
    }
    /// Loading / failure / emptiness of the title metadata resource in use.
    fn meta_status(&self, cx: &App) -> MetaStatus {
        let c = self.coordinator.read(cx);
        if matches!(self.title, BrowseTitle::Local(_)) {
            MetaStatus {
                loaded: c.local_details.value().is_some(),
                busy: c.local_details.busy() || c.local_acquisition_busy(),
                error: c
                    .local_details
                    .error()
                    .or(c.local_acquisition_error())
                    .map(str::to_owned),
                origin: c.local_details.origin(),
                fetched_at: c.local_details.fetched_at(),
            }
        } else if matches!(self.title, BrowseTitle::Tmdb(_)) {
            MetaStatus {
                loaded: c.tmdb_details.value().is_some(),
                busy: c.tmdb_details.busy(),
                error: c.tmdb_details.error().map(str::to_owned),
                origin: c.tmdb_details.origin(),
                fetched_at: c.tmdb_details.fetched_at(),
            }
        } else {
            MetaStatus {
                loaded: c.details.value().is_some(),
                busy: c.details.busy(),
                error: c.details.error().map(str::to_owned),
                origin: c.details.origin(),
                fetched_at: c.details.fetched_at(),
            }
        }
    }
    fn primary_action(&self, cx: &App) -> PrimaryAction {
        if self.is_series() {
            return match self.next_up(cx) {
                Some((season, episode)) if self.display_title(cx).imdb().is_some() => {
                    PrimaryAction::Continue(season, episode)
                }
                _ => PrimaryAction::Episodes,
            };
        }
        if self.target.is_none() {
            return PrimaryAction::Blocked(if self.meta_status(cx).busy {
                "Looking for streams…"
            } else {
                "Streams aren’t available for this title"
            });
        }
        PrimaryAction::Streams
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn run_primary_for_test(&mut self, cx: &mut Context<Self>) {
        self.run_primary(cx)
    }
    /// Play what Continue watching offers: this episode, or the movie. Without
    /// a known episode the title just opens.
    pub(crate) fn play_next(&mut self, episode: Option<(u32, u32)>, cx: &mut Context<Self>) {
        if self.is_series() {
            let Some((season, number)) = episode else {
                return;
            };
            // Whether to resume depends on its saved position.
            let reference = self.episode_ref(season, number);
            self.coordinator
                .update(cx, |c, cx| c.load_episode_personal(&[reference], cx));
        }
        self.play_next = Some(episode);
        self.try_play_next(cx);
    }
    /// Waits for the title's identity and the episode's saved position; gives up
    /// quietly when neither can arrive, because the page offers the same action.
    fn try_play_next(&mut self, cx: &mut Context<Self>) {
        let Some(episode) = self.play_next else {
            return;
        };
        let known = match episode {
            Some(_) => self.display_title(cx).imdb().is_some(),
            None => self.target.is_some(),
        };
        let waiting = if known {
            episode.is_some_and(|(season, number)| {
                self.episode_status(season, number, cx) == crate::ui::blocks::ToggleStatus::Loading
            })
        } else {
            self.meta_status(cx).busy
        };
        if waiting {
            return;
        }
        self.play_next = None;
        if !known {
            return;
        }
        match episode {
            Some((season, number)) => self.play_episode(season, number, None, cx),
            None => self.open_streams(cx),
        }
    }
    fn run_primary(&mut self, cx: &mut Context<Self>) {
        match self.primary_action(cx) {
            PrimaryAction::Streams => self.open_streams(cx),
            PrimaryAction::Episodes => self.focus_episodes(cx),
            PrimaryAction::Continue(season, number) => self.play_episode(season, number, None, cx),
            PrimaryAction::Blocked(_) => {}
        }
    }
    /// Open the Streams page for an episode, like clicking its card. An episode
    /// not loaded yet (other season) still opens by its coordinates.
    fn continue_episode(&mut self, season: u32, number: u32, cx: &mut Context<Self>) {
        let episode = self
            .all_episodes(cx)
            .into_iter()
            .find(|e| e.season == season && e.number == number)
            .unwrap_or(CatalogEpisode {
                season,
                number,
                name: None,
                overview: None,
                released: None,
                runtime_minutes: None,
                still_url: None,
            });
        self.open_episode(episode, cx);
    }
    /// Scroll the page to the episodes section and focus its first card.
    fn focus_episodes(&mut self, cx: &mut Context<Self>) {
        self.scroll.scroll_to_top_of_item(EPISODES_ITEM);
        self.pending_return_focus = true;
        cx.notify();
    }
    /// Retry of a metadata or episode failure: the same whole-page reload as
    /// Refresh, so the two can never drift apart.
    fn retry_metadata(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
    }
    fn retry_streams(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.target.clone() {
            let indexer = *self.indexer.read(cx).value();
            self.coordinator
                .update(cx, |c, cx| c.refresh_sources(indexer, target, cx));
        } else {
            self.retry_metadata(cx);
        }
    }
    fn retry_similar(&mut self, cx: &mut Context<Self>) {
        if let Some((kind, id)) = self.similar_source(cx) {
            let page = self.similar.next_page().unwrap_or(1);
            self.coordinator
                .update(cx, |c, cx| c.load_similar(kind, id, page, true, cx));
        }
    }
}

/// Index of the episodes section among the scroll area's children
/// (series: hero, episodes, about, similar, …).
const EPISODES_ITEM: usize = 1;

/// Snapshot of the title-metadata resource, whichever provider backs it.
struct MetaStatus {
    loaded: bool,
    busy: bool,
    error: Option<String>,
    origin: crate::app_state::Origin,
    fetched_at: Option<u64>,
}

/// Selection policy shared by the async regions of this screen.
fn selection(has_value: bool, empty: bool, error: bool, busy: bool) -> ViewSelection {
    select_view(has_value, empty, error, busy)
}
/// A `StateView` positioned by `selection`; callers add skeleton/content/etc.
fn state_view(id: &'static str, sel: ViewSelection) -> StateView {
    StateView::new(id, sel.state).refreshing(sel.refreshing)
}

impl Detail {
    /// Move keyboard focus after a page change, once the target exists.
    fn apply_pending_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.page == Page::Streams {
            if !self.pending_stream_focus || self.coordinator.read(cx).sources.busy() {
                None
            } else {
                self.coordinator
                    .read(cx)
                    .sources
                    .value()
                    .and_then(|sources| {
                        self.stream_indices(sources, cx)
                            .first()
                            .and_then(|i| self.stream_focus.get(*i).cloned())
                    })
                    .or_else(|| Some(self.page_focus.clone()))
            }
        } else if !self.pending_return_focus {
            None
        } else if self.is_series() {
            // The card may be scrolled away and not built: focusing its handle
            // is what builds it.
            let episodes = self.episodes(cx);
            self.episode_return_focus
                .filter(|key| episodes.iter().any(|e| (e.season, e.number) == *key))
                .or_else(|| episodes.first().map(|e| (e.season, e.number)))
                .map(|key| self.episode_focus_handle(key, cx))
        } else {
            Some(self.primary_focus.clone())
        };
        if let Some(target) = target {
            self.pending_stream_focus = false;
            self.pending_return_focus = false;
            let weak = cx.entity().downgrade();
            let generation = self.page_generation;
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |s, cx| {
                    if s.page_generation == generation {
                        target.focus(window, cx);
                    }
                });
            });
        }
    }
}

impl Render for Detail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ambient = self.ambient_palette(cx);
        let mode = theme::theme(cx).mode;
        let page = match self.page {
            Page::Overview => {
                let page = self.overview_page(window, cx);
                self.apply_pending_focus(window, cx);
                page
            }
            // Inspector versus dock is a pane decision: the page is built for
            // the width it is given. Built in prepaint, so the focus that
            // targets its rows is applied there too.
            Page::Streams => {
                let this = cx.entity().downgrade();
                adaptive(move |container, window, cx| {
                    this.update(cx, |this, cx| {
                        let page = this.streams_page(container.size.width, window, cx);
                        this.apply_pending_focus(window, cx);
                        page
                    })
                    .unwrap_or_else(|_| div().into_any_element())
                })
                .into_any_element()
            }
        };
        let direction = self.page_direction;
        // Both pages are laid out below the title-bar header, never under it.
        let page = div().relative().size_full().child(page);
        let page = if self.page_generation > 0 {
            let travel = COLUMN.effect.distance() * direction;
            page.animate_with(
                ("detail-page", self.page_generation),
                COLUMN,
                cx,
                move |el, t| el.left(travel * (1. - t)).opacity(t),
            )
        } else {
            page.into_any_element()
        };
        let content = div()
            .id("detail-content")
            .relative()
            .size_full()
            .child(page);
        let content = content.animate_enter("detail-open", CONTENT, cx);
        crate::ui::blocks::ambient_background::AmbientBackground::new(ambient, mode)
            .corners(crate::ui::blocks::window_frame::page_corners(window, cx))
            .child(div().relative().size_full().child(content))
    }
}
