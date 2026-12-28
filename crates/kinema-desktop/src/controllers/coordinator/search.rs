//! Browse search across both kinds. A non-empty Browse query runs one
//! request per kind in parallel on the catalog worker's per-kind search slots
//! (Cinemeta) or per-kind TMDB search slots. Each [`SearchGroup`] owns its own
//! `Resource`, generation space, pages and failure, so a late, failed or empty
//! answer for one kind never touches the other.
//!
//! `AppCoordinator::titles` stays the flat projection (Movies, then Series) so
//! personal state and card enrichment work unchanged. Both kinds are always
//! searched; the Browse kind control only chooses which groups are shown, so
//! switching it is instant and never re-runs a search.
use super::{AppCoordinator, BrowseTitle, merge_page};
use crate::{
    app_state::{Resource, Stage},
    catalog_worker::{self, MetadataAction, MetadataEvent, MetadataRequest, MetadataSnapshot},
    catalog_worker::{Mode, Outcome, Request, Submit},
    tmdb::{TmdbData, TmdbQuery},
};
use kinema_core::{
    MediaKind,
    catalog::SearchQuery,
    library::LibraryKind,
    provider::ProviderId,
    search_groups::{GROUP_ORDER, GroupStatus, group_index},
};

/// The request a group is waiting on, for cancellation and reply routing.
#[derive(Clone, Debug, PartialEq)]
enum Inflight {
    Cinemeta,
    Tmdb(TmdbQuery),
}

/// One kind's search results and request state.
#[derive(Debug)]
pub(crate) struct SearchGroup {
    pub(crate) kind: MediaKind,
    pub(crate) resource: Resource<Vec<BrowseTitle>>,
    pub(crate) titles: Vec<BrowseTitle>,
    /// 1-based provider page of the latest request; 0 before the first.
    page: u32,
    page_start: usize,
    exhausted: bool,
    inflight: Option<Inflight>,
}

impl SearchGroup {
    fn new(kind: MediaKind, base: u64) -> Self {
        Self {
            kind,
            resource: Resource::with_base(base),
            titles: Vec::new(),
            page: 0,
            page_start: 0,
            exhausted: true,
            inflight: None,
        }
    }

    pub(crate) fn status(&self) -> GroupStatus {
        GroupStatus {
            loading: self.resource.busy(),
            failed: self.resource.error().is_some(),
            count: self.titles.len(),
            has_more: !self.exhausted,
        }
    }

    /// Starts the request for `page` and returns its generation. A first page
    /// replaces this group's titles when it lands; a later page appends.
    fn begin(&mut self, page: u32) -> u64 {
        self.page = page.max(1);
        self.page_start = if self.page == 1 { 0 } else { self.titles.len() };
        self.resource.begin(false)
    }

    /// Merges a worker stage. Titles of the other kind are dropped: a group
    /// only ever holds its own kind. False when the stage is stale.
    fn apply(&mut self, generation: u64, stage: Stage<Vec<BrowseTitle>>, last_page: bool) -> bool {
        let kind = self.kind;
        let stage = match stage {
            Stage::CacheHit {
                value,
                fetched_at,
                remote_follows,
            } => Stage::CacheHit {
                value: value.into_iter().filter(|t| t.kind() == kind).collect(),
                fetched_at,
                remote_follows,
            },
            Stage::Fetched { value, fetched_at } => Stage::Fetched {
                value: value.into_iter().filter(|t| t.kind() == kind).collect(),
                fetched_at,
            },
            failed @ Stage::Failed(_) => failed,
        };
        let current = generation == self.resource.generation() && self.resource.busy();
        match merge_page(
            &mut self.resource,
            &mut self.titles,
            self.page_start,
            generation,
            stage,
        ) {
            Some(exhausted) => {
                self.exhausted = exhausted || last_page;
                if !self.resource.busy() {
                    self.inflight = None;
                }
                true
            }
            None => {
                // A current failure is applied (it settles the group).
                if current && !self.resource.busy() {
                    self.inflight = None;
                }
                current
            }
        }
    }
}

/// Both groups, in [`GROUP_ORDER`], and the search they belong to.
#[derive(Debug)]
pub(crate) struct SearchGroups {
    groups: [SearchGroup; 2],
    /// Query and provider the groups answer; `None` when no search is shown.
    subject: Option<(String, ProviderId)>,
}

