//! Streams page: a compact header, one filter row (quality, Filters and the
//! active filters on the left; the count and Sort on the right), the stream
//! cards beside the inspector (or above the play dock), and read-only account
//! presence.
//!
//! The list policy (parsing, facets, sort, the suggested stream) is pure, in
//! `kinema_core::release` and `kinema_core::stream_choice`; this module wires
//! it to settings, account presence and the ranking of closest matches.
use super::streams::stream_skeleton;
use super::*;
use crate::ui::blocks::MediaHero;
use crate::ui::blocks::filter_panel::{FilterFold, FilterPanel, FilterSection};
use crate::ui::blocks::toolbar::ToolbarChip;
use crate::ui::primitives::choice_card::ChoiceChip;
use crate::ui::primitives::popover::{Popover, PopoverAlign};
use crate::ui::primitives::switch::Switch;
use crate::ui::theme::layout::streams::{
    CARD_COMPACT_BELOW, CARD_GAP, CARDS_PAGE, PLATE_HEIGHT, SHORT_HEADER_BELOW,
};
use crate::ui::theme::layout::{breakpoints, detail as layout_detail, thresholds, window_class};
use crate::ui::theme::typography::{TextRole, TypeExt, Weight};
use crate::{
    app::{AppAction, CredentialState},
    credentials::CredentialStore,
    providers::{DebridClient, DebridError},
    settings::StreamSort,
    ui::blocks::MetaItem,
    ui::blocks::ViewState,
    ui::primitives::search_field::SearchField,
    ui::primitives::segmented::Segmented,
    ui::primitives::text_input::TextInputEvent,
};
use kinema_core::release::{ReleaseFacts, Tier};
use kinema_core::sources::{DebridKind, InfoHash};
use kinema_core::stream_choice::{
    self, AudioFacet, CodecFacet, Facet, FacetSet, Presence, RangeFacet, SizeCap, SortOrder,
    StreamFilter, StreamRow, Suggestion,
};
use std::{
    cell::RefCell,
    collections::HashSet,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
pub(super) struct StreamPage {
    pub search: Option<Entity<SearchField>>,
    sort: Option<Entity<Select<StreamSort>>>,
    /// Service the selected row plays with; follows account presence until
    /// the user picks one.
    pub play_service: Option<DebridKind>,
    pub service_chosen: bool,
    /// Full file name disclosure in the inspector; reset when the selection changes.
    pub file_detail_open: bool,
    /// True once the user clicked/played a row; otherwise the first row is followed.
    pub explicit_selection: bool,
    pub drawer_scroll: ScrollHandle,
    /// Name filter, for this visit.
    pub query: String,
    /// Language filter (codes named in releases), for this visit.
    pub languages: Vec<String>,
    /// Open folds in the Filters panel (`FOLD_*`).
    pub open_folds: HashSet<&'static str>,
    /// Every language chip, not only the most common.
    pub all_languages: bool,
    /// Cards rendered before "Show more" once the user asked for more (or
    /// moved past the end with the keyboard); 0 shows what fits.
    pub limit: usize,
    /// Cards that fit the list viewport above "Show more", from the last
    /// frame's layout (see [`cards_that_fit`]).
    pub fit: usize,
    /// Cards rendered in the last frame.
    pub shown: usize,
    /// The card under the pointer (shows its play disc).
    pub hovered: Option<usize>,
    /// Scroll-area child index of each rendered card, for keyboard scrolling.
    pub card_items: HashMap<usize, usize>,
    pub wide: bool,
    pub accounts: Vec<(DebridKind, AccountPresence)>,
    /// Parsed facts of the loaded list, keyed by its generation and length.
    facts: RefCell<Option<FactsCache>>,
    counts: HashMap<IndexerKind, usize>,
    count_target: Option<PlaybackTarget>,
    count_cancel: Option<Arc<AtomicBool>>,
    count_task: Option<Task<()>>,
    account_key: Option<(Option<PlaybackTarget>, Vec<DebridKind>)>,
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
    task: Option<Task<()>>,
    subscriptions: Vec<Subscription>,
}
#[cfg(feature = "ui-probe")]
impl StreamPage {
    /// Fixture only: one neutral "Checking" account without touching credentials.
    pub(super) fn fixture_checking_account(
        &mut self,
        key: (Option<PlaybackTarget>, Vec<DebridKind>),
    ) {
        self.account_key = Some(key);
        self.accounts = vec![(DebridKind::RealDebrid, AccountPresence::Checking)];
    }
    /// Fixture only: AllDebrid holds `present`, Real-Debrid answered with none.
    pub(super) fn fixture_accounts(
        &mut self,
        key: (Option<PlaybackTarget>, Vec<DebridKind>),
        present: HashSet<InfoHash>,
    ) {
        self.account_key = Some(key);
        self.accounts = vec![
            (DebridKind::AllDebrid, AccountPresence::Known(present)),
            (
                DebridKind::RealDebrid,
                AccountPresence::Known(HashSet::new()),
            ),
        ];
    }
}
impl Drop for StreamPage {
    fn drop(&mut self) {
        if let Some(cancel) = &self.count_cancel {
            cancel.store(true, Ordering::Release);
        }
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Release);
        }
    }
}
/// Parsed facts keyed by the list generation and length.
type FactsCache = (u64, usize, Rc<Vec<ReleaseFacts>>);

pub(super) enum AccountPresence {
    Checking,
    Known(HashSet<InfoHash>),
    Unknown,
}
impl AccountPresence {
    pub fn contains(&self, hash: &InfoHash) -> bool {
        matches!(self, Self::Known(hashes) if hashes.contains(hash))
    }
}
/// Presence across every connected account: `In` when one holds it, `NotIn`
/// only when every account answered.
pub(super) fn presence_of(accounts: &[(DebridKind, AccountPresence)], hash: &InfoHash) -> Presence {
    if accounts.iter().any(|(_, state)| state.contains(hash)) {
        Presence::In
    } else if accounts
        .iter()
        .all(|(_, state)| matches!(state, AccountPresence::Known(_)))
    {
        Presence::NotIn
    } else {
        Presence::Unknown
    }
}
pub(super) fn service_name(kind: DebridKind) -> &'static str {
    match kind {
        DebridKind::RealDebrid => "Real-Debrid",
        DebridKind::AllDebrid => "AllDebrid",
    }
}
impl Quality {
    pub(super) fn tier(self) -> Option<Tier> {
        match self {
            Quality::All => None,
            Quality::Uhd => Some(Tier::Uhd),
            Quality::Hd => Some(Tier::Hd),
            Quality::Sd => Some(Tier::Sd),
            Quality::Other => Some(Tier::Other),
        }
    }
    fn of(tier: Tier) -> Self {
        match tier {
            Tier::Uhd => Quality::Uhd,
            Tier::Hd => Quality::Hd,
            Tier::Sd => Quality::Sd,
            Tier::Other => Quality::Other,
        }
    }
}
fn sort_label(sort: StreamSort) -> &'static str {
    match sort {
        StreamSort::Suggested => "Suggested",
        StreamSort::Quality => "Quality",
        StreamSort::Seeders => "Most seeders",
        StreamSort::Size => "Largest",
        StreamSort::Smallest => "Smallest",
    }
}

/// The filtered, ordered list and what the page says about it.
pub(super) struct StreamList {
    pub facts: Rc<Vec<ReleaseFacts>>,
    /// Candidate positions to show, in order.
    pub visible: Vec<usize>,
    /// Rows passing every filter except quality, per tier.
    pub tier_counts: HashMap<Tier, usize>,
    /// Rows passing every filter except quality.
    pub unfiltered_tier: usize,
    /// The pinned suggestion (Suggested sort, not ranked).
    pub suggestion: Option<Suggestion>,
    /// Languages named by at least one release.
    pub languages: Vec<String>,
    /// Releases known to be in an account.
    pub in_account: usize,
    pub episode: bool,
}

/// What the Filters popover counts and lists, taken from the loaded list.
#[derive(Default)]
pub(super) struct FilterFacts {
    pub facts: Rc<Vec<ReleaseFacts>>,
    pub languages: Vec<String>,
    pub episode: bool,
    pub in_account: usize,
    /// Quality options with their counts (shown only on narrow frames).
    pub quality: Vec<(Quality, SharedString, usize)>,
}

/// A switch with a quiet line under it.
fn filter_switch(switch: Switch, note: String, p: &theme::Palette) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(s::S2)
        .child(switch)
        .child(
            div()
                .pl(s::S2)
                .text(TextRole::Caption)
                .text_color(p.ink_3)
                .child(note),
        )
        .into_any_element()
}

