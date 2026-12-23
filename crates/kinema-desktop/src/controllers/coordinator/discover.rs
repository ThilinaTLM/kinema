//! The Discover page as shown. The worker answers in rounds (see
//! `catalog::discover`): saved rows first, then the page again after every few
//! feeds that were due.
//!
//! Cards never move under the user. Rounds only fill rows that had nothing to
//! show; the page is rebuilt as a whole when it is opened, or once everything
//! has answered and the user has not touched it.
use super::*;
use crate::catalog::discover::{DiscoverPage, DiscoverRequest};
use kinema_core::discover::{Activity, Force, RowKey, RowState};
use std::collections::HashSet;

/// Ends the rounds even if attempts cannot be recorded. A first visit with
/// every seed unmapped needs six.
const MAX_ROUNDS: u8 = 12;
const STOPPED: &str = "Catalog worker stopped. Restart Kinema.";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DiscoverRow {
    pub key: RowKey,
    /// The title a "Because you…" row is about.
    pub seed: Option<(String, Activity)>,
    pub state: RowState,
    pub titles: Vec<BrowseTitle>,
}

struct Round {
    request: DiscoverRequest,
    generation: u64,
    number: u8,
}

#[derive(Default)]
pub(crate) struct Discover {
    pub rows: Vec<DiscoverRow>,
    pub has_seeds: bool,
    /// Saved titles are shown because their refresh failed.
    pub stale: bool,
    /// The whole request failed (storage, credential store, worker).
    pub problem: Option<String>,
    pub kind: Option<MediaKind>,
    /// Counts rebuilt pages; the view then starts from the top.
    pub revision: u64,
    /// Discover is the open tab (possibly behind Detail).
    shown: bool,
    touched: bool,
    /// The next answer replaces the page: it was just opened.
    fresh: bool,
    round: Option<Round>,
    generation: u64,
    /// Dismissed cards and their places, for Undo.
    dismissed: Vec<(RowKey, usize, BrowseTitle)>,
}

impl Discover {
    pub(crate) fn busy(&self) -> bool {
        self.round.is_some()
    }
    pub(super) fn titles(&self) -> impl Iterator<Item = &BrowseTitle> {
        self.rows.iter().flat_map(|row| &row.titles)
    }
    pub(super) fn titles_mut(&mut self) -> impl Iterator<Item = &mut BrowseTitle> {
        self.rows.iter_mut().flat_map(|row| &mut row.titles)
    }
    /// `settled`: no further round follows.
    fn apply(&mut self, page: DiscoverPage, settled: bool, forced: bool) {
        self.has_seeds = page.has_seeds;
        self.stale = page.stale;
        self.problem = None;
        let rows: Vec<DiscoverRow> = page
            .rows
            .into_iter()
            .map(|row| DiscoverRow {
                key: row.key,
                seed: row.seed,
                state: row.state,
                titles: row.titles.into_iter().map(BrowseTitle::Tmdb).collect(),
            })
            .collect();
        let rebuild = std::mem::take(&mut self.fresh)
            || self.rows.is_empty()
            || settled && (forced || !self.touched);
        if !rebuild {
            fill(&mut self.rows, rows, settled);
        } else if !same_page(&self.rows, &rows) {
            self.rows = rows;
            self.dismissed.clear();
            self.revision += 1;
        }
    }
    /// "Not interested": the card leaves its row at once, because the user asked.
    pub(super) fn dismiss(&mut self, title: &TitleRef) {
        for row in &mut self.rows {
            if let Some(at) = row.titles.iter().position(|t| t.personal_ref() == *title) {
                let card = row.titles.remove(at);
                self.dismissed.push((row.key, at, card));
            }
        }
    }
    /// Undo puts the card back where it was, if its row is still there.
    pub(super) fn restore(&mut self, title: &TitleRef) {
        let Some(at) = self
            .dismissed
            .iter()
            .position(|(_, _, card)| card.personal_ref() == *title)
        else {
            return;
        };
        let (key, place, card) = self.dismissed.remove(at);
        if let Some(row) = self.rows.iter_mut().find(|row| row.key == key) {
            row.titles.insert(place.min(row.titles.len()), card);
        }
    }
    /// A request that ended without an answer leaves nothing loading.
    fn fail(&mut self, message: String) {
        self.round = None;
        self.fresh = false;
        self.problem = Some(message);
        for row in &mut self.rows {
            if row.state == RowState::Loading {
                row.state = RowState::Failed;
            }
        }
    }
}

