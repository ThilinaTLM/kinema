//! Automatic refresh of old Browse pages, without moving cards under the user.
//!
//! The worker decides whether a saved page is old (`kinema_core::freshness`)
//! and refreshes it. This module decides what the grid shows meanwhile:
//!
//! - The first page shows its saved titles at once. The refreshed titles replace
//!   them only while the grid is untouched; otherwise they wait in the catalog
//!   for the next visit.
//! - An old further page keeps its loading cards until the refresh lands. Its
//!   saved titles are used only if the refresh fails.
use super::*;
use kinema_core::freshness::{FeedHistory, FeedKind, RETRY_AFTER_SECS, is_due};
use std::time::Instant;

#[derive(Default)]
pub(super) struct PageRefresh {
    /// The request in flight was not an explicit Refresh.
    automatic: bool,
    /// The first page's saved titles are shown while their refresh runs.
    showing_saved: bool,
    /// Saved titles of an old further page, kept in case its refresh fails.
    held: Option<Stage<Vec<BrowseTitle>>>,
    /// The user scrolled the grid or focused a card.
    touched: bool,
    /// A refreshed first page is in the catalog but not in the grid.
    waiting: bool,
    checked: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Step {
    Apply(Stage<Vec<BrowseTitle>>),
    /// Keep the shown titles and end the request.
    Keep,
}

impl PageRefresh {
    pub(super) fn begin(&mut self, automatic: bool) {
        self.automatic = automatic;
        self.showing_saved = false;
        self.held = None;
        self.checked = Some(Instant::now());
    }
    pub(super) fn admit(&mut self, first_page: bool, stage: Stage<Vec<BrowseTitle>>) -> Vec<Step> {
        if first_page && !matches!(stage, Stage::Failed(_)) {
            self.waiting = false;
        }
        if !self.automatic {
            return vec![Step::Apply(stage)];
        }
        match stage {
            Stage::CacheHit {
                remote_follows: true,
                ..
            } if first_page => {
                self.showing_saved = true;
                vec![Step::Apply(stage)]
            }
            Stage::CacheHit {
                remote_follows: true,
                ..
            } => {
                self.held = Some(stage);
                Vec::new()
            }
            Stage::Fetched { .. } if self.showing_saved && self.touched => {
                self.waiting = true;
                vec![Step::Keep]
            }
            Stage::Failed(_) => self
                .held
                .take()
                .into_iter()
                .chain([stage])
                .map(Step::Apply)
                .collect(),
            _ => vec![Step::Apply(stage)],
        }
    }
}

impl AppCoordinator {
    /// The grid reports whether the user scrolled it or focused a card.
    pub(crate) fn note_browse_touched(&mut self, touched: bool) {
        self.page_refresh.touched = touched;
    }
    /// Browse is shown again. Returns true when the grid starts over from its
    /// first page because its titles are old or a refresh was waiting; the
    /// caller then scrolls to the top.
    pub(crate) fn revisit_browse(&mut self, cx: &mut Context<Self>) -> bool {
        if self.landing() {
            // The window got focus before the first page was chosen.
            return false;
        }
        if std::mem::take(&mut self.browse_deferred) {
            self.load(self.kind, self.query.clone(), false, cx);
            return true;
        }
        if self.fixture.is_some()
            || self.settings.is_none()
            || self.searching()
            || self.collection.busy()
            || !self.browse_is_old()
        {
            return false;
        }
        self.page_refresh.touched = false;
        self.load(self.kind, self.query.clone(), false, cx);
        true
    }
    fn browse_is_old(&self) -> bool {
        if self.page_refresh.waiting {
            return true;
        }
        let rested = self
            .page_refresh
            .checked
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(RETRY_AFTER_SECS));
        let history = FeedHistory {
            fetched_at: self.collection.fetched_at(),
            failed_at: None,
        };
        rested && is_due(FeedKind::Catalog, history, super::discover::unix_now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    fn saved(remote_follows: bool) -> Stage<Vec<BrowseTitle>> {
        Stage::CacheHit {
            value: Vec::new(),
            fetched_at: 1,
            remote_follows,
        }
    }
    fn fetched() -> Stage<Vec<BrowseTitle>> {
        Stage::Fetched {
            value: Vec::new(),
            fetched_at: 2,
        }
    }
    fn automatic() -> PageRefresh {
        let mut refresh = PageRefresh::default();
        refresh.begin(true);
        refresh
    }

    #[test]
    fn untouched_first_page_shows_saved_then_refreshed_titles() {
        let mut refresh = automatic();
        assert_eq!(refresh.admit(true, saved(true)), [Step::Apply(saved(true))]);
        assert_eq!(refresh.admit(true, fetched()), [Step::Apply(fetched())]);
        assert!(!refresh.waiting);
    }

    #[test]
    fn touched_first_page_keeps_its_cards_until_the_next_visit() {
        let mut refresh = automatic();
        refresh.admit(true, saved(true));
        refresh.touched = true;
        assert_eq!(refresh.admit(true, fetched()), [Step::Keep]);
        assert!(refresh.waiting);
        // The next visit reads the refreshed page from the catalog.
        refresh.begin(true);
        refresh.admit(true, saved(false));
        assert!(!refresh.waiting);
    }

    #[test]
    fn first_load_without_saved_titles_always_applies() {
        let mut refresh = automatic();
        refresh.touched = true;
        assert_eq!(refresh.admit(true, fetched()), [Step::Apply(fetched())]);
    }

    #[test]
    fn explicit_refresh_applies_even_when_touched() {
        let mut refresh = PageRefresh::default();
        refresh.begin(false);
        refresh.touched = true;
        refresh.admit(true, saved(true));
        assert_eq!(refresh.admit(true, fetched()), [Step::Apply(fetched())]);
    }

    #[test]
    fn old_further_page_waits_and_falls_back_to_saved_titles() {
        let mut refresh = automatic();
        assert!(refresh.admit(false, saved(true)).is_empty());
        assert_eq!(refresh.admit(false, fetched()), [Step::Apply(fetched())]);

        let mut refresh = automatic();
        refresh.admit(false, saved(true));
        let failed = Stage::Failed("offline".into());
        assert_eq!(
            refresh.admit(false, failed.clone()),
            [Step::Apply(saved(true)), Step::Apply(failed)]
        );
    }
}