/// An active filter shown as a removable chip.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ActiveFacet {
    /// Only while quality lives in Filters (narrow frames).
    Quality(Quality),
    /// Only releases in a debrid account (the service names).
    Account(String),
    Range(RangeFacet),
    Codec(CodecFacet),
    Audio(AudioFacet),
    Size(SizeCap),
    Packs,
    Language(String),
    Name(String),
}
impl ActiveFacet {
    fn label(&self) -> String {
        match self {
            Self::Quality(q) => q.label().to_owned(),
            Self::Account(names) => format!("In {names}"),
            Self::Range(f) => f.label().to_owned(),
            Self::Codec(f) => f.label().to_owned(),
            Self::Audio(f) => f.label().to_owned(),
            Self::Size(cap) => cap.label().to_owned(),
            Self::Packs => "No season packs".to_owned(),
            Self::Language(code) => format!("Names {code}"),
            Self::Name(text) => format!("\u{201c}{text}\u{201d}"),
        }
    }
}

impl Detail {
    fn save_stream_settings(
        &mut self,
        edit: impl FnOnce(&mut crate::settings::Settings),
        cx: &mut Context<Self>,
    ) {
        let mut settings = self
            .coordinator
            .read(cx)
            .settings
            .clone()
            .unwrap_or_default();
        edit(&mut settings);
        self.coordinator.update(cx, |c, cx| {
            c.settings = Some(settings.clone());
            c.command(AppAction::SaveSettings(settings), cx);
        });
        cx.notify();
    }
    pub(super) fn stream_prefs(&self, cx: &App) -> crate::settings::StreamPreferences {
        self.coordinator
            .read(cx)
            .settings
            .as_ref()
            .map(|s| s.streams)
            .unwrap_or_default()
    }
    fn prepare_stream_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stream_page.search.is_none() {
            let search = cx.new(|cx| {
                let mut field = SearchField::new(window, cx);
                field.set_placeholder("Group, tracker or any word", cx);
                field
            });
            // Local filtering is cheap: follow every edit, not the debounced event.
            let input = search.read(cx).input();
            self.stream_page
                .subscriptions
                .push(cx.subscribe(&input, |this, input, event, cx| {
                    if *event == TextInputEvent::Changed {
                        this.stream_page.query = input.read(cx).text().trim().to_owned();
                        this.stream_page.limit = 0;
                        cx.notify();
                    }
                }));
            self.stream_page.search = Some(search);
            let active = self.stream_prefs(cx).sort;
            let sort = cx.new(|cx| {
                Select::new(
                    active,
                    [
                        StreamSort::Suggested,
                        StreamSort::Quality,
                        StreamSort::Seeders,
                        StreamSort::Size,
                        StreamSort::Smallest,
                    ]
                    .into_iter()
                    .map(|sort| (sort, sort_label(sort).into()))
                    .collect(),
                    cx,
                )
                .icon(IconName::Sort)
                .prefix("Sort")
            });
            self.stream_page.subscriptions.push(cx.subscribe(
                &sort,
                |this, _, event: &SelectEvent<StreamSort>, cx| {
                    let SelectEvent::Changed(sort) = event;
                    this.save_stream_settings(|s| s.streams.sort = *sort, cx);
                },
            ));
            self.stream_page.sort = Some(sort);
        }
        if self.stream_page.count_target != self.target {
            if let Some(cancel) = self.stream_page.count_cancel.take() {
                cancel.store(true, Ordering::Release);
            }
            self.stream_page.count_task = None;
            self.stream_page.count_target = self.target.clone();
            self.stream_page.counts.clear();
            let inactive = other_indexer(*self.indexer.read(cx).value());
            let target = self.target.clone();
            let cancel = Arc::new(AtomicBool::new(false));
            self.stream_page.count_cancel = Some(cancel.clone());
            #[cfg(feature = "ui-probe")]
            let fixture_count = target
                .as_ref()
                .and_then(|target| {
                    self.coordinator
                        .read(cx)
                        .fixture_sources
                        .get(&(inactive, target.clone()))
                })
                .map(|s| s.candidates.len());
            #[cfg(not(feature = "ui-probe"))]
            let fixture_count: Option<usize> = None;
            #[cfg(feature = "ui-probe")]
            let offline = !self.coordinator.read(cx).fixture_sources.is_empty();
            #[cfg(not(feature = "ui-probe"))]
            let offline = false;
            let completion_cancel = cancel.clone();
            let job = cx.background_executor().spawn(async move {
                if let Some(count) = fixture_count {
                    return Some(count);
                }
                if offline {
                    return None;
                }
                target.and_then(|target| {
                    crate::sources::IndexerClient::new()
                        .and_then(|client| client.fetch(inactive, &target, &cancel))
                        .ok()
                        .map(|s| s.candidates.len())
                })
            });
            let target = self.target.clone();
            self.stream_page.count_task = Some(cx.spawn(async move |this, cx| {
                let count = job.await;
                let _ = this.update(cx, |this, cx| {
                    if !completion_cancel.load(Ordering::Acquire)
                        && this.stream_page.count_target == target
                        && let Some(count) = count
                    {
                        this.stream_page.counts.insert(inactive, count);
                        cx.notify();
                    }
                });
            }));
        }
        let configured = self.configured_accounts(cx);
        let key = (self.target.clone(), configured.clone());
        if self.stream_page.account_key.as_ref() == Some(&key) {
            return;
        }
        if let Some(cancel) = self.stream_page.cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        self.stream_page.task = None;
        self.stream_page.account_key = Some(key);
        self.stream_page.generation = self.stream_page.generation.wrapping_add(1);
        self.stream_page.accounts = configured
            .iter()
            .map(|k| (*k, AccountPresence::Checking))
            .collect();
        if configured.is_empty() {
            return;
        }
        let generation = self.stream_page.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.stream_page.cancel = Some(cancel.clone());
        let jobs: Vec<_> = configured
            .into_iter()
            .map(|kind| {
                let cancel = cancel.clone();
                cx.background_executor().spawn(async move {
                    let result = CredentialStore::new()
                        .get(kind)
                        .map_err(|_| DebridError::CredentialRejected)
                        .and_then(|secret| DebridClient::new(kind, secret))
                        .and_then(|client| client.account_torrents(&cancel));
                    (kind, result)
                })
            })
            .collect();
        self.stream_page.task = Some(cx.spawn(async move |this, cx| {
            for job in jobs {
                let (kind, result) = job.await;
                if cancel.load(Ordering::Acquire) {
                    return;
                }
                let _ = this.update(cx, |this, cx| {
                    if this.stream_page.generation != generation {
                        return;
                    }
                    if let Some((_, state)) = this
                        .stream_page
                        .accounts
                        .iter_mut()
                        .find(|(k, _)| *k == kind)
                    {
                        *state = match result {
                            Ok(hashes) => AccountPresence::Known(hashes),
                            Err(_) => AccountPresence::Unknown,
                        };
                    }
                    this.refresh_default_stream_service(cx);
                    cx.notify();
                });
            }
        }));
    }
    fn choose_indexer(&mut self, kind: IndexerKind, cx: &mut Context<Self>) {
        self.save_stream_settings(|s| s.indexer = kind, cx);
        self.indexer.update(cx, |select, cx| {
            if *select.value() != kind {
                select.set_value(kind, cx);
                cx.emit(SelectEvent::Changed(kind));
            }
        });
    }
    fn is_episode_target(&self) -> bool {
        matches!(self.target, Some(PlaybackTarget::Episode { .. }))
    }
    /// Parsed facts of `sources`, reused while the list is unchanged. Movies
    /// never count as packs ("Complete" names collections there).
    fn stream_facts(
        &self,
        sources: &crate::metadata_bridge::SourceSet,
        cx: &App,
    ) -> Rc<Vec<ReleaseFacts>> {
        let generation = self.coordinator.read(cx).sources.generation();
        let len = sources.candidates.len();
        if let Some((g, l, facts)) = self.stream_page.facts.borrow().as_ref()
            && *g == generation
            && *l == len
        {
            return facts.clone();
        }
        let episode = self.is_episode_target();
        let facts: Rc<Vec<ReleaseFacts>> = Rc::new(
            sources
                .candidates
                .iter()
                .map(|c| {
                    let mut facts = ReleaseFacts::of(c);
                    facts.pack &= episode;
                    facts
                })
                .collect(),
        );
        *self.stream_page.facts.borrow_mut() = Some((generation, len, facts.clone()));
        facts
    }
    /// The filtered and ordered list for the current preferences.
    pub(super) fn stream_list(
        &self,
        sources: &crate::metadata_bridge::SourceSet,
        cx: &App,
    ) -> StreamList {
        let prefs = self.stream_prefs(cx);
        let facts = self.stream_facts(sources, cx);
        let accounts = &self.stream_page.accounts;
        let presence: Vec<Presence> = if accounts.is_empty() {
            vec![Presence::NotIn; sources.candidates.len()]
        } else {
            sources
                .candidates
                .iter()
                .map(|c| presence_of(accounts, &c.torrent.hash))
                .collect()
        };
        let rows: Vec<StreamRow<'_>> = sources
            .candidates
            .iter()
            .enumerate()
            .map(|(i, c)| StreamRow {
                facts: &facts[i],
                raw_name: &c.name,
                size: c.size,
                seeders: c.seeders,
                presence: presence[i],
            })
            .collect();
        let episode = self.is_episode_target();
        let episode_exists = stream_choice::episode_release_exists(&rows);
        let filter = StreamFilter {
            tier: None,
            account_only: prefs.account_only && !accounts.is_empty(),
            ranges: prefs.range,
            codecs: prefs.codec,
            audio: prefs.audio,
            size_cap: prefs.size_cap,
            hide_packs: prefs.hide_packs && episode,
            languages: &self.stream_page.languages,
            text: &self.stream_page.query,
        };
        let base: Vec<usize> = (0..rows.len())
            .filter(|i| filter.matches(&rows[*i], episode_exists))
            .collect();
        let mut tier_counts = HashMap::new();
        for i in &base {
            *tier_counts.entry(rows[*i].facts.tier()).or_insert(0) += 1;
        }
        let tier = self.filter.tier();
        let mut visible: Vec<usize> = base
            .iter()
            .copied()
            .filter(|i| tier.is_none_or(|t| rows[*i].facts.tier() == t))
            .collect();
        let order = prefs.sort.order();
        stream_choice::sort(&rows, &mut visible, order);
        let mut suggestion = None;
        if let Some(ranking) = &self.ranking {
            // A ranked list (a remembered release to match) overrides the sort:
            // the closest streams come first and the first is preselected.
            let generation = self.coordinator.read(cx).sources.generation();
            ranking.arrange(generation, sources, &mut visible);
        } else if order == SortOrder::Suggested {
            suggestion = stream_choice::suggest(&rows, &visible)
                .filter(|s| visible.first() == Some(&s.index));
        }
        StreamList {
            languages: stream_choice::languages_present(&rows),
            in_account: presence.iter().filter(|p| **p == Presence::In).count(),
            unfiltered_tier: base.len(),
            facts: facts.clone(),
            visible,
            tier_counts,
            suggestion,
            episode,
        }
    }
    /// Debrid services with stored credentials, in settings order.
    pub(super) fn configured_accounts(&self, cx: &App) -> Vec<DebridKind> {
        self.coordinator
            .read(cx)
            .credentials
            .iter()
            .filter_map(|(kind, state)| matches!(state, CredentialState::Present).then_some(*kind))
            .collect()
    }
    pub(super) fn stream_indices(
        &self,
        sources: &crate::metadata_bridge::SourceSet,
        cx: &App,
    ) -> Vec<usize> {
        self.stream_list(sources, cx).visible
    }
    /// Filters behind the Filters button and the per-visit ones, as chips.
    pub(super) fn active_facets(&self, cx: &App) -> Vec<ActiveFacet> {
        let prefs = self.stream_prefs(cx);
        let mut out: Vec<ActiveFacet> = Vec::new();
        out.extend(prefs.range.iter().map(ActiveFacet::Range));
        out.extend(prefs.codec.iter().map(ActiveFacet::Codec));
        out.extend(prefs.audio.iter().map(ActiveFacet::Audio));
        if prefs.size_cap != SizeCap::Any {
            out.push(ActiveFacet::Size(prefs.size_cap));
        }
        if prefs.hide_packs && self.is_episode_target() {
            out.push(ActiveFacet::Packs);
        }
        out.extend(
            self.stream_page
                .languages
                .iter()
                .cloned()
                .map(ActiveFacet::Language),
        );
        if !self.stream_page.query.is_empty() {
            out.push(ActiveFacet::Name(self.stream_page.query.clone()));
        }
        out
    }
    fn remove_facet(&mut self, facet: &ActiveFacet, window: &mut Window, cx: &mut Context<Self>) {
        self.stream_page.limit = 0;
        match facet {
            ActiveFacet::Quality(_) => {
                self.save_stream_settings(|s| s.streams.quality = Quality::All, cx)
            }
            ActiveFacet::Account(_) => {
                self.save_stream_settings(|s| s.streams.account_only = false, cx)
            }
            ActiveFacet::Range(f) => {
                let f = *f;
                self.save_stream_settings(|s| s.streams.range = s.streams.range.toggled(f), cx)
            }
            ActiveFacet::Codec(f) => {
                let f = *f;
                self.save_stream_settings(|s| s.streams.codec = s.streams.codec.toggled(f), cx)
            }
            ActiveFacet::Audio(f) => {
                let f = *f;
                self.save_stream_settings(|s| s.streams.audio = s.streams.audio.toggled(f), cx)
            }
            ActiveFacet::Size(_) => {
                self.save_stream_settings(|s| s.streams.size_cap = SizeCap::Any, cx)
            }
            ActiveFacet::Packs => self.save_stream_settings(|s| s.streams.hide_packs = false, cx),
            ActiveFacet::Language(code) => {
                self.stream_page.languages.retain(|l| l != code);
                cx.notify();
            }
            ActiveFacet::Name(_) => self.clear_name_filter(window, cx),
        }
    }
    fn clear_name_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        self.stream_page.query.clear();
        if let Some(search) = &self.stream_page.search {
            search.update(cx, |field, cx| field.set_text("", cx));
        }
        cx.notify();
    }
    /// Clear every advanced and per-visit filter (quality, sort and the
    /// account toggle stay).
    pub(super) fn clear_stream_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stream_page.languages.clear();
        self.stream_page.limit = 0;
        self.clear_name_filter(window, cx);
        if self.stream_prefs(cx).advanced_count() > 0 {
            self.save_stream_settings(|s| s.streams = s.streams.without_advanced(), cx);
        }
    }
    /// "Show all": clear every filter, including quality and the account toggle.
    fn show_all_streams(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_stream_filters(window, cx);
        self.save_stream_settings(
            |s| {
                s.streams.quality = Quality::All;
                s.streams.account_only = false;
            },
            cx,
        );
    }

    /// The page for a container `width` wide: the inspector beside the list
    /// when the content frame is wide enough, the play dock otherwise. Built
    /// inside [`adaptive`](crate::ui::primitives::adaptive) by `Detail::render`.
    pub(super) fn streams_page(
        &mut self,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.prepare_stream_page(window, cx);
        let p = self.tinted_palette(cx);
        let frame = content_width(width, gutter(cx));
        self.stream_page.wide = frame >= thresholds::STREAMS_INSPECTOR_MIN_FRAME;
        let wide = self.stream_page.wide;
        let class = window_class(window);
        let short = window.viewport_size().height < SHORT_HEADER_BELOW;
        // Very short windows: the header and filters scroll with the list.
        let scroll_head = class.compact_height;
        let phone = frame < breakpoints::MEDIUM;
        let title = self.display_title(cx);
        let (sources, busy, error, prefs) = {
            let c = self.coordinator.read(cx);
            (
                c.sources.value().cloned(),
                c.sources.busy(),
                c.sources.error().map(str::to_owned),
                c.settings.as_ref().map(|s| s.streams).unwrap_or_default(),
            )
        };
        let all_facts = sources.as_ref().map(|s| self.stream_facts(s, cx));
        self.filter = prefs.quality.for_visit(|q| {
            all_facts
                .as_ref()
                .is_some_and(|facts| facts.iter().any(|f| Quality::of(f.tier()) == q))
        });
        let active = *self.indexer.read(cx).value();
        let provider = indexer_name(active);
        let total = sources.as_ref().map_or(0, |s| s.candidates.len());
        if sources.is_some() && !busy {
            self.stream_page.counts.insert(active, total);
        }
        let list = sources.as_ref().map(|s| self.stream_list(s, cx));
        if let Some(list) = &list {
            self.reconcile_stream_selection(&list.visible, cx);
        }
        let hero = if short {
            self.streams_short_header(&title, cx)
        } else {
            self.streams_hero(&title, cx)
        };
        let lane = crate::ui::theme::layout::controls::SCROLLBAR_LANE;
        let inspector_width = (frame * layout_detail::STREAMS_INSPECTOR_FRACTION).clamp(
            layout_detail::STREAMS_INSPECTOR_MIN,
            layout_detail::STREAMS_INSPECTOR_MAX,
        );
        let list_width = if wide {
            frame - inspector_width - s::S24 - lane
        } else {
            frame
        };
        let compact = list_width < CARD_COMPACT_BELOW;
        // In a very short window quality moves into Filters, keeping one row.
        let tabs = frame >= thresholds::STREAMS_QUALITY_TABS_MIN_FRAME && !scroll_head;
        let controls = self.stream_controls(
            list.as_ref(),
            total,
            provider,
            busy,
            tabs,
            phone,
            window,
            cx,
        );

        let sel = selection(
            sources.is_some(),
            sources.as_ref().is_some_and(|s| s.candidates.is_empty()),
            error.is_some(),
            busy,
        );
        let mut items: Vec<AnyElement> = Vec::new();
        let (hero, controls) = if scroll_head {
            items.push(hero);
            items.push(div().w_full().pb(s::S8).child(controls).into_any_element());
            (None, None)
        } else {
            (Some(hero), Some(controls))
        };
        let total_visible = list.as_ref().map_or(0, |l| l.visible.len());
        let omitted = sources.as_ref().is_some_and(|s| s.omitted > 0);
        if short {
            // Nothing fits above the fold anyway: the list scrolls.
            self.stream_page.fit = CARDS_PAGE;
        } else {
            self.measure_fit(total_visible, !wide, phone, omitted, window, cx);
        }
        self.stream_page.card_items.clear();
        match (sel.state, &sources, &list) {
            (ViewState::Content, Some(sources), Some(list)) => {
                items.extend(self.stream_notes(&prefs, cx));
                if list.visible.is_empty() {
                    items.push(self.filtered_empty(total, &prefs, cx));
                } else {
                    self.stream_cards(sources, list, provider, compact, short, &mut items, cx);
                }
            }
            (ViewState::Loading, ..) => {
                items.push(
                    div()
                        .w_full()
                        .pb(s::S8)
                        .flex()
                        .items_center()
                        .gap(s::S8)
                        .text(TextRole::Body)
                        .weight(Weight::Semibold)
                        .text_color(p.ink_1)
                        .child(
                            crate::ui::primitives::Spinner::new("streams-searching")
                                .size(s::S16)
                                .decorative(true),
                        )
                        .child(format!("Searching {provider}\u{2026}"))
                        .into_any_element(),
                );
                items.push(stream_skeleton(compact));
            }
            (ViewState::Error, ..) => items.push(self.streams_failure(provider, error, cx)),
            _ => items.push(self.streams_nothing(provider, cx)),
        }
        let gutter_px = gutter(cx);
        let list_column = div().flex_1().min_w_0().h_full().child(
            ScrollArea::new("streams-scroll", self.streams_scroll.clone())
                .label("Streams")
                .gutter(lane)
                .children(items)
                // In a short window the dock takes its own space instead.
                .child(div().h(streams::dock_clearance(!wide && !short, phone && !short))),
        );
        let selected = sources
            .as_ref()
            .and_then(|s| self.selected.and_then(|i| s.candidates.get(i)))
            .cloned();
        let mut body = div()
            .size_full()
            .flex()
            .items_start()
            .gap(s::S24)
            .child(list_column);
        if wide
            && let (Some(candidate), Some(list)) = (&selected, &list)
            && let Some(i) = self.selected
        {
            // Sticky: the inspector column never scrolls with the list; it
            // scrolls internally only when taller than the viewport.
            body = body.child(
                div().w(inspector_width + lane).flex_none().h_full().child(
                    ScrollArea::new(
                        "streams-drawer-scroll",
                        self.stream_page.drawer_scroll.clone(),
                    )
                    .label("Selected stream")
                    .gutter(lane)
                    .child(div().pb(s::S24).child(self.stream_inspector(
                        i,
                        candidate,
                        list,
                        provider,
                        inspector_width,
                        cx,
                    ))),
                ),
            );
        }
        let dock = (!wide)
            .then_some(selected.as_ref())
            .flatten()
            .zip(list.as_ref())
            .map(|(candidate, list)| {
                // Short windows: below the list, so it never covers a card.
                div()
                    .w_full()
                    .flex_none()
                    .when(short, |el| el.pt(s::S8).pb(s::S16))
                    .when(!short, |el| el.absolute().left_0().right_0().bottom(s::S16))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w_full()
                            .max_w(geometry::PAGE_MAX_WIDTH)
                            .px(gutter_px)
                            .child(self.play_dock(candidate, list, phone, cx)),
                    )
            });
        let (docked, floating) = if short { (dock, None) } else { (None, dock) };
        div()
            .id("detail-streams-page")
            .track_focus(&self.page_focus)
            .size_full()
            .relative()
            .bg(p.canvas)
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .children(hero.map(|hero| {
                        if short {
                            div().w_full().flex().justify_center().child(
                                div()
                                    .w_full()
                                    .max_w(geometry::PAGE_MAX_WIDTH)
                                    .px(gutter_px)
                                    .child(hero),
                            )
                        } else {
                            div().w_full().child(hero)
                        }
                    }))
                    .children(controls.map(|controls| {
                        div().w_full().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(geometry::PAGE_MAX_WIDTH)
                                .px(gutter_px)
                                .pb(if short { s::S4 } else { s::S12 })
                                .child(controls),
                        )
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .w_full()
                                    .max_w(geometry::PAGE_MAX_WIDTH)
                                    .px(gutter_px)
                                    .h_full()
                                    .child(body),
                            ),
                    )
                    .children(docked),
            )
            .children(floating)
            .into_any_element()
    }

    /// Compact header: the Detail backdrop recipe with a small poster, the
    /// display title, and the episode or the movie's facts.
    fn streams_hero(&mut self, title: &BrowseTitle, cx: &mut Context<Self>) -> AnyElement {
        let p = self.tinted_palette(cx);
        let wide = self.stream_page.wide;
        let (poster_url, backdrop) = self.hero_art(title, cx);
        let mut poster = div().size_full().bg(p.surface_3);
        if let Some(image) = self.image(
            poster_url.as_deref(),
            ArtworkKind::Poster,
            &self.title.key(),
            cx,
        ) {
            poster = poster.child(img(image).size_full().object_fit(ObjectFit::Cover));
        }
        let mut hero = MediaHero::new("streams-hero", title.name().to_owned())
            .eyebrow("Choose a stream")
            .title_role(TextRole::Display)
            .backdrop(backdrop)
            .poster(poster)
            .fade_into(p.canvas)
            .min_height(Pixels::ZERO)
            .frame(gutter(cx), geometry::PAGE_MAX_WIDTH)
            .sizing(
                if wide {
                    geometry::STREAMS_POSTER_WIDTH
                } else {
                    geometry::STREAMS_POSTER_WIDTH_NARROW
                },
                layout_detail::STREAMS_OVERVIEW_MAX_WIDTH,
            );
        if let Some(episode) = &self.episode {
            hero = hero.meta_badge(Badge::new(episode_marker(episode)).icon(IconName::Tv));
            if let Some(name) = episode.name.as_deref().filter(|n| !n.trim().is_empty()) {
                hero = hero.meta(
                    div()
                        .text(TextRole::Title)
                        .weight(Weight::Semibold)
                        .text_color(p.ink_1)
                        .child(name.to_owned()),
                );
            }
        }
        let mut chips = Vec::new();
        if let Some(runtime) = self.stream_runtime(cx) {
            chips.push(format!("{runtime} min"));
        }
        if let Some(year) = title.year() {
            chips.push(year.to_string());
        }
        if self.episode.is_none() {
            chips.extend(title.genres().iter().take(2).cloned());
        }
        for chip in chips {
            hero = hero.meta_item(MetaItem::Badge(Badge::new(chip)));
        }
        hero.into_any_element()
    }

    /// Short windows: the header is one line naming what is being chosen.
    fn streams_short_header(&mut self, title: &BrowseTitle, cx: &mut Context<Self>) -> AnyElement {
        let p = self.tinted_palette(cx);
        let m = theme::metrics(cx);
        let mut facts = Vec::new();
        if let Some(episode) = &self.episode {
            facts.push(episode_marker(episode));
            facts.extend(episode.name.clone().filter(|n| !n.trim().is_empty()));
        }
        if let Some(runtime) = self.stream_runtime(cx) {
            facts.push(format!("{runtime} min"));
        }
        if let Some(year) = title.year() {
            facts.push(year.to_string());
        }
        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(s::S12)
            .py(s::S4)
            .child(
                div()
                    .min_w_0()
                    .text_at(TextRole::Title, &m)
                    .text_color(p.ink_1)
                    .clamp_lines(1)
                    .child(title.name().to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .text_at(TextRole::BodySm, &m)
                    .tabular()
                    .text_color(p.ink_3)
                    .child(facts.join(" \u{b7} ")),
            )
            .into_any_element()
    }

    /// Runtime of what plays: the episode's, else the movie's. `None` when
    /// unknown (bitrates are then not shown).
    pub(super) fn stream_runtime(&self, cx: &App) -> Option<u32> {
        match &self.episode {
            Some(episode) => episode.runtime_minutes,
            None => self
                .title_facts(cx)
                .runtime_minutes
                .or(self.display_title(cx).runtime().map(u32::from)),
        }
        .filter(|m| *m > 0)
    }

    /// The filter row: filters on the left (quality tabs, Filters, the active
    /// filters as removable chips), the count and Sort on the right. Below
    /// [`thresholds::STREAMS_QUALITY_TABS_MIN_FRAME`] quality moves into
    /// Filters.
    #[allow(clippy::too_many_arguments)]
    fn stream_controls(
        &mut self,
        list: Option<&StreamList>,
        total: usize,
        provider: &'static str,
        busy: bool,
        tabs: bool,
        phone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *theme::palette(cx);
        let prefs = self.stream_prefs(cx);
        let mut leading = Cluster::new(s::S8).row_gap(s::S8).align(Align::Center);
        if tabs {
            let options = self.quality_options(list.map(|l| l.facts.as_slice()));
            let counts: Vec<Option<usize>> = options
                .iter()
                .map(|(q, _)| list.map(|l| quality_count(l, *q)))
                .collect();
            let weak = cx.entity().downgrade();
            leading = leading.child(
                Segmented::new("streams-quality", options, self.filter)
                    .counts(counts)
                    .label("Quality")
                    .size(crate::ui::theme::ControlSize::Md)
                    .on_change(move |q, _, cx| {
                        let q = *q;
                        let _ = weak.update(cx, |this, cx| {
                            this.stream_page.limit = 0;
                            this.save_stream_settings(|s| s.streams.quality = q, cx)
                        });
                    }),
            );
        }
        let chips = self.toolbar_facets(!tabs, cx);
        let weak = cx.entity().downgrade();
        let facts = list.map(|l| FilterFacts {
            facts: l.facts.clone(),
            languages: l.languages.clone(),
            episode: l.episode,
            in_account: l.in_account,
            quality: self
                .quality_options(Some(&l.facts))
                .into_iter()
                .map(|(q, label)| (q, label, quality_count(l, q)))
                .collect(),
        });
        let presentation = crate::ui::primitives::overlay::presentation(window, cx);
        leading = leading.child(
            div().debug_selector(|| "streams-filters".into()).child(
                Popover::new("streams-filters")
                    .label("Filters")
                    .align(PopoverAlign::Start)
                    .presentation(presentation)
                    .trigger_with({
                        let count = chips.len();
                        move |open| {
                            ToolbarChip::new(IconName::Filters, "Filters")
                                .count(count)
                                .open(open)
                                .chevron(true)
                        }
                    })
                    .content_with(move |_, _, cx| {
                        weak.update(cx, |this, cx| this.filters_panel(facts, busy, !tabs, cx))
                            .unwrap_or_else(|_| div().into_any_element())
                    }),
            ),
        );
        let sort = self.stream_page.sort.clone();
        if let Some(sort) = &sort {
            sort.update(cx, |select, cx| {
                if *select.value() != prefs.sort {
                    select.set_value(prefs.sort, cx);
                }
            });
        }
        // Phones: Filters and Sort share a row; the count wraps below.
        if phone {
            leading = leading.children(sort.clone());
        }
        for (n, facet) in chips.iter().enumerate() {
            let label = facet.label();
            let weak = cx.entity().downgrade();
            let facet = facet.clone();
            leading = leading.child(
                Button::new(("streams-active-filter", n), label.clone())
                    .variant(ButtonVariant::Quiet)
                    .icon(IconName::Close)
                    .name(format!("Remove filter {label}"))
                    .on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| this.remove_facet(&facet, window, cx));
                    }),
            );
        }
        if chips.len() > 1 {
            leading = leading.child(
                Button::new("streams-clear-filters", "Clear")
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.clear_toolbar_filters(!tabs, window, cx)
                    })),
            );
        }

        let mut trailing = Cluster::new(s::S12).align(Align::Center);
        if let Some(list) = list {
            let visible = list.visible.len();
            let count = if visible == total {
                format!(
                    "{total} {} \u{b7} {provider}",
                    plural(total, "stream", "streams")
                )
            } else {
                format!(
                    "{visible} of {total} {}",
                    plural(total, "stream", "streams")
                )
            };
            trailing = trailing.child(
                div()
                    .text(TextRole::BodySm)
                    .weight(Weight::Medium)
                    .tabular()
                    .text_color(p.ink_2)
                    .child(count),
            );
        }
        if !phone {
            trailing = trailing.children(sort);
        }
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(s::S8)
            .text_color(p.ink_1)
            .child(leading)
            .child(trailing)
            .into_any_element()
    }

    /// How many cards fit the list viewport above "Show more", measured from
    /// the last frame's card bounds (so headings, notes and density count),
    /// extrapolated by the card pitch past the cards already drawn. Until a
    /// frame has been measured it estimates and asks for another frame; it
    /// settles in at most two.
    fn measure_fit(
        &mut self,
        total: usize,
        narrow: bool,
        phone: bool,
        omitted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = &self.streams_scroll;
        let viewport = handle.bounds();
        let top = viewport.top() + handle.offset().y;
        let mut items: Vec<usize> = self.stream_page.card_items.values().copied().collect();
        items.sort_unstable();
        let bottoms: Vec<Pixels> = items
            .iter()
            .filter_map(|ix| handle.bounds_for_item(*ix))
            .map(|b| b.bottom() - top)
            .collect();
        let consecutive = items.len() >= 2 && items[items.len() - 1] == items[items.len() - 2] + 1;
        let pitch = if consecutive && bottoms.len() >= 2 {
            bottoms[bottoms.len() - 1] - bottoms[bottoms.len() - 2]
        } else {
            PLATE_HEIGHT + s::S8 * 2. + CARD_GAP
        };
        let show_more = s::S4 + theme::metrics(cx).control(theme::ControlSize::Md);
        let clearance = streams::dock_clearance(narrow, phone)
            + if omitted {
                s::S24 + s::S8
            } else {
                Pixels::ZERO
            };
        let measured = viewport.size.height > Pixels::ZERO && !bottoms.is_empty();
        let height = if viewport.size.height > Pixels::ZERO {
            viewport.size.height
        } else {
            window.viewport_size().height / 2.
        };
        let fit = cards_that_fit(&bottoms, pitch, height, show_more, clearance, total);
        if !measured || fit != self.stream_page.fit {
            self.stream_page.fit = fit;
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
    }

    /// The active filters shown as chips in the filter row: quality (only
    /// while it lives in Filters), the account filter, then the rest.
    fn toolbar_facets(&self, quality_in_filters: bool, cx: &App) -> Vec<ActiveFacet> {
        let prefs = self.stream_prefs(cx);
        let mut out = Vec::new();
        if quality_in_filters && self.filter != Quality::All {
            out.push(ActiveFacet::Quality(self.filter));
        }
        if prefs.account_only && !self.stream_page.accounts.is_empty() {
            out.push(ActiveFacet::Account(self.account_names()));
        }
        out.extend(self.active_facets(cx));
        out
    }

    /// "AllDebrid" or "AllDebrid or Real-Debrid".
    fn account_names(&self) -> String {
        self.stream_page
            .accounts
            .iter()
            .map(|(kind, _)| service_name(*kind))
            .collect::<Vec<_>>()
            .join(" or ")
    }

    /// Clear what the row's chips show (quality only while it is in Filters).
    fn clear_toolbar_filters(
        &mut self,
        quality_in_filters: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_stream_filters(window, cx);
        self.save_stream_settings(
            |s| {
                s.streams.account_only = false;
                if quality_in_filters {
                    s.streams.quality = Quality::All;
                }
            },
            cx,
        );
    }

    pub(super) fn quality_options(
        &self,
        facts: Option<&[ReleaseFacts]>,
    ) -> Vec<(Quality, SharedString)> {
        let mut filters = vec![(Quality::All, Quality::All.label().into())];
        for q in [Quality::Uhd, Quality::Hd, Quality::Sd, Quality::Other] {
            if facts.is_some_and(|facts| facts.iter().any(|f| Quality::of(f.tier()) == q)) {
                filters.push((q, q.label().into()));
            }
        }
        filters
    }

    /// The Filters popover, by weight: quality (only on narrow frames), the
    /// source, the two switches that decide what can play (account, packs),
    /// the name, size, then Picture, Sound and Language folded. Choices apply
    /// at once.
    fn filters_panel(
        &mut self,
        facts: Option<FilterFacts>,
        busy: bool,
        quality_here: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *theme::palette(cx);
        let prefs = self.stream_prefs(cx);
        let weak = cx.entity().downgrade();
        let FilterFacts {
            facts: all,
            languages,
            episode,
            in_account,
            quality,
        } = facts.unwrap_or_default();
        let count_of =
            |matches: &dyn Fn(&ReleaseFacts) -> bool| all.iter().filter(|f| matches(f)).count();
        let mut panel = FilterPanel::new("Filters");

        if quality_here && !quality.is_empty() {
            let mut section = FilterSection::new("Quality");
            for (q, label, count) in quality {
                let weak = weak.clone();
                section = section.child(
                    ChoiceChip::new(SharedString::from(format!("streams-quality-{q:?}")), label)
                        .count(count)
                        .selected(self.filter == q)
                        .on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.stream_page.limit = 0;
                                this.save_stream_settings(|s| s.streams.quality = q, cx)
                            });
                        }),
                );
            }
            panel = panel.section(section);
        }

        let active = *self.indexer.read(cx).value();
        let providers = [IndexerKind::Torrentio, IndexerKind::Peerflix];
        panel = panel.section({
            let weak = weak.clone();
            let refresh = weak.clone();
            FilterSection::new("Source")
                .child(
                    Segmented::new(
                        "streams-provider",
                        providers.map(|kind| (kind, SharedString::from(indexer_name(kind)))),
                        active,
                    )
                    .counts(providers.map(|kind| self.stream_page.counts.get(&kind).copied()))
                    .label("Source")
                    .on_change(move |kind, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.choose_indexer(*kind, cx));
                    }),
                )
                .child(
                    Button::icon_button("streams-refresh", IconName::Refresh, "Refresh streams")
                        .busy(busy)
                        .on_click(move |_, _, cx| {
                            let _ = refresh.update(cx, |this, cx| {
                                this.stream_page.account_key = None;
                                this.stream_page.count_target = None;
                                this.retry_streams(cx);
                            });
                        }),
                )
        });

        // What can play: the account filter and season packs.
        let mut switches: Vec<AnyElement> = Vec::new();
        if !self.stream_page.accounts.is_empty() {
            let known = self
                .stream_page
                .accounts
                .iter()
                .any(|(_, state)| matches!(state, AccountPresence::Known(_)));
            let checking = self
                .stream_page
                .accounts
                .iter()
                .any(|(_, state)| matches!(state, AccountPresence::Checking));
            let names = self.account_names();
            let note = if known {
                format!(
                    "{in_account} {} already in your account. Not a readiness check.",
                    plural(in_account, "release", "releases")
                )
            } else if checking {
                format!("Checking {names}\u{2026}")
            } else {
                "Couldn\u{2019}t check your debrid account".to_owned()
            };
            let weak = weak.clone();
            switches.push(filter_switch(
                Switch::new(
                    "streams-account-only",
                    format!("Only releases in {names}"),
                    prefs.account_only,
                )
                .disabled(!known && !prefs.account_only)
                .on_change(move |on, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.stream_page.limit = 0;
                        this.save_stream_settings(|s| s.streams.account_only = on, cx)
                    });
                }),
                note,
                &p,
            ));
        }
        if episode {
            let weak = weak.clone();
            switches.push(filter_switch(
                Switch::new("streams-hide-packs", "Hide season packs", prefs.hide_packs).on_change(
                    move |on, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.save_stream_settings(|s| s.streams.hide_packs = on, cx)
                        });
                    },
                ),
                "When a release of this episode alone exists".to_owned(),
                &p,
            ));
        }
        if !switches.is_empty() {
            panel = panel.section(FilterSection::new("Show").children(switches));
        }

        panel = panel.section(
            FilterSection::new("Name").hint("this visit").children(
                self.stream_page
                    .search
                    .clone()
                    .map(|search| div().w_full().child(search)),
            ),
        );

        let mut size = FilterSection::new("Size");
        for cap in SizeCap::ALL {
            let weak = weak.clone();
            size = size.child(
                ChoiceChip::new(
                    SharedString::from(format!("streams-size-{cap:?}")),
                    cap.label(),
                )
                .selected(prefs.size_cap == cap)
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.stream_page.limit = 0;
                        this.save_stream_settings(|s| s.streams.size_cap = cap, cx)
                    });
                }),
            );
        }
        panel = panel.section(size);

        fn facet_section<T: Facet>(
            title: &'static str,
            set: FacetSet<T>,
            count: impl Fn(T) -> usize,
            weak: &WeakEntity<Detail>,
            edit: fn(&mut crate::settings::StreamPreferences, T),
        ) -> FilterSection {
            let mut section = FilterSection::new(title);
            for facet in T::ALL.iter().copied() {
                let weak = weak.clone();
                section = section.child(
                    ChoiceChip::new(
                        SharedString::from(format!("streams-facet-{}", facet.key())),
                        facet.label(),
                    )
                    .multi()
                    .count(count(facet))
                    .selected(set.contains(facet))
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.stream_page.limit = 0;
                            this.save_stream_settings(|s| edit(&mut s.streams, facet), cx)
                        });
                    }),
                );
            }
            section
        }
        fn summary(labels: Vec<&str>) -> String {
            if labels.is_empty() {
                "Any".to_owned()
            } else {
                labels.join(", ")
            }
        }
        let fold = |key: &'static str, label: &'static str, picked: String, active: bool| {
            let weak = weak.clone();
            FilterFold::new(
                SharedString::from(format!("streams-fold-{key}")),
                label,
                picked,
            )
            .active(active)
            .open(self.stream_page.open_folds.contains(key))
            .on_toggle(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let open = &mut this.stream_page.open_folds;
                    if !open.remove(key) {
                        open.insert(key);
                    }
                    cx.notify();
                });
            })
        };

        let picked: Vec<&str> = prefs
            .codec
            .iter()
            .map(|f| f.label())
            .chain(prefs.range.iter().map(|f| f.label()))
            .collect();
        let picture = fold(
            FOLD_PICTURE,
            "Picture",
            summary(picked.clone()),
            !picked.is_empty(),
        )
        .child(facet_section(
            "Video codec",
            prefs.codec,
            |f| count_of(&|r| f.matches(r)),
            &weak,
            |s, f| s.codec = s.codec.toggled(f),
        ))
        .child(facet_section(
            "Dynamic range",
            prefs.range,
            |f| count_of(&|r| f.matches(r)),
            &weak,
            |s, f| s.range = s.range.toggled(f),
        ));
        let picked: Vec<&str> = prefs.audio.iter().map(|f| f.label()).collect();
        let sound = fold(
            FOLD_SOUND,
            "Sound",
            summary(picked.clone()),
            !picked.is_empty(),
        )
        .child(facet_section(
            "Audio",
            prefs.audio,
            |f| count_of(&|r| f.matches(r)),
            &weak,
            |s, f| s.audio = s.audio.toggled(f),
        ));

        let selected = self.stream_page.languages.clone();
        let language_summary = if selected.is_empty() {
            match languages.len() {
                0 => "None named".to_owned(),
                n => format!("Any \u{b7} {n} named"),
            }
        } else {
            selected.join(", ")
        };
        let shown = if self.stream_page.all_languages {
            usize::MAX
        } else {
            LANGUAGES_SHOWN
        };
        let (ranked, hidden) = language_order(
            &languages,
            |code| {
                all.iter()
                    .filter(|f| f.languages.iter().any(|l| l == code))
                    .count()
            },
            &selected,
            shown,
        );
        let mut language_chips = FilterSection::new("Named in the release");
        if ranked.is_empty() {
            language_chips = language_chips.child(
                div()
                    .text(TextRole::BodySm)
                    .text_color(p.ink_3)
                    .child("No release names a language"),
            );
        }
        for (code, count) in ranked {
            let weak = weak.clone();
            let on = selected.contains(&code);
            let toggle = code.clone();
            language_chips = language_chips.child(
                ChoiceChip::new(SharedString::from(format!("streams-language-{code}")), code)
                    .multi()
                    .count(count)
                    .selected(on)
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            let list = &mut this.stream_page.languages;
                            if let Some(at) = list.iter().position(|l| *l == toggle) {
                                list.remove(at);
                            } else {
                                list.push(toggle.clone());
                            }
                            this.stream_page.limit = 0;
                            cx.notify();
                        });
                    }),
            );
        }
        if hidden > 0 || self.stream_page.all_languages && languages.len() > LANGUAGES_SHOWN {
            let weak = weak.clone();
            let all_open = self.stream_page.all_languages;
            language_chips = language_chips.child(
                Button::new(
                    "streams-languages-all",
                    if all_open {
                        "Show fewer".to_owned()
                    } else {
                        format!("Show all {}", languages.len())
                    },
                )
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.stream_page.all_languages = !all_open;
                        cx.notify();
                    });
                }),
            );
        }
        let language = fold(
            FOLD_LANGUAGE,
            "Language",
            language_summary,
            !selected.is_empty(),
        )
        .child(language_chips);
        panel = panel.fold(picture).fold(sound).fold(language);

        let any = prefs.advanced_count() > 0
            || prefs.account_only
            || !self.stream_page.languages.is_empty()
            || !self.stream_page.query.is_empty()
            || (quality_here && self.filter != Quality::All);
        if any {
            panel = panel.on_reset(move |window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.clear_toolbar_filters(quality_here, window, cx)
                });
            });
        }
        panel
            .footer("Name and language are for this visit; everything else is remembered.")
            .into_any_element()
    }

    /// Warnings about the list (an incomplete account check, a remembered
    /// quality with no streams), above the cards; nothing when all is well.
    fn stream_notes(
        &self,
        prefs: &crate::settings::StreamPreferences,
        cx: &App,
    ) -> Option<AnyElement> {
        let p = *theme::palette(cx);
        let mut notes = Vec::new();
        if prefs.account_only
            && self
                .stream_page
                .accounts
                .iter()
                .any(|(_, state)| !matches!(state, AccountPresence::Known(_)))
        {
            notes.push("Account results are incomplete until every check finishes".to_owned());
        }
        if prefs.quality != self.filter {
            notes.push(format!(
                "No {} streams \u{b7} showing all",
                prefs.quality.label()
            ));
        }
        if notes.is_empty() {
            return None;
        }
        let mut line = Cluster::new(s::S12)
            .row_gap(s::S6)
            .align(Align::Center)
            .w_full()
            .pb(s::S8);
        for note in notes {
            line = line.child(
                div()
                    .text(TextRole::BodySm)
                    .text_color(p.warn)
                    .flex()
                    .items_center()
                    .gap(s::S4)
                    .child(Icon::new(IconName::Warning).size(s::S12).color(p.warn))
                    .child(note),
            );
        }
        Some(line.into_any_element())
    }

    /// Every stream hidden by filters: say what was found and offer the way out.
    fn filtered_empty(
        &mut self,
        total: usize,
        prefs: &crate::settings::StreamPreferences,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut hidden_by = Vec::new();
        if self.filter != Quality::All {
            hidden_by.push(self.filter.label().to_owned());
        }
        if prefs.account_only && !self.stream_page.accounts.is_empty() {
            hidden_by.push("in your account".to_owned());
        }
        hidden_by.extend(self.active_facets(cx).iter().map(ActiveFacet::label));
        let hint = format!(
            "{total} {} found, none matching {}.",
            plural(total, "stream was", "streams were"),
            hidden_by.join(", ")
        );
        let has_advanced = !self.active_facets(cx).is_empty();
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(s::S12)
            .py(s::S24)
            .rounded(radius::POSTER)
            .bg(theme::palette(cx).surface_1)
            .shadow(theme::lighting::rim(theme::palette(cx)))
            .child(
                StateView::new("streams-filter-empty", ViewState::Empty).empty(
                    IconName::Filters,
                    "No streams match these filters",
                    Some(hint.into()),
                ),
            )
            .child(
                Stack::horizontal(s::S8)
                    .when(has_advanced, |el| {
                        el.child(
                            Button::new("streams-empty-clear", "Clear filters").on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.clear_stream_filters(window, cx)
                                }),
                            ),
                        )
                    })
                    .child(
                        Button::new("streams-empty-all", format!("Show all {total}"))
                            .variant(if has_advanced {
                                ButtonVariant::Ghost
                            } else {
                                ButtonVariant::Secondary
                            })
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.show_all_streams(window, cx)
                                }),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The indexer answered with no streams: offer the other one.
    fn streams_nothing(&mut self, provider: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let other = other_indexer(*self.indexer.read(cx).value());
        let count = self.stream_page.counts.get(&other).copied();
        let what = match &self.episode {
            Some(episode) => episode_marker(episode),
            None => "this title".to_owned(),
        };
        let hint = match count {
            Some(0) => format!("{} has none either.", indexer_name(other)),
            Some(n) => format!("{} found {n}.", indexer_name(other)),
            None => format!("{} may have some.", indexer_name(other)),
        };
        let mut view = div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(s::S12)
            .py(s::S24)
            .child(StateView::new("streams", ViewState::Empty).empty(
                IconName::Search,
                format!("{provider} has no streams for {what}"),
                Some(hint.into()),
            ));
        if count != Some(0) {
            let label = match count {
                Some(n) => format!("Search {} \u{b7} {n}", indexer_name(other)),
                None => format!("Search {}", indexer_name(other)),
            };
            view = view.child(
                Button::new("streams-other-provider", label)
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_indexer(other, cx))),
            );
        }
        view.into_any_element()
    }

    /// The indexer failed: the reason, Retry, and the other indexer.
    fn streams_failure(
        &mut self,
        provider: &'static str,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let other = other_indexer(*self.indexer.read(cx).value());
        let weak = cx.entity().downgrade();
        let mut view = StateView::new("streams", ViewState::Error)
            .message(format!("Couldn\u{2019}t load streams from {provider}"))
            .on_retry(move |_, cx| {
                let _ = weak.update(cx, |s, cx| s.retry_streams(cx));
            });
        if let Some(error) = error {
            view = view.hint(error);
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(s::S8)
            .py(s::S24)
            .child(view)
            .child(
                Button::new("streams-try-other", format!("Try {}", indexer_name(other)))
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_indexer(other, cx))),
            )
            .into_any_element()
    }

    /// Group headings, cards and "Show more", as direct children of the
    /// scroll area (so keyboard moves can scroll a card into view).
    #[allow(clippy::too_many_arguments)]
    fn stream_cards(
        &mut self,
        sources: &crate::metadata_bridge::SourceSet,
        list: &StreamList,
        provider: &'static str,
        compact: bool,
        short: bool,
        items: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let p = *theme::palette(cx);
        while self.stream_focus.len() < sources.candidates.len() {
            self.stream_focus.push(cx.focus_handle());
        }
        let generation = self.coordinator.read(cx).sources.generation();
        // Short windows keep the headings tight, so more cards show.
        let (head_top, head_bottom) = if short {
            (s::S4, s::S4)
        } else {
            (s::S12, s::S8)
        };
        let heading = |title: &str, accent: bool, note: Option<String>| {
            Cluster::new(s::S8)
                .align(Align::Center)
                .w_full()
                .pt(head_top)
                .pb(head_bottom)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s::S4)
                        .text(TextRole::Overline)
                        .text_color(if accent { p.accent_text } else { p.ink_3 })
                        .when(accent, |el| {
                            el.child(
                                Icon::new(IconName::Sparkle)
                                    .size(s::S12)
                                    .filled(true)
                                    .color(p.accent_text),
                            )
                        })
                        .child(crate::ui::theme::typography::caps(title)),
                )
                .children(
                    note.map(|note| div().text(TextRole::BodySm).text_color(p.ink_3).child(note)),
                )
                .into_any_element()
        };
        let limit = match self.stream_page.limit {
            0 => self.stream_page.fit,
            limit => limit,
        };
        let shown: Vec<usize> = list.visible.iter().copied().take(limit.max(1)).collect();
        self.stream_page.shown = shown.len();
        let marks: Vec<Option<&'static str>> = shown
            .iter()
            .map(|i| {
                self.ranking
                    .as_ref()
                    .and_then(|ranking| ranking.mark(generation, sources, *i))
            })
            .collect();
        let ranked = self.ranking.is_some();
        let mut rest_heading_done = false;
        let mut list_children: Vec<AnyElement> = Vec::new();
        let push_card = |this: &mut Self,
                         children: &mut Vec<AnyElement>,
                         items_len: usize,
                         i: usize,
                         mark: Option<&'static str>,
                         cx: &mut Context<Self>| {
            this.stream_page
                .card_items
                .insert(i, items_len + children.len());
            children.push(
                div()
                    .w_full()
                    .pb(CARD_GAP)
                    .child(this.stream_card(
                        i,
                        &sources.candidates[i],
                        list,
                        provider,
                        mark,
                        compact,
                        cx,
                    ))
                    .into_any_element(),
            );
        };
        if ranked {
            let label = self.ranking.as_ref().map(|r| r.label().to_owned());
            list_children.push(heading(
                "Closest matches",
                false,
                label.map(|l| format!("Closest to what you watched \u{b7} {l}")),
            ));
        } else if let Some(suggestion) = list.suggestion {
            list_children.push(heading(
                "Suggested",
                true,
                Some(self.suggestion_reason(&suggestion, list, cx)),
            ));
        }
        for (n, i) in shown.iter().copied().enumerate() {
            let mark = marks[n];
            let needs_rest_heading = !rest_heading_done
                && n > 0
                && ((ranked && mark.is_none()) || (!ranked && list.suggestion.is_some()));
            if needs_rest_heading {
                rest_heading_done = true;
                let note = if ranked {
                    "Ordered by closeness".to_owned()
                } else {
                    // The pin shows only under Suggested sort.
                    format!("{} \u{b7} by suggestion", list.visible.len() - 1)
                };
                list_children.push(heading(
                    if ranked {
                        "Other streams"
                    } else {
                        "All streams"
                    },
                    false,
                    Some(note),
                ));
            }
            push_card(self, &mut list_children, items.len(), i, mark, cx);
        }
        let remaining = list.visible.len().saturating_sub(shown.len());
        if remaining > 0 {
            list_children.push(
                div()
                    .w_full()
                    .pt(s::S4)
                    .flex()
                    .justify_center()
                    .child(
                        Button::new(
                            "streams-show-more",
                            format!("Show {} more", remaining.min(CARDS_PAGE)),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.stream_page.limit = this.stream_page.shown + CARDS_PAGE;
                            cx.notify();
                        })),
                    )
                    .into_any_element(),
            );
        }
        if sources.omitted > 0 {
            list_children.push(
                div()
                    .px(s::S12)
                    .pt(s::S8)
                    .text(TextRole::BodySm)
                    .text_color(p.ink_3)
                    .child(format!(
                        "{} more streams hidden by the provider\u{2019}s limit",
                        sources.omitted
                    ))
                    .into_any_element(),
            );
        }
        items.extend(list_children);
    }

    /// "In your AllDebrid · 4K Dolby Vision · healthy".
    pub(super) fn suggestion_reason(
        &self,
        suggestion: &Suggestion,
        list: &StreamList,
        cx: &App,
    ) -> String {
        let facts = &list.facts[suggestion.index];
        let mut parts = Vec::new();
        if suggestion.in_account
            && let Some(hash) = self.candidate_hash(suggestion.index, cx)
            && let Some((kind, _)) = self
                .stream_page
                .accounts
                .iter()
                .find(|(_, state)| state.contains(&hash))
        {
            parts.push(format!("In your {}", service_name(*kind)));
        }
        let quality: Vec<&str> = facts
            .resolution_label()
            .into_iter()
            .chain(facts.range_names().first().copied())
            .collect();
        if !quality.is_empty() {
            parts.push(quality.join(" "));
        }
        if let Some(source) = facts.source_label() {
            parts.push(source.to_owned());
        }
        if suggestion.healthy {
            parts.push("healthy".to_owned());
        }
        parts.join(" \u{b7} ")
    }
}