/// The same rows and titles; card details may differ.
fn same_page(old: &[DiscoverRow], new: &[DiscoverRow]) -> bool {
    old.len() == new.len()
        && old.iter().zip(new).all(|(old, new)| {
            old.key == new.key
                && old.state == new.state
                && old.titles.len() == new.titles.len()
                && old
                    .titles
                    .iter()
                    .zip(&new.titles)
                    .all(|(old, new)| old.key() == new.key())
        })
}

/// Fills rows without titles from a newer page and leaves the others alone.
fn fill(shown: &mut Vec<DiscoverRow>, newer: Vec<DiscoverRow>, settled: bool) {
    let mut used: HashSet<String> = shown
        .iter()
        .flat_map(|row| row.titles.iter().map(BrowseTitle::key))
        .collect();
    let mut newer = newer;
    shown.retain_mut(|row| {
        if row.state == RowState::Ready {
            return true;
        }
        let Some(at) = newer.iter().position(|new| new.key == row.key) else {
            return !settled;
        };
        let mut new = newer.swap_remove(at);
        // A retry is still running for a row that had failed.
        if new.state == RowState::Failed && !settled {
            return true;
        }
        let had_titles = !new.titles.is_empty();
        new.titles.retain(|title| used.insert(title.key()));
        let keep = !had_titles || !new.titles.is_empty();
        *row = new;
        keep
    });
}

impl AppCoordinator {
    /// Discover needs TMDB, whichever provider is primary.
    pub(crate) fn discover_available(&self) -> bool {
        self.settings.is_some() && self.provider_active(ProviderId::Tmdb)
    }
    pub(crate) fn discover_shown(&self) -> bool {
        self.discover.shown
    }
    /// The view reports whether the user scrolled the page or focused a card.
    pub(crate) fn note_discover_touched(&mut self, touched: bool) {
        self.discover.touched = touched;
    }
    /// Discover was opened, or its window came back untouched. Reads the saved
    /// feeds again, so new activity counts, and refreshes those that are old.
    pub(crate) fn open_discover(&mut self, cx: &mut Context<Self>) {
        self.cancel_landing();
        self.discover.shown = true;
        if self.discover.round.is_none() {
            self.load_discover(Force::None, true, cx);
        }
    }
    /// Another tab is open: the running round finishes, but no other follows.
    pub(crate) fn close_discover(&mut self) {
        self.discover.shown = false;
    }
    pub(crate) fn set_discover_kind(&mut self, kind: Option<MediaKind>, cx: &mut Context<Self>) {
        if self.discover.kind != kind {
            self.discover.kind = kind;
            self.load_discover(Force::None, true, cx);
        }
    }
    pub(crate) fn refresh_discover(&mut self, cx: &mut Context<Self>) {
        self.load_discover(Force::All(unix_now()), false, cx);
    }
    /// Asks again for the feeds whose last attempt failed.
    pub(crate) fn retry_discover(&mut self, cx: &mut Context<Self>) {
        for row in &mut self.discover.rows {
            if row.state == RowState::Failed {
                row.state = RowState::Loading;
            }
        }
        self.load_discover(Force::Failed(unix_now()), false, cx);
    }
    /// Settings or the TMDB token changed.
    pub(super) fn discover_settings_changed(
        &mut self,
        before: (bool, bool),
        cx: &mut Context<Self>,
    ) {
        let now = self.discover_subject();
        if before == now {
            return;
        }
        if !now.0 {
            self.cancel_discover();
            self.discover.rows.clear();
        } else if self.discover.shown {
            self.load_discover(Force::Failed(unix_now()), true, cx);
        }
    }
    /// What the page depends on: TMDB being available, and personal rows.
    pub(super) fn discover_subject(&self) -> (bool, bool) {
        let personal = self.settings.as_ref().is_some_and(|s| s.personal_picks);
        (self.discover_available(), personal)
    }
    fn cancel_discover(&mut self) {
        if let Some(round) = self.discover.round.take()
            && let Ok(worker) = &self.worker
        {
            worker.cancel_metadata(&MetadataAction::Discover(round.request), round.generation);
        }
    }
    /// `fresh`: the first answer replaces the shown page.
    fn load_discover(&mut self, force: Force, fresh: bool, cx: &mut Context<Self>) {
        if self.fixture.is_some() || !self.discover_available() {
            return;
        }
        self.cancel_discover();
        let request = DiscoverRequest {
            kind: self.discover.kind,
            personal: self.discover_subject().1,
            day: unix_now() / 86_400,
            force,
        };
        self.discover.fresh = fresh;
        self.submit_discover(request, 1);
        cx.notify();
    }
    fn submit_discover(&mut self, request: DiscoverRequest, number: u8) {
        self.discover.generation += 1;
        let generation = self.discover.generation;
        let submitted = self.worker.as_ref().map(|worker| {
            worker.submit_metadata(MetadataRequest {
                generation,
                action: MetadataAction::Discover(request.clone()),
                mode: Mode::Load,
            })
        });
        match submitted {
            Ok(Submit::Closed) => self.discover.fail(STOPPED.into()),
            Ok(_) => {
                self.discover.round = Some(Round {
                    request,
                    generation,
                    number,
                });
            }
            Err(error) => {
                let error = error.clone();
                self.discover.fail(error);
            }
        }
    }
    pub(super) fn apply_discover(&mut self, event: MetadataEvent) {
        let Some(round) = self
            .discover
            .round
            .take_if(|round| round.generation == event.generation)
        else {
            tracing::debug!(outcome = "rejected_stale", "UI Discover result ignored");
            return;
        };
        let page = match event.result {
            Ok(MetadataSnapshot::Discover(page)) => page,
            Ok(_) => return,
            Err(error) => {
                tracing::warn!(message = error, "Discover request failed");
                self.discover.fail(error);
                return;
            }
        };
        let follows = event.saved && event.refreshing;
        let another = !follows && page.remaining > 0;
        tracing::debug!(
            round = round.number,
            rows = page.rows.len(),
            remaining = page.remaining,
            "UI Discover round received"
        );
        // A later round starts with the page the previous one ended with.
        if !(follows && round.number > 1) {
            let settled = !follows && !another;
            let forced = round.request.force != Force::None;
            self.discover.apply(page, settled, forced);
            // The shown cards were replaced; enrichment must run again.
            self.card_done = None;
        }
        if follows {
            self.discover.round = Some(round);
        } else if another && self.discover.shown && round.number < MAX_ROUNDS {
            self.submit_discover(round.request, round.number + 1);
        }
    }
    pub(super) fn fail_discover(&mut self) -> bool {
        let running = self.discover.busy();
        if running {
            self.discover.fail(STOPPED.into());
        }
        running
    }
    /// Offline fixture: TMDB is connected and Discover shows `rows`.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn fixture_discover(&mut self, rows: Vec<DiscoverRow>, has_seeds: bool) {
        self.tmdb_credential = Some(CredentialState::Present);
        self.discover.rows = rows;
        self.discover.has_seeds = has_seeds;
        self.discover.revision += 1;
    }
}