impl Default for SearchGroups {
    fn default() -> Self {
        Self {
            groups: GROUP_ORDER.map(|kind| SearchGroup::new(kind, 0)),
            subject: None,
        }
    }
}

impl SearchGroups {
    pub(crate) fn group(&self, kind: MediaKind) -> &SearchGroup {
        &self.groups[group_index(kind)]
    }
    pub(crate) fn statuses(&self) -> [GroupStatus; 2] {
        [self.groups[0].status(), self.groups[1].status()]
    }
    /// First failure message among the groups `kind` shows, for the collapsed
    /// "unavailable" state.
    pub(crate) fn error(&self, kind: LibraryKind) -> Option<&str> {
        self.groups
            .iter()
            .filter(|g| kind.accepts(g.kind))
            .find_map(|g| g.resource.error())
    }
    fn matches(&self, query: &str, provider: ProviderId) -> bool {
        self.subject
            .as_ref()
            .is_some_and(|(q, p)| q == query && *p == provider)
    }
    /// Forget the subject so the next load starts a fresh search.
    pub(super) fn forget(&mut self) {
        self.subject = None;
    }
    fn owns(&self, action: &MetadataAction) -> bool {
        self.groups.iter().any(|g| match (&g.inflight, action) {
            (Some(Inflight::Tmdb(query)), MetadataAction::Tmdb(asked)) => query == asked,
            _ => false,
        })
    }
    pub(super) fn titles_mut(&mut self) -> impl Iterator<Item = &mut BrowseTitle> {
        self.groups.iter_mut().flat_map(|g| g.titles.iter_mut())
    }
    fn projection(&self) -> Vec<BrowseTitle> {
        self.groups
            .iter()
            .flat_map(|g| g.titles.iter().cloned())
            .collect()
    }
}

