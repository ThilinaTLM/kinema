//! One page of the Browse grid, put together from one request per kind.
//!
//! Providers list movies and series separately. With the All filter a page asks
//! for both and shows them as one: nothing is applied until every kind has
//! answered, so cards never shift because the slower kind arrived. The result is
//! a plain sequence of [`Stage`]s for the grid's single `Resource`; with one kind
//! it is exactly what the worker sent.
use super::BrowseTitle;
use crate::app_state::Stage;
use kinema_core::MediaKind;

enum Settled {
    Saved,
    Fetched,
    Failed(String),
}

struct Part {
    kind: MediaKind,
    titles: Option<Vec<BrowseTitle>>,
    fetched_at: u64,
    settled: Option<Settled>,
}

#[derive(Default)]
pub(super) struct BrowsePage {
    parts: Vec<Part>,
    /// Kinds whose last page was reached; further pages leave them out.
    ended: Vec<MediaKind>,
    /// The grid already shows titles of this page (a refresh or a retry).
    keeps: bool,
    /// Saved titles were passed on while a refresh runs.
    shown: bool,
}

impl BrowsePage {
    /// The first page of `kinds`.
    pub(super) fn restart(&mut self, kinds: &[MediaKind]) {
        self.ended.clear();
        self.set_kinds(kinds.iter().copied());
    }
    /// The next page, for the kinds that have one.
    pub(super) fn advance(&mut self) {
        let kinds: Vec<_> = self
            .kinds()
            .filter(|kind| !self.ended.contains(kind))
            .collect();
        self.set_kinds(kinds);
    }
    fn set_kinds(&mut self, kinds: impl IntoIterator<Item = MediaKind>) {
        self.parts = kinds
            .into_iter()
            .map(|kind| Part {
                kind,
                titles: None,
                fetched_at: 0,
                settled: None,
            })
            .collect();
    }
    pub(super) fn kinds(&self) -> impl Iterator<Item = MediaKind> {
        self.parts.iter().map(|part| part.kind)
    }
    /// The page is requested, perhaps again: a retry asks for every kind of it.
    pub(super) fn begin(&mut self, keeps: bool) {
        let kinds: Vec<_> = self.kinds().collect();
        self.ended.retain(|kind| !kinds.contains(kind));
        self.set_kinds(kinds);
        self.keeps = keeps;
        self.shown = false;
    }
    /// No kind has a further page.
    pub(super) fn ended(&self) -> bool {
        !self.parts.is_empty() && self.kinds().all(|kind| self.ended.contains(&kind))
    }
    /// Takes one kind's answer; returns what the grid should apply now.
    pub(super) fn admit(
        &mut self,
        kind: MediaKind,
        stage: Stage<Vec<BrowseTitle>>,
        last_page: bool,
    ) -> Vec<Stage<Vec<BrowseTitle>>> {
        let Some(part) = self.parts.iter_mut().find(|part| part.kind == kind) else {
            return Vec::new();
        };
        match stage {
            Stage::CacheHit {
                value,
                fetched_at,
                remote_follows,
            } => {
                part.titles = Some(value);
                part.fetched_at = fetched_at;
                part.settled = (!remote_follows).then_some(Settled::Saved);
            }
            Stage::Fetched { value, fetched_at } => {
                part.titles = Some(value);
                part.fetched_at = fetched_at;
                part.settled = Some(Settled::Fetched);
            }
            Stage::Failed(error) => part.settled = Some(Settled::Failed(error)),
        }
        if matches!(part.settled, Some(Settled::Saved | Settled::Fetched))
            && (last_page || part.titles.as_ref().is_none_or(Vec::is_empty))
        {
            self.ended.push(kind);
        }
        if self
            .parts
            .iter()
            .any(|part| part.titles.is_none() && part.settled.is_none())
        {
            return Vec::new();
        }
        let failure = self.parts.iter().find_map(|part| match &part.settled {
            Some(Settled::Failed(error)) => Some(error.clone()),
            _ => None,
        });
        if self.parts.iter().any(|part| part.settled.is_none()) {
            // Saved titles show once, and never replace a fuller page.
            if self.shown || self.keeps && failure.is_some() {
                return Vec::new();
            }
            self.shown = true;
            return vec![self.saved(true)];
        }
        let Some(error) = failure else {
            let fetched = self
                .parts
                .iter()
                .any(|part| matches!(part.settled, Some(Settled::Fetched)));
            return vec![if fetched {
                Stage::Fetched {
                    value: self.titles(),
                    fetched_at: self.fetched_at(),
                }
            } else {
                self.saved(false)
            }];
        };
        // One kind failed: show the other if the grid has nothing of this page,
        // and always report the failure.
        let titles = self.titles();
        if self.shown || self.keeps || titles.is_empty() {
            return vec![Stage::Failed(error)];
        }
        vec![
            Stage::CacheHit {
                value: titles,
                // Incomplete, so the next visit may ask again.
                fetched_at: 0,
                remote_follows: true,
            },
            Stage::Failed(error),
        ]
    }
    fn saved(&self, remote_follows: bool) -> Stage<Vec<BrowseTitle>> {
        Stage::CacheHit {
            value: self.titles(),
            fetched_at: self.fetched_at(),
            remote_follows,
        }
    }
    /// The page is as old as its oldest part.
    fn fetched_at(&self) -> u64 {
        self.parts
            .iter()
            .map(|part| part.fetched_at)
            .min()
            .unwrap_or(0)
    }
    /// Kinds take turns, each in its provider's order.
    fn titles(&self) -> Vec<BrowseTitle> {
        let lists: Vec<&[BrowseTitle]> = self
            .parts
            .iter()
            .map(|part| part.titles.as_deref().unwrap_or_default())
            .collect();
        let longest = lists.iter().map(|list| list.len()).max().unwrap_or(0);
        (0..longest)
            .flat_map(|at| lists.iter().filter_map(move |list| list.get(at)))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_core::catalog::{CatalogTitle, ImdbId};

    const BOTH: [MediaKind; 2] = [MediaKind::Movie, MediaKind::Series];

    fn titles(kind: MediaKind, ids: &[u32]) -> Vec<BrowseTitle> {
        ids.iter()
            .map(|n| {
                let id = ImdbId::new(format!("tt{n:07}")).unwrap_or_else(|e| panic!("id: {e}"));
                BrowseTitle::Cinemeta(
                    CatalogTitle::new(id, kind, "Title", None)
                        .unwrap_or_else(|e| panic!("title: {e}")),
                )
            })
            .collect()
    }
    fn fetched(kind: MediaKind, ids: &[u32]) -> Stage<Vec<BrowseTitle>> {
        Stage::Fetched {
            value: titles(kind, ids),
            fetched_at: 9,
        }
    }
    fn saved(kind: MediaKind, ids: &[u32], remote_follows: bool) -> Stage<Vec<BrowseTitle>> {
        Stage::CacheHit {
            value: titles(kind, ids),
            fetched_at: 5,
            remote_follows,
        }
    }
    fn page(kinds: &[MediaKind], keeps: bool) -> BrowsePage {
        let mut page = BrowsePage::default();
        page.restart(kinds);
        page.begin(keeps);
        page
    }
    fn ids(stage: &Stage<Vec<BrowseTitle>>) -> Vec<String> {
        match stage {
            Stage::CacheHit { value, .. } | Stage::Fetched { value, .. } => {
                value.iter().map(BrowseTitle::key).collect()
            }
            Stage::Failed(_) => Vec::new(),
        }
    }

    #[test]
    fn one_kind_passes_through_unchanged() {
        for stages in [
            vec![
                saved(MediaKind::Movie, &[1], true),
                fetched(MediaKind::Movie, &[2]),
            ],
            vec![saved(MediaKind::Movie, &[1], false)],
            vec![
                saved(MediaKind::Movie, &[1], true),
                Stage::Failed("offline".into()),
            ],
            vec![Stage::Failed("offline".into())],
        ] {
            let mut page = page(&[MediaKind::Movie], false);
            for stage in stages {
                assert_eq!(page.admit(MediaKind::Movie, stage.clone(), false), [stage]);
            }
        }
    }

    #[test]
    fn both_kinds_arrive_together_and_take_turns() {
        let mut page = page(&BOTH, false);
        assert!(
            page.admit(MediaKind::Series, fetched(MediaKind::Series, &[4]), false)
                .is_empty()
        );
        let stages = page.admit(
            MediaKind::Movie,
            saved(MediaKind::Movie, &[1, 2, 3], false),
            false,
        );
        assert_eq!(stages.len(), 1);
        assert!(matches!(stages[0], Stage::Fetched { fetched_at: 5, .. }));
        assert_eq!(
            ids(&stages[0]),
            [
                "Movie:tt0000001",
                "Series:tt0000004",
                "Movie:tt0000002",
                "Movie:tt0000003"
            ]
        );
    }

    #[test]
    fn saved_titles_show_once_and_the_refresh_replaces_them_as_a_whole() {
        let mut page = page(&BOTH, false);
        page.admit(MediaKind::Movie, saved(MediaKind::Movie, &[1], true), false);
        let shown = page.admit(
            MediaKind::Series,
            saved(MediaKind::Series, &[2], true),
            false,
        );
        assert!(matches!(
            shown[..],
            [Stage::CacheHit {
                remote_follows: true,
                ..
            }]
        ));
        assert!(
            page.admit(MediaKind::Movie, fetched(MediaKind::Movie, &[3]), false)
                .is_empty()
        );
        let last = page.admit(MediaKind::Series, fetched(MediaKind::Series, &[4]), false);
        assert_eq!(ids(&last[0]), ["Movie:tt0000003", "Series:tt0000004"]);
    }

    #[test]
    fn a_failed_kind_is_reported_and_never_hides_or_drops_titles() {
        let failed = || Stage::Failed("offline".to_owned());
        // Nothing shown yet: the other kind appears, with the failure.
        let mut first = page(&BOTH, false);
        first.admit(MediaKind::Series, failed(), false);
        let stages = first.admit(MediaKind::Movie, fetched(MediaKind::Movie, &[1]), true);
        assert_eq!(ids(&stages[0]), ["Movie:tt0000001"]);
        assert_eq!(stages[1], failed());
        assert!(!first.ended(), "the failed kind may have more");
        // The grid shows this page: it stays as it is.
        let mut refresh = page(&BOTH, true);
        refresh.admit(MediaKind::Series, failed(), false);
        assert_eq!(
            refresh.admit(MediaKind::Movie, fetched(MediaKind::Movie, &[1]), false),
            [failed()]
        );
        // Both failed, or the other one is empty.
        let mut none = page(&BOTH, false);
        none.admit(MediaKind::Series, failed(), false);
        assert_eq!(
            none.admit(MediaKind::Movie, fetched(MediaKind::Movie, &[]), false),
            [failed()]
        );
    }

    #[test]
    fn a_kind_without_more_pages_is_left_out_but_retried_with_its_page() {
        let mut page = page(&BOTH, false);
        page.admit(MediaKind::Movie, fetched(MediaKind::Movie, &[1]), true);
        page.admit(MediaKind::Series, Stage::Failed("offline".into()), false);
        // The retry of the same page asks for both again.
        page.begin(true);
        assert_eq!(page.kinds().collect::<Vec<_>>(), BOTH);
        page.admit(MediaKind::Movie, fetched(MediaKind::Movie, &[1]), true);
        page.admit(MediaKind::Series, fetched(MediaKind::Series, &[2]), false);
        assert!(!page.ended());
        page.advance();
        page.begin(false);
        assert_eq!(page.kinds().collect::<Vec<_>>(), [MediaKind::Series]);
        page.admit(MediaKind::Series, fetched(MediaKind::Series, &[]), false);
        assert!(page.ended());
    }
}
