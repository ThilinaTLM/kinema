//! Browse search across both media kinds: group order, what each group shows,
//! and when the whole page collapses to one state.
//!
//! A search runs one request per kind in parallel. Each group keeps its own
//! loading, failure and empty state, so a service failure in one kind is never
//! shown as "no results", and never hides the other kind's results.

use crate::{MediaKind, library::LibraryKind};

/// Groups are always shown in this order, independent of the Browse kind.
pub const GROUP_ORDER: [MediaKind; 2] = [MediaKind::Movie, MediaKind::Series];

/// Position of `kind` in [`GROUP_ORDER`].
pub const fn group_index(kind: MediaKind) -> usize {
    match kind {
        MediaKind::Movie => 0,
        MediaKind::Series => 1,
    }
}

/// Observable state of one kind's search request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupStatus {
    /// A request for this group is in flight (first page or a further page).
    pub loading: bool,
    /// The latest request failed (a service failure, not an empty result).
    pub failed: bool,
    /// Titles currently held for this group.
    pub count: usize,
    /// The provider reported more pages for this group.
    pub has_more: bool,
}

/// What one group renders under its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupView {
    /// Nothing loaded yet and a request is running.
    Loading,
    /// Nothing loaded and the request failed: show the failure with Retry.
    Failed,
    /// The provider answered successfully with no titles for this kind.
    Empty,
    /// Titles are shown; `footer` says what follows them.
    Results { footer: GroupFooter },
}

/// What follows a group's titles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupFooter {
    /// Nothing more to load.
    None,
    /// A further page is loading.
    Loading,
    /// A further page (or a refresh) failed; loaded titles stay with Retry.
    Failed,
    /// Another page exists and is fetched only on request.
    More,
}

/// Pure per-group policy.
pub fn group_view(status: GroupStatus) -> GroupView {
    if status.count == 0 {
        return if status.loading {
            GroupView::Loading
        } else if status.failed {
            GroupView::Failed
        } else {
            GroupView::Empty
        };
    }
    let footer = if status.loading {
        GroupFooter::Loading
    } else if status.failed {
        GroupFooter::Failed
    } else if status.has_more {
        GroupFooter::More
    } else {
        GroupFooter::None
    };
    GroupView::Results { footer }
}

/// What the whole search page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchView {
    /// Every shown group answered successfully with no titles: one empty state.
    NoMatches,
    /// Every shown group failed with nothing loaded: one failure state with Retry.
    Unavailable,
    /// Groups with headers, each with its own [`GroupView`]; `None` is a group
    /// the kind filter hides.
    Groups([Option<GroupView>; 2]),
}

/// Pure page policy over the groups in [`GROUP_ORDER`] that `kind` shows.
///
/// The page collapses to one state only when all shown groups agree. A mix (for
/// example Movies failed, Series empty) keeps both headers so the failure and
/// the empty result stay distinguishable. A hidden group never decides anything.
pub fn search_view(groups: [GroupStatus; 2], kind: LibraryKind) -> SearchView {
    let views = GROUP_ORDER.map(|k| kind.accepts(k).then(|| group_view(groups[group_index(k)])));
    let all = |view| views.iter().flatten().all(|v| *v == view);
    if all(GroupView::Empty) {
        SearchView::NoMatches
    } else if all(GroupView::Failed) {
        SearchView::Unavailable
    } else {
        SearchView::Groups(views)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(loading: bool, failed: bool, count: usize, has_more: bool) -> GroupStatus {
        GroupStatus {
            loading,
            failed,
            count,
            has_more,
        }
    }

    #[test]
    fn group_order_is_movies_then_series() {
        assert_eq!(GROUP_ORDER, [MediaKind::Movie, MediaKind::Series]);
        for (index, kind) in GROUP_ORDER.into_iter().enumerate() {
            assert_eq!(group_index(kind), index);
        }
    }

    #[test]
    fn a_failure_without_titles_is_never_an_empty_result() {
        assert_eq!(group_view(status(false, true, 0, false)), GroupView::Failed);
        assert_eq!(group_view(status(false, false, 0, false)), GroupView::Empty);
        // A retry in flight shows loading, not the old failure.
        assert_eq!(
            group_view(status(true, false, 0, false)),
            GroupView::Loading
        );
    }

    #[test]
    fn loaded_titles_survive_a_failed_page_with_retry() {
        assert_eq!(
            group_view(status(false, true, 20, true)),
            GroupView::Results {
                footer: GroupFooter::Failed
            }
        );
        assert_eq!(
            group_view(status(true, false, 20, true)),
            GroupView::Results {
                footer: GroupFooter::Loading
            }
        );
        assert_eq!(
            group_view(status(false, false, 20, true)),
            GroupView::Results {
                footer: GroupFooter::More
            }
        );
        assert_eq!(
            group_view(status(false, false, 3, false)),
            GroupView::Results {
                footer: GroupFooter::None
            }
        );
    }

    #[test]
    fn the_page_collapses_only_when_both_groups_agree() {
        let empty = status(false, false, 0, false);
        let failed = status(false, true, 0, false);
        let loading = status(true, false, 0, false);
        let results = status(false, false, 4, false);
        assert_eq!(
            search_view([empty, empty], LibraryKind::All),
            SearchView::NoMatches
        );
        assert_eq!(
            search_view([failed, failed], LibraryKind::All),
            SearchView::Unavailable
        );
        assert_eq!(
            search_view([failed, empty], LibraryKind::All),
            SearchView::Groups([Some(GroupView::Failed), Some(GroupView::Empty)])
        );
        assert_eq!(
            search_view([loading, empty], LibraryKind::All),
            SearchView::Groups([Some(GroupView::Loading), Some(GroupView::Empty)])
        );
        assert_eq!(
            search_view([empty, results], LibraryKind::All),
            SearchView::Groups([
                Some(GroupView::Empty),
                Some(GroupView::Results {
                    footer: GroupFooter::None
                })
            ])
        );
        assert_eq!(
            search_view([loading, loading], LibraryKind::All),
            SearchView::Groups([Some(GroupView::Loading), Some(GroupView::Loading)])
        );
    }

    #[test]
    fn a_hidden_group_decides_nothing() {
        let empty = status(false, false, 0, false);
        let failed = status(false, true, 0, false);
        let results = status(false, false, 4, false);
        assert_eq!(
            search_view([results, empty], LibraryKind::Series),
            SearchView::NoMatches
        );
        assert_eq!(
            search_view([failed, results], LibraryKind::Movies),
            SearchView::Unavailable
        );
        assert_eq!(
            search_view([results, failed], LibraryKind::Movies),
            SearchView::Groups([
                Some(GroupView::Results {
                    footer: GroupFooter::None
                }),
                None
            ])
        );
    }
}
