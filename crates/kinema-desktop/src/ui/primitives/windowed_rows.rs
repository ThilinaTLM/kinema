//! Equal-height rows inside a page that scrolls as a whole, built only near
//! the visible part.
//!
//! GPUI's `uniform_list` owns its scroller; this element sits among other
//! content in someone else's. It takes the full height of all rows, so the
//! page scrolls as if every row existed, and builds rows during prepaint, when
//! its position and the clip of the scroller around it are known.
//!
//! **Focus.** A row that is not built has no tab stop, so these rows are built
//! wherever the page is scrolled: the first and last (Tab enters from either
//! side), and every [`WindowedRows::keep`] row with its neighbours (Tab moves
//! on from the focused row). Pass the row holding focus, and any row owning an
//! open menu.
//!
//! **Accessibility.** Only built rows are in the tree. Give the items their
//! position and set size so assistive technology still knows the whole.
//!
//! Every row must be as tall as the first one, whose measured height GPUI
//! reports in whole device pixels. Not interactive itself: it adds no id, role
//! or tab stop.
use gpui::*;
use std::{ops::Range, panic::Location};

type RowBuilder = Box<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// Rows built beyond each edge of the clip, so a scroll step reveals a row
/// whose artwork was already requested.
const OVERSCAN: usize = 1;

pub struct WindowedRows {
    count: usize,
    width: Pixels,
    gap: Pixels,
    keep: Vec<usize>,
    row: RowBuilder,
}

impl WindowedRows {
    /// `count` rows, `width` wide and `gap` apart; `row` builds one by index.
    pub fn new(
        count: usize,
        width: Pixels,
        gap: Pixels,
        row: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            count,
            width,
            gap,
            keep: Vec::new(),
            row: Box::new(row),
        }
    }

    /// Rows that stay built, with their neighbours, while scrolled away.
    pub fn keep(mut self, rows: impl IntoIterator<Item = usize>) -> Self {
        self.keep.extend(rows);
        self
    }
}

/// Rows overlapping `clip` (relative to the first row's top), with overscan.
fn visible(clip: Range<Pixels>, height: Pixels, gap: Pixels, count: usize) -> Range<usize> {
    let pitch = height + gap;
    if count == 0 || pitch <= Pixels::ZERO || clip.end <= clip.start {
        return 0..0;
    }
    let index = |y: Pixels| (y.max(Pixels::ZERO) / pitch).floor() as usize;
    let start = index(clip.start).saturating_sub(OVERSCAN).min(count);
    let end = if clip.end <= Pixels::ZERO {
        0
    } else {
        (index(clip.end) + 1 + OVERSCAN).min(count)
    };
    start..end.max(start)
}

/// The rows to build, ascending: paint order is tab order.
fn built(visible: Range<usize>, keep: &[usize], count: usize) -> Vec<usize> {
    let mut rows: Vec<usize> = visible.collect();
    if let Some(last) = count.checked_sub(1) {
        rows.extend([0, last]);
    }
    for &row in keep {
        rows.extend(row.saturating_sub(1)..=row + 1);
    }
    rows.retain(|row| *row < count);
    rows.sort_unstable();
    rows.dedup();
    rows
}

impl Element for WindowedRows {
    /// The first row, already laid out: its height is every row's height.
    type RequestLayoutState = Option<(AnyElement, Pixels)>;
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let first = (self.count > 0).then(|| {
            let mut row = (self.row)(0, window, cx);
            let height = row.layout_as_root(self.space(), window, cx).height;
            (row, height)
        });
        let height = first.as_ref().map_or(Pixels::ZERO, |(_, height)| {
            *height * self.count as f32 + self.gap * (self.count - 1) as f32
        });
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = height.into();
        style.flex_shrink = 0.;
        (window.request_layout(style, [], cx), first)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        first: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let Some((first, height)) = first.take() else {
            return Vec::new();
        };
        let mut first = Some(first);
        let clip = window.content_mask().bounds;
        let visible = visible(
            clip.top() - bounds.top()..clip.bottom() - bounds.top(),
            height,
            self.gap,
            self.count,
        );
        built(visible, &self.keep, self.count)
            .into_iter()
            .map(|index| {
                let mut row = first.take().unwrap_or_else(|| {
                    let mut row = (self.row)(index, window, cx);
                    row.layout_as_root(self.space(), window, cx);
                    row
                });
                let top = (height + self.gap) * index as f32;
                row.prepaint_at(bounds.origin + point(Pixels::ZERO, top), window, cx);
                row
            })
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        rows: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in rows {
            row.paint(window, cx);
        }
    }
}

impl WindowedRows {
    fn space(&self) -> Size<AvailableSpace> {
        size(
            AvailableSpace::Definite(self.width),
            AvailableSpace::MinContent,
        )
    }
}

impl IntoElement for WindowedRows {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    fn rows(top: f32, bottom: f32) -> Range<usize> {
        visible(px(top)..px(bottom), px(90.), px(10.), 50)
    }

    #[test]
    fn only_rows_near_the_clip_are_visible() {
        assert_eq!(rows(0., 300.), 0..5);
        assert_eq!(rows(1000., 1300.), 9..15);
        // Scrolled to the end, and past it.
        assert_eq!(rows(4700., 5000.), 46..50);
        assert_eq!(rows(9000., 9300.), 50..50);
        // Entirely below the viewport.
        assert_eq!(rows(-900., -100.), 0..0);
        // Partly below: the first row peeks in.
        assert_eq!(rows(-200., 50.), 0..2);
    }

    #[test]
    fn degenerate_geometry_builds_no_visible_rows() {
        assert_eq!(visible(px(0.)..px(0.), px(90.), px(10.), 50), 0..0);
        assert_eq!(visible(px(0.)..px(300.), px(0.), px(0.), 50), 0..0);
        assert_eq!(visible(px(0.)..px(300.), px(90.), px(10.), 0), 0..0);
    }

    #[test]
    fn both_ends_and_kept_rows_stay_built_in_tab_order() {
        assert_eq!(built(20..23, &[], 50), [0, 20, 21, 22, 49]);
        assert_eq!(built(20..23, &[5], 50), [0, 4, 5, 6, 20, 21, 22, 49]);
        // Neighbours are clamped and duplicates collapse.
        assert_eq!(built(0..2, &[0, 49], 50), [0, 1, 48, 49]);
        // A row that no longer exists keeps nothing out of range.
        assert_eq!(built(0..1, &[80], 2), [0, 1]);
        assert_eq!(built(0..0, &[], 0), [0usize; 0]);
    }
}