/// Cards that fit a list `height` tall. `bottoms` are the drawn cards'
/// bottoms from the top of the list content, in order; past the last one,
/// more cards are counted at `pitch`. `clearance` (under the dock, notes
/// after the list) always stays free; `show_more` too unless everything fits.
/// At least one card always shows.
pub(super) fn cards_that_fit(
    bottoms: &[Pixels],
    pitch: Pixels,
    height: Pixels,
    show_more: Pixels,
    clearance: Pixels,
    total: usize,
) -> usize {
    let count = |room: Pixels| {
        let drawn = bottoms.iter().take_while(|b| **b <= room).count();
        let extra = match bottoms.last() {
            Some(last) if drawn == bottoms.len() && pitch > Pixels::ZERO => {
                ((room - *last) / pitch).floor().max(0.) as usize
            }
            None if pitch > Pixels::ZERO => (room / pitch).floor().max(0.) as usize,
            _ => 0,
        };
        drawn + extra
    };
    if count(height - clearance) >= total {
        return total;
    }
    count(height - clearance - show_more).clamp(1, total.max(1))
}

/// Filter folds that can be open.
const FOLD_PICTURE: &str = "picture";
const FOLD_SOUND: &str = "sound";
const FOLD_LANGUAGE: &str = "language";
/// Language chips shown before "Show all".
const LANGUAGES_SHOWN: usize = 6;