pub(super) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::discover::DiscoverRow as Saved;
    use ::core::prelude::v1::test;

    fn row(key: RowKey, state: RowState, ids: &[u64]) -> Saved {
        Saved {
            key,
            seed: None,
            state,
            titles: ids
                .iter()
                .map(|id| TmdbTitle {
                    id: *id,
                    kind: MediaKind::Movie,
                    name: format!("Title {id}"),
                    overview: None,
                    release_info: None,
                    poster_url: None,
                    display: Default::default(),
                    imdb: None,
                })
                .collect(),
        }
    }
    fn page(rows: Vec<Saved>) -> DiscoverPage {
        DiscoverPage {
            rows,
            ..Default::default()
        }
    }
    fn shown(discover: &Discover) -> Vec<(RowKey, Vec<String>)> {
        discover
            .rows
            .iter()
            .map(|row| (row.key, row.titles.iter().map(BrowseTitle::key).collect()))
            .collect()
    }
    fn keys(ids: &[u64]) -> Vec<String> {
        ids.iter().map(|id| format!("Movie:tmdb:{id}")).collect()
    }
    const PICKS: RowKey = RowKey::TopPicks;
    const TRENDING: RowKey = RowKey::Trending;

    #[test]
    fn a_touched_page_only_fills_rows_that_were_empty() {
        let mut discover = Discover::default();
        discover.apply(
            page(vec![
                row(PICKS, RowState::Loading, &[]),
                row(RowKey::Because(1), RowState::Loading, &[]),
                row(TRENDING, RowState::Ready, &[1, 2]),
            ]),
            false,
            false,
        );
        discover.touched = true;
        let newer = || {
            page(vec![
                row(PICKS, RowState::Ready, &[2, 3]),
                row(TRENDING, RowState::Ready, &[9, 1]),
            ])
        };
        discover.apply(newer(), true, false);
        assert_eq!(
            shown(&discover),
            [(PICKS, keys(&[3])), (TRENDING, keys(&[1, 2]))]
        );
        // The next visit shows the page as it should be.
        let revision = discover.revision;
        discover.fresh = true;
        discover.apply(newer(), true, false);
        assert_eq!(shown(&discover)[1], (TRENDING, keys(&[9, 1])));
        assert_eq!(discover.revision, revision + 1);
        // The same page again does not send the user back to the top.
        discover.fresh = true;
        discover.apply(newer(), true, false);
        assert_eq!(discover.revision, revision + 1);
    }

    #[test]
    fn an_untouched_or_forced_page_is_rebuilt_when_settled() {
        for (touched, forced) in [(false, false), (true, true)] {
            let mut discover = Discover::default();
            discover.apply(
                page(vec![row(TRENDING, RowState::Ready, &[1])]),
                false,
                false,
            );
            discover.touched = touched;
            let newer = || page(vec![row(TRENDING, RowState::Ready, &[2])]);
            discover.apply(newer(), false, forced);
            assert_eq!(shown(&discover), [(TRENDING, keys(&[1]))]);
            discover.apply(newer(), true, forced);
            assert_eq!(shown(&discover), [(TRENDING, keys(&[2]))]);
        }
    }

    #[test]
    fn a_dismissed_card_leaves_and_undo_puts_it_back() {
        let mut discover = Discover::default();
        discover.apply(
            page(vec![row(TRENDING, RowState::Ready, &[1, 2, 3])]),
            true,
            false,
        );
        let title = discover.rows[0].titles[1].personal_ref();
        discover.dismiss(&title);
        assert_eq!(shown(&discover), [(TRENDING, keys(&[1, 3]))]);
        discover.restore(&title);
        assert_eq!(shown(&discover), [(TRENDING, keys(&[1, 2, 3]))]);
        discover.restore(&title);
        assert_eq!(discover.rows[0].titles.len(), 3);
    }

    #[test]
    fn a_failed_request_keeps_titles_and_leaves_nothing_loading() {
        let mut discover = Discover::default();
        discover.apply(
            page(vec![
                row(PICKS, RowState::Loading, &[]),
                row(TRENDING, RowState::Ready, &[1]),
            ]),
            false,
            false,
        );
        discover.fail("offline".into());
        assert_eq!(discover.rows[0].state, RowState::Failed);
        assert_eq!(discover.rows[1].state, RowState::Ready);
        assert!(discover.problem.is_some());
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
mod coordinator_tests {
    use super::*;
    use gpui::TestAppContext;

    fn settings(tmdb_credential: CredentialState, personal_picks: bool) -> AppEvent {
        AppEvent {
            generation: 0,
            outcome: AppOutcome::Settings {
                settings: Settings {
                    personal_picks,
                    ..Default::default()
                },
                credentials: Vec::new(),
                tmdb_credential,
            },
        }
    }

    #[::core::prelude::v1::test]
    fn first_settings_choose_discover_and_browse_waits_until_opened() {
        let mut cx = TestAppContext::single();
        let c = cx.new(|cx| AppCoordinator::fixture(Vec::new(), None, cx));
        c.update(&mut cx, |c, cx| {
            c.settings = None;
            c.tracker.issue(Pending::Load);
            let generation = c.tracker.issue(Pending::Load);
            let mut event = settings(CredentialState::Present, true);
            event.generation = generation;
            c.apply_app(event, cx);
            assert!(c.discover_shown() && c.browse_deferred);
            c.close_discover();
            assert!(c.revisit_browse(cx) && !c.browse_deferred);

            // Losing the token empties the page.
            c.fixture_discover(
                vec![DiscoverRow {
                    key: RowKey::Trending,
                    seed: None,
                    state: RowState::Ready,
                    titles: Vec::new(),
                }],
                false,
            );
            c.apply_credential_status(CredentialState::Missing, cx);
            assert!(!c.discover_available() && c.discover.rows.is_empty());
        });
    }
}
