//! Pure loading footprint and viewport request policy. Skeleton rows never
//! participate in selection, artwork lookup or pagination thresholds.
use kinema_core::discover::RowState;
use kinema_core::search_groups::{GroupFooter, GroupView};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LoadingLayout {
    pub title_rows: usize,
    pub skeleton_rows: usize,
    pub columns: usize,
}

impl LoadingLayout {
    pub fn new(
        titles: usize,
        columns: usize,
        initial_rows: usize,
        busy: bool,
        append_in_flight: bool,
    ) -> Self {
        let columns = columns.max(1);
        Self {
            title_rows: titles.div_ceil(columns),
            skeleton_rows: if titles == 0 && busy {
                initial_rows
            } else if titles > 0 && append_in_flight {
                2
            } else {
                0
            },
            columns,
        }
    }

    pub fn rows(self) -> usize {
        self.title_rows + self.skeleton_rows
    }

    pub fn skeleton_count(self) -> usize {
        self.skeleton_rows * self.columns
    }

    pub fn should_request(
        self,
        visible: &Range<usize>,
        busy: bool,
        failed: bool,
        generation: u64,
        last_request: Option<u64>,
    ) -> bool {
        !busy
            && !failed
            && last_request != Some(generation)
            // Ignore GPUI's measurement pass and skeleton-only ranges.
            && visible.len() > 1
            && visible.start < self.title_rows
            && visible.end.saturating_add(2) >= self.title_rows
    }
}

/// One child of a scroller with headed groups (search results, Discover). Each
/// is a direct child of the tracked element, so scroll handles address them by
/// position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GroupRow {
    /// The group's heading (search: index into `GROUP_ORDER`).
    Header(usize),
    /// Cards `start..end` of the flat cell list (one grid row).
    Cards(Range<usize>),
    /// Placeholder cards while the group's first or next page loads.
    Skeleton(usize),
    /// The group's failure or empty notice (nothing loaded).
    Notice(usize),
    /// What follows loaded titles: a failed page with Retry, or Show more.
    Footer(usize),
}

/// Builds the grouped search rows from the per-group policy. `sizes` are the
/// card counts per group; cards are numbered Movies first, then Series. A hidden
/// group (`None`) has no rows and no cards.
pub(super) fn search_rows(
    views: [Option<GroupView>; 2],
    sizes: [usize; 2],
    columns: usize,
) -> Vec<GroupRow> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    let mut start = 0;
    for (group, (view, size)) in views.into_iter().zip(sizes).enumerate() {
        let Some(view) = view else { continue };
        rows.push(GroupRow::Header(group));
        match view {
            GroupView::Loading => rows.push(GroupRow::Skeleton(group)),
            GroupView::Failed | GroupView::Empty => rows.push(GroupRow::Notice(group)),
            GroupView::Results { footer } => {
                let end = start + size;
                let mut row = start;
                while row < end {
                    rows.push(GroupRow::Cards(row..(row + columns).min(end)));
                    row += columns;
                }
                match footer {
                    GroupFooter::None => {}
                    GroupFooter::Loading => rows.push(GroupRow::Skeleton(group)),
                    GroupFooter::Failed | GroupFooter::More => rows.push(GroupRow::Footer(group)),
                }
            }
        }
        start += size;
    }
    rows
}

/// Builds the Discover rows. `sizes` are the cards shown per row, in order.
pub(super) fn discover_rows(states: &[RowState], sizes: &[usize], columns: usize) -> Vec<GroupRow> {
    let columns = columns.max(1);
    let mut rows = Vec::new();
    let mut start = 0;
    for (index, state) in states.iter().enumerate() {
        rows.push(GroupRow::Header(index));
        let end = start + sizes.get(index).copied().unwrap_or(0);
        match state {
            RowState::Loading => rows.push(GroupRow::Skeleton(index)),
            RowState::Failed => rows.push(GroupRow::Notice(index)),
            RowState::Ready => rows.extend(
                (start..end)
                    .step_by(columns)
                    .map(|at| GroupRow::Cards(at..(at + columns).min(end))),
            ),
        }
        start = end;
    }
    rows
}