/// Rows of one quality, counting every other filter.
fn quality_count(list: &StreamList, q: Quality) -> usize {
    match q.tier() {
        None => list.unfiltered_tier,
        Some(t) => list.tier_counts.get(&t).copied().unwrap_or(0),
    }
}

/// Languages by how many releases name them (most first, then by name),
/// trimmed to the first `shown` plus any selected beyond them; also returns
/// how many were trimmed.
pub(super) fn language_order(
    languages: &[String],
    count: impl Fn(&str) -> usize,
    selected: &[String],
    shown: usize,
) -> (Vec<(String, usize)>, usize) {
    let mut ranked: Vec<(String, usize)> = languages
        .iter()
        .map(|code| (code.clone(), count(code)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let all = ranked.len();
    let kept: Vec<(String, usize)> = ranked
        .into_iter()
        .enumerate()
        .filter(|(i, (code, _))| *i < shown || selected.contains(code))
        .map(|(_, row)| row)
        .collect();
    let hidden = all - kept.len();
    (kept, hidden)
}

pub(super) fn other_indexer(kind: IndexerKind) -> IndexerKind {
    match kind {
        IndexerKind::Torrentio => IndexerKind::Peerflix,
        IndexerKind::Peerflix => IndexerKind::Torrentio,
    }
}

pub(super) fn plural(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 { one } else { many }
}

#[cfg(test)]
mod fit_tests {
    use super::cards_that_fit;
    use gpui::px;

    #[test]
    fn counts_drawn_cards_then_extrapolates_by_pitch() {
        // A 40 px heading, then 66 px cards.
        let bottoms = [px(106.), px(172.), px(238.)];
        // 600 tall, 40 for Show more, 24 under the list: 536 of room.
        // 238 + 4 * 66 = 502 <= 536 < 568.
        assert_eq!(
            cards_that_fit(&bottoms, px(66.), px(600.), px(40.), px(24.), 50),
            7
        );
        // Fewer drawn cards than fit: the measured ones, nothing extrapolated
        // past the first that overflows.
        assert_eq!(
            cards_that_fit(&bottoms, px(66.), px(200.), px(40.), px(24.), 50),
            1
        );
    }

    #[test]
    fn everything_shows_without_show_more_when_it_all_fits() {
        let bottoms = [px(66.), px(132.), px(198.)];
        // 3 cards fit in 230 - 24 but not with Show more's 40 on top.
        assert_eq!(
            cards_that_fit(&bottoms, px(66.), px(230.), px(40.), px(24.), 3),
            3
        );
        assert_eq!(
            cards_that_fit(&bottoms, px(66.), px(230.), px(40.), px(24.), 4),
            2
        );
    }

    #[test]
    fn at_least_one_card_and_never_more_than_exist() {
        assert_eq!(
            cards_that_fit(&[], px(66.), px(10.), px(40.), px(24.), 9),
            1
        );
        assert_eq!(
            cards_that_fit(&[], px(66.), px(2000.), px(40.), px(24.), 9),
            9
        );
        assert_eq!(
            cards_that_fit(&[], px(66.), px(2000.), px(40.), px(24.), 0),
            0
        );
    }
}

#[cfg(test)]
mod filter_tests {
    use super::language_order;
    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }
    fn count(code: &str) -> usize {
        match code {
            "en" => 41,
            "ru" => 12,
            "fr" | "de" => 5,
            _ => 1,
        }
    }

    #[test]
    fn languages_rank_by_count_then_name_and_trim() {
        let all = codes(&["sv", "fr", "en", "de", "ru", "it"]);
        let (shown, hidden) = language_order(&all, count, &[], 3);
        let names: Vec<_> = shown.iter().map(|(c, n)| (c.as_str(), *n)).collect();
        assert_eq!(names, [("en", 41), ("ru", 12), ("de", 5)]);
        assert_eq!(hidden, 3);
    }

    #[test]
    fn a_selected_language_is_never_hidden() {
        let all = codes(&["sv", "fr", "en", "de", "ru", "it"]);
        let (shown, hidden) = language_order(&all, count, &codes(&["sv"]), 2);
        let names: Vec<_> = shown.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(names, ["en", "ru", "sv"]);
        assert_eq!(hidden, 3);
        let (shown, hidden) = language_order(&all, count, &[], usize::MAX);
        assert_eq!((shown.len(), hidden), (6, 0));
    }
}

#[cfg(test)]
mod account_presence_tests {
    use super::{AccountPresence, HashSet, InfoHash, Presence, presence_of};
    use kinema_core::sources::DebridKind;
    #[test]
    fn unknown_is_never_absence_and_hashes_match_canonically()
    -> Result<(), Box<dyn std::error::Error>> {
        let upper = InfoHash::new("ABCDEF0123456789ABCDEF0123456789ABCDEF01")?;
        let lower = InfoHash::new("abcdef0123456789abcdef0123456789abcdef01")?;
        let present = AccountPresence::Known(HashSet::from([lower]));
        assert!(present.contains(&upper));
        let absent = AccountPresence::Known(HashSet::new());
        assert!(!absent.contains(&upper));
        assert!(!AccountPresence::Unknown.contains(&upper));
        assert!(!AccountPresence::Checking.contains(&upper));
        Ok(())
    }
    #[test]
    fn presence_needs_every_answer_for_absence() -> Result<(), Box<dyn std::error::Error>> {
        let hash = InfoHash::new("a".repeat(40))?;
        let held = || {
            AccountPresence::Known(HashSet::from([
                InfoHash::new("a".repeat(40)).unwrap_or_else(|e| panic!("{e}"))
            ]))
        };
        let none = || AccountPresence::Known(HashSet::new());
        let rd = DebridKind::RealDebrid;
        let ad = DebridKind::AllDebrid;
        assert_eq!(
            presence_of(&[(rd, none()), (ad, held())], &hash),
            Presence::In
        );
        assert_eq!(
            presence_of(&[(rd, AccountPresence::Checking), (ad, held())], &hash),
            Presence::In
        );
        assert_eq!(
            presence_of(&[(rd, none()), (ad, none())], &hash),
            Presence::NotIn
        );
        assert_eq!(
            presence_of(&[(rd, none()), (ad, AccountPresence::Unknown)], &hash),
            Presence::Unknown
        );
        assert_eq!(
            presence_of(&[(rd, AccountPresence::Checking)], &hash),
            Presence::Unknown
        );
        Ok(())
    }
}