impl AppCoordinator {
    /// Browse shows grouped search results (both kinds) for a non-empty query.
    pub(crate) fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }
    /// True when `query` is already the shown search for the current provider.
    pub(super) fn search_is_current(&self, query: &str) -> bool {
        self.search.matches(query, self.provider())
    }
    /// Starts (or refreshes) both groups for `self.query`. A new query or
    /// provider gets new generation spaces; a refresh keeps titles visible.
    pub(super) fn start_search(&mut self, refresh: bool) {
        self.cancel_search_groups();
        let subject = (self.query.clone(), self.provider());
        if self.search.subject.as_ref() != Some(&subject) {
            for (index, kind) in GROUP_ORDER.into_iter().enumerate() {
                self.generation += 1;
                self.search.groups[index] = SearchGroup::new(kind, self.generation * 1_000_000);
            }
            self.search.subject = Some(subject);
        }
        for index in 0..GROUP_ORDER.len() {
            self.submit_search_page(index, 1, refresh);
        }
        self.sync_search_titles();
    }
    fn submit_search_page(&mut self, index: usize, page: u32, refresh: bool) {
        let provider = self.provider();
        let text = self.query.clone();
        let group = &mut self.search.groups[index];
        let kind = group.kind;
        let generation = group.begin(page);
        let mode = if refresh { Mode::Refresh } else { Mode::Load };
        let result = (|| {
            let worker = self.worker.as_ref().map_err(Clone::clone)?;
            let query = SearchQuery::new(kind, &text).map_err(|e| e.to_string())?;
            let (submitted, inflight) = if provider == ProviderId::Tmdb {
                let query = TmdbQuery::Search {
                    query,
                    page: group.page,
                };
                let submitted = worker.submit_metadata(MetadataRequest {
                    generation,
                    action: MetadataAction::Tmdb(query.clone()),
                    mode,
                });
                (submitted, Inflight::Tmdb(query))
            } else {
                let submitted = worker.submit(Request {
                    generation,
                    query,
                    mode,
                });
                (submitted, Inflight::Cinemeta)
            };
            if submitted == Submit::Closed {
                return Err("Catalog worker stopped".to_owned());
            }
            group.inflight = Some(inflight);
            Ok(())
        })();
        if let Err(error) = result {
            group.apply(generation, Stage::Failed(error), true);
        }
    }
    /// Loads the next page of one group on request (TMDB only; Cinemeta search
    /// has a single page).
    pub(crate) fn more_search_results(&mut self, kind: MediaKind, cx: &mut gpui::Context<Self>) {
        let index = group_index(kind);
        let status = self.search.groups[index].status();
        if !self.searching() || !status.has_more || status.loading || status.failed {
            return;
        }
        let page = self.search.groups[index].page + 1;
        self.submit_search_page(index, page, false);
        cx.notify();
    }
    /// Retries one group, or every failed group when `kind` is `None`. A failed
    /// further page retries that page; a group with no titles retries page 1.
    pub(crate) fn retry_search(&mut self, kind: Option<MediaKind>, cx: &mut gpui::Context<Self>) {
        if !self.searching() {
            return;
        }
        if self.search.subject.is_none() {
            self.start_search(true);
            cx.notify();
            return;
        }
        for (index, group_kind) in GROUP_ORDER.into_iter().enumerate() {
            let group = &self.search.groups[index];
            let status = group.status();
            if kind.is_some_and(|k| k != group_kind) || status.loading {
                continue;
            }
            if kind.is_some() || status.failed {
                let page = if status.count == 0 { 1 } else { group.page };
                self.submit_search_page(index, page, true);
            }
        }
        cx.notify();
    }
    pub(super) fn cancel_search_groups(&mut self) {
        for group in &mut self.search.groups {
            let Some(inflight) = group.inflight.take() else {
                continue;
            };
            if let Ok(worker) = &self.worker {
                let generation = group.resource.generation();
                match inflight {
                    Inflight::Cinemeta => worker.cancel_search(group.kind, generation),
                    Inflight::Tmdb(query) => {
                        worker.cancel_metadata(&MetadataAction::Tmdb(query), generation)
                    }
                }
            }
            group.resource.cancel();
        }
    }
    /// Leaves search: cancels both groups and forgets their results.
    pub(super) fn clear_search(&mut self) {
        self.cancel_search_groups();
        self.search = SearchGroups::default();
    }
    /// Routes a Cinemeta search reply to its kind's group.
    pub(super) fn apply_search_event(&mut self, event: catalog_worker::Event) -> bool {
        let stage = match event.outcome {
            Outcome::CacheHit {
                snapshot,
                remote_follows,
            } => Stage::CacheHit {
                value: snapshot
                    .titles
                    .into_iter()
                    .map(BrowseTitle::Cinemeta)
                    .collect(),
                fetched_at: snapshot.fetched_at,
                remote_follows,
            },
            Outcome::Fetched(snapshot) => Stage::Fetched {
                value: snapshot
                    .titles
                    .into_iter()
                    .map(BrowseTitle::Cinemeta)
                    .collect(),
                fetched_at: snapshot.fetched_at,
            },
            Outcome::Failed(error) => Stage::Failed(error),
            Outcome::CacheMiss => return false,
        };
        let searching = self.searching();
        let group = &mut self.search.groups[group_index(event.kind)];
        if !searching || group.inflight != Some(Inflight::Cinemeta) {
            tracing::debug!(generation = event.generation, kind = ?event.kind, outcome = "rejected_stale", "UI search result has no matching search group");
            return false;
        }
        // Cinemeta search has one page: every answer is the last page.
        let applied = group.apply(event.generation, stage, true);
        if applied {
            self.sync_search_titles();
        }
        applied
    }
    /// True when a TMDB reply answers one of the groups' requests.
    pub(super) fn owns_search_action(&self, action: &MetadataAction) -> bool {
        self.searching() && self.search.owns(action)
    }
    pub(super) fn apply_search_metadata(&mut self, event: MetadataEvent) -> bool {
        let MetadataAction::Tmdb(TmdbQuery::Search { query, .. }) = &event.action else {
            return false;
        };
        let index = group_index(query.kind());
        let mut last_page = false;
        let stage = match event.result {
            Ok(MetadataSnapshot::Tmdb(snapshot)) => match snapshot.data {
                TmdbData::Page(page) => {
                    last_page = page.page >= page.total_pages;
                    let value = page.titles.into_iter().map(BrowseTitle::Tmdb).collect();
                    if event.saved {
                        Stage::CacheHit {
                            value,
                            fetched_at: snapshot.fetched_at,
                            remote_follows: event.refreshing,
                        }
                    } else {
                        Stage::Fetched {
                            value,
                            fetched_at: snapshot.fetched_at,
                        }
                    }
                }
                _ => return false,
            },
            Ok(_) => return false,
            Err(error) => Stage::Failed(error),
        };
        let applied = self.search.groups[index].apply(event.generation, stage, last_page);
        if applied {
            self.sync_search_titles();
        }
        applied
    }
    /// Fails every in-flight group (the worker stopped).
    pub(super) fn fail_search(&mut self, message: &str) -> bool {
        let mut changed = false;
        for group in &mut self.search.groups {
            let generation = group.resource.generation();
            changed |= group.apply(generation, Stage::Failed(message.to_owned()), true);
        }
        changed
    }
    /// Rebuilds the flat projection; page values replaced cards, so the
    /// visible set is enriched again.
    fn sync_search_titles(&mut self) {
        self.titles = self.search.projection();
        self.card_done = None;
    }
    /// Offline fixture: both groups answer at once from the in-memory titles.
    #[cfg(feature = "ui-probe")]
    pub(super) fn fixture_search(&mut self, source: &[BrowseTitle], failure: Option<&str>) {
        let needle = self.query.trim().to_lowercase();
        self.search.subject = Some((self.query.clone(), self.provider()));
        for (index, kind) in GROUP_ORDER.into_iter().enumerate() {
            self.generation += 1;
            let mut group = SearchGroup::new(kind, self.generation * 1_000_000);
            let generation = group.begin(1);
            let stage = match failure {
                Some(error) => Stage::Failed(error.to_owned()),
                None => Stage::Fetched {
                    value: source
                        .iter()
                        .filter(|t| t.kind() == kind && t.name().to_lowercase().contains(&needle))
                        .cloned()
                        .collect(),
                    fetched_at: 0,
                },
            };
            group.apply(generation, stage, true);
            self.search.groups[index] = group;
        }
        self.sync_search_titles();
    }
    /// Offline fixture: put one group back into its loading state.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn fixture_search_pending(&mut self, kind: MediaKind) {
        let group = &mut self.search.groups[group_index(kind)];
        group.titles.clear();
        group.begin(1);
        self.sync_search_titles();
    }
    /// Offline fixture: fail one group as a service error would.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn fixture_search_failed(&mut self, kind: MediaKind, message: &str) {
        let group = &mut self.search.groups[group_index(kind)];
        group.titles.clear();
        let generation = group.begin(1);
        group.apply(generation, Stage::Failed(message.to_owned()), true);
        self.sync_search_titles();
    }
}