/// The card ranges of `rows`, in order: the visual grid rows across groups.
pub(super) fn card_rows(rows: &[GroupRow]) -> Vec<Range<usize>> {
    rows.iter()
        .filter_map(|row| match row {
            GroupRow::Cards(range) => Some(range.clone()),
            _ => None,
        })
        .collect()
}

/// Keyboard movement over grid rows that may have different lengths (grouped
/// search). Up/Down keep the column, clamped to the shorter row; Left/Right
/// follow the flat order across groups. Same keys as the flat grid.
pub(super) fn navigate_rows(
    current: Option<usize>,
    key: &str,
    rows: &[Range<usize>],
    page_rows: usize,
) -> Option<usize> {
    let count = rows.last().map_or(0, |r| r.end);
    if count == 0 {
        return None;
    }
    let at = |row: usize, column: usize| {
        let range = &rows[row];
        range.start + column.min(range.len().saturating_sub(1))
    };
    let Some(i) = current.filter(|i| *i < count) else {
        return match key {
            "loaded-end" => Some(count - 1),
            "end" => Some(rows[0].end - 1),
            "left" | "right" | "up" | "down" | "home" | "loaded-home" | "pageup" | "pagedown" => {
                Some(0)
            }
            _ => None,
        };
    };
    let row = rows.iter().position(|r| r.contains(&i))?;
    let column = i - rows[row].start;
    let last = rows.len() - 1;
    Some(match key {
        "left" => i.saturating_sub(1),
        "right" => (i + 1).min(count - 1),
        "up" if row == 0 => i,
        "up" => at(row - 1, column),
        "down" if row == last => i,
        "down" => at(row + 1, column),
        "home" => rows[row].start,
        "end" => rows[row].end - 1,
        "loaded-home" => 0,
        "loaded-end" => count - 1,
        "pageup" => at(row.saturating_sub(page_rows.max(1)), column),
        "pagedown" => at((row + page_rows.max(1)).min(last), column),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_state::Resource;

    #[test]
    fn initial_and_append_use_whole_rows() {
        let initial = LoadingLayout::new(0, 6, 4, true, false);
        assert_eq!((initial.rows(), initial.skeleton_count()), (4, 24));
        let append = LoadingLayout::new(13, 6, 4, true, true);
        assert_eq!((append.title_rows, append.skeleton_count()), (3, 12));
        assert_eq!(
            LoadingLayout::new(13, 6, 4, true, false).skeleton_count(),
            0
        );
        assert_eq!(LoadingLayout::new(0, 6, 4, false, false).rows(), 0);
    }

    #[test]
    fn pending_completes_on_success_failure_and_exhaustion() {
        for result in [Ok(vec![1]), Err("offline"), Ok(vec![])] {
            let mut resource = Resource::<Vec<u8>>::default();
            let generation = resource.begin(true);
            let layout = |busy| LoadingLayout::new(13, 6, 4, busy, busy);
            assert_eq!(layout(resource.busy()).skeleton_count(), 12);
            match result {
                Ok(value) => {
                    resource.fetched(generation, value, 1);
                }
                Err(error) => {
                    resource.failed(generation, error);
                }
            }
            assert_eq!(layout(resource.busy()).skeleton_count(), 0);
        }
    }

    #[test]
    fn no_measurement_skeleton_pending_or_duplicate_page_requests() {
        let layout = LoadingLayout::new(60, 6, 4, false, false);
        assert!(layout.should_request(&(6..10), false, false, 1, None));
        assert!(!layout.should_request(&(6..10), false, false, 1, Some(1)));
        assert!(!layout.should_request(&(6..10), true, false, 1, None));
        assert!(!layout.should_request(&(6..10), false, true, 1, None));
        assert!(!layout.should_request(&(9..10), false, false, 1, None));
        assert!(!layout.should_request(&(10..12), false, false, 1, None));
        assert!(!layout.should_request(&(0..4), false, false, 1, None));
        assert!(layout.should_request(&(6..10), false, false, 2, Some(1)));
    }

    #[test]
    fn grouped_rows_follow_each_groups_state() {
        let results = |footer| GroupView::Results { footer };
        let rows = search_rows(
            [Some(results(GroupFooter::More)), Some(GroupView::Failed)],
            [7, 0],
            3,
        );
        assert_eq!(
            rows,
            [
                GroupRow::Header(0),
                GroupRow::Cards(0..3),
                GroupRow::Cards(3..6),
                GroupRow::Cards(6..7),
                GroupRow::Footer(0),
                GroupRow::Header(1),
                GroupRow::Notice(1),
            ]
        );
        let rows = search_rows(
            [
                Some(GroupView::Loading),
                Some(results(GroupFooter::Loading)),
            ],
            [0, 2],
            3,
        );
        assert_eq!(
            rows,
            [
                GroupRow::Header(0),
                GroupRow::Skeleton(0),
                GroupRow::Header(1),
                GroupRow::Cards(0..2),
                GroupRow::Skeleton(1),
            ]
        );
        let cards = card_rows(&rows);
        assert_eq!((cards.len(), cards.first()), (1, Some(&(0..2))));
        // A hidden group leaves no header behind.
        assert_eq!(
            search_rows([None, Some(results(GroupFooter::None))], [0, 2], 3),
            [GroupRow::Header(1), GroupRow::Cards(0..2)]
        );
    }

    #[test]
    fn discover_rows_number_cards_across_rows() {
        let states = [RowState::Ready, RowState::Loading, RowState::Ready];
        assert_eq!(
            discover_rows(&states, &[4, 0, 2], 3),
            [
                GroupRow::Header(0),
                GroupRow::Cards(0..3),
                GroupRow::Cards(3..4),
                GroupRow::Header(1),
                GroupRow::Skeleton(1),
                GroupRow::Header(2),
                GroupRow::Cards(4..6),
            ]
        );
    }

    #[test]
    fn grouped_navigation_crosses_groups_and_clamps_short_rows() {
        // Movies: 0..3, 3..5; Series: 5..8, 8..9.
        let rows = [0..3, 3..5, 5..8, 8..9];
        assert_eq!(navigate_rows(Some(2), "down", &rows, 2), Some(4));
        assert_eq!(navigate_rows(Some(4), "down", &rows, 2), Some(6));
        assert_eq!(navigate_rows(Some(7), "down", &rows, 2), Some(8));
        assert_eq!(navigate_rows(Some(8), "down", &rows, 2), Some(8));
        assert_eq!(navigate_rows(Some(7), "up", &rows, 2), Some(4));
        assert_eq!(navigate_rows(Some(1), "up", &rows, 2), Some(1));
        assert_eq!(navigate_rows(Some(4), "right", &rows, 2), Some(5));
        assert_eq!(navigate_rows(Some(5), "left", &rows, 2), Some(4));
        assert_eq!(navigate_rows(Some(6), "home", &rows, 2), Some(5));
        assert_eq!(navigate_rows(Some(6), "end", &rows, 2), Some(7));
        assert_eq!(navigate_rows(Some(2), "pagedown", &rows, 2), Some(7));
        assert_eq!(navigate_rows(Some(2), "pagedown", &rows, 9), Some(8));
        assert_eq!(navigate_rows(Some(8), "pageup", &rows, 9), Some(0));
        assert_eq!(navigate_rows(Some(6), "loaded-home", &rows, 2), Some(0));
        assert_eq!(navigate_rows(None, "loaded-end", &rows, 2), Some(8));
        assert_eq!(navigate_rows(None, "end", &rows, 2), Some(2));
        assert_eq!(navigate_rows(None, "down", &rows, 2), Some(0));
        assert_eq!(navigate_rows(Some(1), "a", &rows, 2), None);
        assert_eq!(navigate_rows(None, "down", &[], 2), None);
    }
}