#[cfg(test)]
mod tests {
    use super::{Inflight, SearchGroup, SearchGroups};
    use crate::{app_state::Stage, controllers::coordinator::BrowseTitle};
    use kinema_core::{
        MediaKind,
        catalog::{CatalogTitle, ImdbId},
        library::LibraryKind,
        search_groups::{GroupFooter, GroupView, SearchView, search_view},
    };

    fn title(id: &str, kind: MediaKind, name: &str) -> BrowseTitle {
        let id = ImdbId::new(id).unwrap_or_else(|e| panic!("fixture id: {e}"));
        BrowseTitle::Cinemeta(
            CatalogTitle::new(id, kind, name, None).unwrap_or_else(|e| panic!("fixture: {e}")),
        )
    }
    fn fetched(value: Vec<BrowseTitle>) -> Stage<Vec<BrowseTitle>> {
        Stage::Fetched {
            value,
            fetched_at: 1,
        }
    }
    fn keys(group: &SearchGroup) -> Vec<String> {
        group.titles.iter().map(BrowseTitle::key).collect()
    }

    #[test]
    fn stale_generations_are_rejected_per_group() {
        let mut group = SearchGroup::new(MediaKind::Movie, 1_000_000);
        let old = group.begin(1);
        let new = group.begin(1);
        assert!(!group.apply(
            old,
            fetched(vec![title("tt0000001", MediaKind::Movie, "Old")]),
            true
        ));
        assert!(group.titles.is_empty() && group.resource.busy());
        assert!(!group.apply(old, Stage::Failed("late".into()), true));
        assert!(group.resource.error().is_none());
        assert!(group.apply(
            new,
            fetched(vec![title("tt0000002", MediaKind::Movie, "New")]),
            true
        ));
        assert_eq!(keys(&group), ["Movie:tt0000002"]);
        // A settled generation accepts nothing more.
        assert!(!group.apply(new, Stage::Failed("again".into()), true));
        // Generation spaces of the two groups are disjoint: one group's
        // generation is never current in the other.
        let mut series = SearchGroup::new(MediaKind::Series, 2_000_000);
        series.begin(1);
        assert!(!series.apply(new, fetched(Vec::new()), true));
    }

    #[test]
    fn a_group_keeps_only_its_kind_and_pages_append_without_duplicates() {
        let mut group = SearchGroup::new(MediaKind::Series, 1_000_000);
        let first = group.begin(1);
        assert!(group.apply(
            first,
            fetched(vec![
                title("tt0000001", MediaKind::Series, "A"),
                title("tt0000002", MediaKind::Movie, "Wrong kind"),
                title("tt0000003", MediaKind::Series, "B"),
            ]),
            false,
        ));
        assert_eq!(keys(&group), ["Series:tt0000001", "Series:tt0000003"]);
        assert!(group.status().has_more);
        let second = group.begin(2);
        assert!(group.apply(
            second,
            fetched(vec![
                title("tt0000003", MediaKind::Series, "B again"),
                title("tt0000004", MediaKind::Series, "C"),
            ]),
            true,
        ));
        assert_eq!(
            keys(&group),
            ["Series:tt0000001", "Series:tt0000003", "Series:tt0000004"]
        );
        assert!(!group.status().has_more, "the last page ends paging");
    }

    #[test]
    fn a_failed_page_keeps_loaded_titles_and_is_not_empty() {
        let mut group = SearchGroup::new(MediaKind::Movie, 1_000_000);
        let first = group.begin(1);
        group.apply(
            first,
            fetched(vec![title("tt0000001", MediaKind::Movie, "A")]),
            false,
        );
        let second = group.begin(2);
        assert!(group.apply(second, Stage::Failed("offline".into()), true));
        assert_eq!(keys(&group), ["Movie:tt0000001"]);
        let status = group.status();
        assert!(status.failed && !status.loading);

        let mut failed = SearchGroup::new(MediaKind::Series, 2_000_000);
        let generation = failed.begin(1);
        failed.apply(generation, Stage::Failed("offline".into()), true);
        assert_eq!(
            search_view([status, failed.status()], LibraryKind::All),
            SearchView::Groups([
                Some(GroupView::Results {
                    footer: GroupFooter::Failed
                }),
                Some(GroupView::Failed)
            ])
        );
    }

    #[test]
    fn groups_project_movies_then_series_and_route_only_their_requests() {
        let mut groups = SearchGroups::default();
        let movies = groups.groups[0].begin(1);
        let series = groups.groups[1].begin(1);
        // Replies can arrive in any order; the projection order is fixed.
        groups.groups[1].apply(
            series,
            fetched(vec![title("tt0000002", MediaKind::Series, "S")]),
            true,
        );
        groups.groups[0].apply(
            movies,
            fetched(vec![title("tt0000001", MediaKind::Movie, "M")]),
            true,
        );
        let projection: Vec<_> = groups.projection().iter().map(BrowseTitle::key).collect();
        assert_eq!(projection, ["Movie:tt0000001", "Series:tt0000002"]);
        assert!(groups.groups.iter().all(|g| g.inflight.is_none()));

        use crate::{catalog_worker::MetadataAction, tmdb::TmdbQuery};
        use kinema_core::catalog::SearchQuery;
        let query = |kind, page| TmdbQuery::Search {
            query: SearchQuery::new(kind, "dune").unwrap_or_else(|e| panic!("query: {e}")),
            page,
        };
        groups.groups[1].inflight = Some(Inflight::Tmdb(query(MediaKind::Series, 2)));
        assert!(groups.owns(&MetadataAction::Tmdb(query(MediaKind::Series, 2))));
        assert!(!groups.owns(&MetadataAction::Tmdb(query(MediaKind::Series, 1))));
        assert!(!groups.owns(&MetadataAction::Tmdb(query(MediaKind::Movie, 2))));
    }
}

// ── coordinator routing: kind switches, leaving search and late replies ──
#[cfg(all(test, feature = "ui-probe-test"))]
mod coordinator_tests {
    use super::AppCoordinator;
    use crate::{
        catalog::CachedTmdb,
        catalog_worker::{MetadataAction, MetadataEvent, MetadataSnapshot},
        controllers::coordinator::BrowseTitle,
        tmdb::{TmdbData, TmdbPage, TmdbQuery},
    };
    use gpui::{AppContext, TestAppContext};
    use kinema_core::{
        MediaKind,
        catalog::{CatalogTitle, ImdbId, SearchQuery},
        library::LibraryKind,
    };

    fn title(n: u32, kind: MediaKind, name: &str) -> BrowseTitle {
        let id = ImdbId::new(format!("tt{n:07}")).unwrap_or_else(|e| panic!("id: {e}"));
        BrowseTitle::Cinemeta(
            CatalogTitle::new(id, kind, name, None).unwrap_or_else(|e| panic!("title: {e}")),
        )
    }
    fn keys(c: &AppCoordinator, kind: MediaKind) -> Vec<String> {
        c.search
            .group(kind)
            .titles
            .iter()
            .map(BrowseTitle::key)
            .collect()
    }

    #[test]
    fn search_groups_both_kinds_and_rejects_late_or_foreign_replies() {
        let mut cx = TestAppContext::single();
        let source = vec![
            title(1, MediaKind::Movie, "Dune"),
            title(2, MediaKind::Series, "Dune: Prophecy"),
            title(3, MediaKind::Movie, "Arrival"),
        ];
        let c = cx.new(|cx| AppCoordinator::fixture(source, None, cx));
        c.update(&mut cx, |c, cx| {
            c.load(LibraryKind::Series, "dune".into(), false, cx);
            assert_eq!(keys(c, MediaKind::Movie), ["Movie:tt0000001"]);
            assert_eq!(keys(c, MediaKind::Series), ["Series:tt0000002"]);
            // The flat projection is Movies then Series, whatever the kind.
            let flat: Vec<_> = c.titles.iter().map(BrowseTitle::key).collect();
            assert_eq!(flat, ["Movie:tt0000001", "Series:tt0000002"]);

            // A reply nobody asked for (no TMDB request in flight) is ignored.
            let generation = c.search.group(MediaKind::Movie).resource.generation();
            let query = TmdbQuery::Search {
                query: SearchQuery::new(MediaKind::Movie, "dune")
                    .unwrap_or_else(|e| panic!("query: {e}")),
                page: 1,
            };
            let action = MetadataAction::Tmdb(query);
            assert!(!c.owns_search_action(&action));
            let late = MetadataEvent {
                generation,
                action,
                result: Ok(MetadataSnapshot::Tmdb(CachedTmdb {
                    data: TmdbData::Page(TmdbPage {
                        titles: Vec::new(),
                        page: 1,
                        total_pages: 1,
                    }),
                    fetched_at: 2,
                })),
                saved: false,
                refreshing: false,
            };
            assert!(!c.apply_search_metadata(late));
            assert_eq!(keys(c, MediaKind::Movie), ["Movie:tt0000001"]);

            // Leaving search forgets both groups; their late results are stale.
            c.load(LibraryKind::Movies, String::new(), false, cx);
            assert!(!c.searching());
            assert!(c.search.group(MediaKind::Movie).titles.is_empty());
            assert!(c.search.statuses().iter().all(|s| !s.loading));
            assert_eq!(c.titles.len(), 2, "browse shows the kind's titles again");
        });
    }

    #[test]
    fn one_failed_group_keeps_the_other_and_is_not_empty() {
        let mut cx = TestAppContext::single();
        let source = vec![
            title(1, MediaKind::Movie, "Dune"),
            title(2, MediaKind::Series, "Dune: Prophecy"),
        ];
        let c = cx.new(|cx| AppCoordinator::fixture(source, None, cx));
        c.update(&mut cx, |c, cx| {
            c.load(LibraryKind::Movies, "dune".into(), false, cx);
            c.fixture_search_failed(MediaKind::Series, "offline");
            let [movies, series] = c.search.statuses();
            assert!(movies.count == 1 && !movies.failed);
            assert!(series.failed && series.count == 0);
            assert_eq!(c.search.error(LibraryKind::All), Some("offline"));
            assert_eq!(c.search.error(LibraryKind::Movies), None);
            let flat: Vec<_> = c.titles.iter().map(BrowseTitle::key).collect();
            assert_eq!(flat, ["Movie:tt0000001"]);
        });
    }
}
