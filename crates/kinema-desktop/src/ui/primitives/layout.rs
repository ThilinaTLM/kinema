//! Layout primitives: thin builders over `div` for the flex patterns every
//! view repeats, and the one pure column rule behind every equal-width grid.
//!
//! - [`Stack`]: a vertical or horizontal flex line with a gap from
//!   [`crate::ui::theme::space`].
//! - [`Cluster`]: a wrapping row (chips, facts, actions) with a column and a
//!   row gap.
//! - [`Split`]: a main pane with a fixed-width side panel beside it, stacked
//!   below it when the caller's collapse rule says so.
//! - [`ResponsiveGrid`]: a wrapping row of equal-width items whose column
//!   count and item width come from [`grid_columns`].
//!
//! `Stack`, `Cluster` and `ResponsiveGrid` *are* a `div` (they forward
//! [`Element`] to it), so they take `.id(..)`, `.role(..)`, listeners, any
//! [`Styled`] call and children exactly like one; styles applied later win
//! over their defaults. They render no extra element and carry no role: a
//! container that is a landmark or list still sets its own role and name.
//!
//! Sizes are inputs (tokens chosen by the caller), never constants here.
//! `ResponsiveGrid` takes its width from the caller because GPUI's
//! `container_query` cannot size to its content, and a grid's height is its
//! content; a pane-level, container-driven width arrives with size classes.

use gpui::{prelude::*, *};

/// Cross-axis placement of a [`Stack`]'s or [`Cluster`]'s children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// GPUI's default: children fill the cross axis.
    #[default]
    Stretch,
    Start,
    Center,
    End,
    /// First text baselines line up (rows that mix sizes of text).
    Baseline,
}

/// Main-axis distribution of a [`Stack`]'s or [`Cluster`]'s children.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    /// First and last child at the edges, free space between the others.
    Between,
}

fn align(base: Div, align: Align) -> Div {
    match align {
        Align::Stretch => base.items_stretch(),
        Align::Start => base.items_start(),
        Align::Center => base.items_center(),
        Align::End => base.items_end(),
        Align::Baseline => base.items_baseline(),
    }
}

fn justify(base: Div, justify: Justify) -> Div {
    match justify {
        Justify::Start => base.justify_start(),
        Justify::Center => base.justify_center(),
        Justify::End => base.justify_end(),
        Justify::Between => base.justify_between(),
    }
}

/// Forwards `Element`, `Styled`, `ParentElement` and `InteractiveElement` of a
/// `{ base: Div }` builder to its div, so the builder is a div in the tree
/// (same layout, hit-testing and accessibility node, no wrapper). Every
/// `Element` method `Div` overrides must be forwarded here.
macro_rules! div_like {
    ($ty:ty) => {
        impl Element for $ty {
            type RequestLayoutState = <Div as Element>::RequestLayoutState;
            type PrepaintState = <Div as Element>::PrepaintState;

            fn id(&self) -> Option<ElementId> {
                Element::id(&self.base)
            }

            fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
                Element::source_location(&self.base)
            }

            fn a11y_role(&self) -> Option<Role> {
                Element::a11y_role(&self.base)
            }

            fn write_a11y_info(&self, node: &mut accesskit::Node) {
                Element::write_a11y_info(&self.base, node)
            }

            fn a11y_synthetic_children(
                &mut self,
                prepaint: &mut Self::PrepaintState,
                builder: &mut A11ySubtreeBuilder,
            ) {
                Element::a11y_synthetic_children(&mut self.base, prepaint, builder)
            }

            fn request_layout(
                &mut self,
                id: Option<&GlobalElementId>,
                inspector_id: Option<&InspectorElementId>,
                window: &mut Window,
                cx: &mut App,
            ) -> (LayoutId, Self::RequestLayoutState) {
                Element::request_layout(&mut self.base, id, inspector_id, window, cx)
            }

            fn prepaint(
                &mut self,
                id: Option<&GlobalElementId>,
                inspector_id: Option<&InspectorElementId>,
                bounds: Bounds<Pixels>,
                state: &mut Self::RequestLayoutState,
                window: &mut Window,
                cx: &mut App,
            ) -> Self::PrepaintState {
                Element::prepaint(&mut self.base, id, inspector_id, bounds, state, window, cx)
            }

            fn paint(
                &mut self,
                id: Option<&GlobalElementId>,
                inspector_id: Option<&InspectorElementId>,
                bounds: Bounds<Pixels>,
                state: &mut Self::RequestLayoutState,
                prepaint: &mut Self::PrepaintState,
                window: &mut Window,
                cx: &mut App,
            ) {
                Element::paint(
                    &mut self.base,
                    id,
                    inspector_id,
                    bounds,
                    state,
                    prepaint,
                    window,
                    cx,
                )
            }
        }

        impl IntoElement for $ty {
            type Element = Self;

            fn into_element(self) -> Self::Element {
                self
            }
        }

        impl Styled for $ty {
            fn style(&mut self) -> &mut StyleRefinement {
                self.base.style()
            }
        }

        impl ParentElement for $ty {
            fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
                self.base.extend(elements);
            }
        }

        impl InteractiveElement for $ty {
            fn interactivity(&mut self) -> &mut Interactivity {
                self.base.interactivity()
            }
        }
    };
}

/// A flex line: children one after another along `axis`, `gap` apart.
///
/// ```ignore
/// Stack::vertical(space::S8)
///     .child(title)
///     .child(Stack::horizontal(space::S6).align(Align::Center).children(badges))
/// ```
pub struct Stack {
    base: Div,
}

impl Stack {
    /// Children top to bottom.
    #[track_caller]
    pub fn vertical(gap: Pixels) -> Self {
        Self {
            base: div().flex().flex_col().gap(gap),
        }
    }

    /// Children start to end.
    #[track_caller]
    pub fn horizontal(gap: Pixels) -> Self {
        Self {
            base: div().flex().gap(gap),
        }
    }

    /// Cross-axis placement of the children.
    pub fn align(mut self, value: Align) -> Self {
        self.base = align(self.base, value);
        self
    }

    /// Main-axis distribution of the children.
    pub fn justify(mut self, value: Justify) -> Self {
        self.base = justify(self.base, value);
        self
    }
}

div_like!(Stack);

/// A row that wraps onto new lines: `gap` between items on a line, and
/// between lines unless [`Cluster::row_gap`] sets another.
pub struct Cluster {
    base: Div,
}

impl Cluster {
    #[track_caller]
    pub fn new(gap: Pixels) -> Self {
        Self {
            base: div().flex().flex_wrap().gap(gap),
        }
    }

    /// Gap between wrapped lines.
    pub fn row_gap(mut self, gap: Pixels) -> Self {
        self.base = self.base.gap_y(gap);
        self
    }

    /// Cross-axis placement of the items on each line.
    pub fn align(mut self, value: Align) -> Self {
        self.base = align(self.base, value);
        self
    }

    /// Main-axis distribution of the items on each line.
    pub fn justify(mut self, value: Justify) -> Self {
        self.base = justify(self.base, value);
        self
    }
}

div_like!(Cluster);

/// Which side of the main pane the side panel sits on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidePlacement {
    Start,
    #[default]
    End,
}

/// A main pane that takes the free width, with a fixed-width side panel
/// beside it. When [`Split::collapsed`] is set, the panel stacks below the
/// main pane at full width (above it for [`SidePlacement::Start`]).
///
/// Children go into the main pane, a vertical stack without a gap. Styles
/// apply to the outer flex element, so `.gap(..)` spaces the panes in either
/// form. The collapse rule is the caller's input today (from the window
/// width); it becomes container-driven with size classes.
///
/// ```ignore
/// Split::new(size::ACTION_COLUMN)
///     .gap(space::S24)
///     .collapsed(width < breakpoints::INSPECTOR)
///     .side(inspector)
///     .child(list)
/// ```
#[derive(IntoElement)]
pub struct Split {
    base: Div,
    main: Div,
    side: Option<AnyElement>,
    side_width: Pixels,
    placement: SidePlacement,
    collapsed: bool,
}

impl Split {
    /// A split whose side panel is `side_width` wide.
    #[track_caller]
    pub fn new(side_width: Pixels) -> Self {
        Self {
            base: div().flex(),
            main: div(),
            side: None,
            side_width,
            placement: SidePlacement::End,
            collapsed: false,
        }
    }

    /// The side panel's content.
    pub fn side(mut self, side: impl IntoElement) -> Self {
        self.side = Some(side.into_any_element());
        self
    }

    pub fn placement(mut self, placement: SidePlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Stack the panes instead of placing them side by side.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }
}

impl Styled for Split {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Split {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.main.extend(elements);
    }
}

impl RenderOnce for Split {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let main = self.main.flex().flex_col().min_w_0().min_h_0();
        let (main, side) = if self.collapsed {
            (
                main.w_full(),
                div().w_full().children(self.side).into_any_element(),
            )
        } else {
            (
                main.flex_1(),
                div()
                    .flex_none()
                    .w(self.side_width)
                    .children(self.side)
                    .into_any_element(),
            )
        };
        let base = self.base.when(self.collapsed, |el| el.flex_col());
        match self.placement {
            SidePlacement::Start => base.child(side).child(main),
            SidePlacement::End => base.child(main).child(side),
        }
    }
}

/// How a [`ResponsiveGrid`] sizes its columns: items between `min` and `max`
/// wide, `gap` apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSpec {
    min: Pixels,
    max: Pixels,
    gap: Pixels,
    min_columns: usize,
    whole_pixels: bool,
}

impl GridSpec {
    /// Items between `min` and `max` wide; at least one column; item widths
    /// rounded down to whole pixels.
    pub const fn new(min: Pixels, max: Pixels, gap: Pixels) -> Self {
        Self {
            min,
            max,
            gap,
            min_columns: 1,
            whole_pixels: true,
        }
    }

    /// Items about `preferred` wide: as many columns as fit at that width,
    /// then stretched to fill the row.
    pub const fn preferred(preferred: Pixels, gap: Pixels) -> Self {
        Self::new(preferred, preferred, gap)
    }

    /// Never fewer than `columns`, even if items get narrower than `min`.
    pub const fn min_columns(mut self, columns: usize) -> Self {
        self.min_columns = columns;
        self
    }

    /// Keep the exact fractional item width so rows end flush with the edge.
    pub const fn fractional(mut self) -> Self {
        self.whole_pixels = false;
        self
    }

    pub const fn gap(&self) -> Pixels {
        self.gap
    }
}

/// Column count and item width of an equal-width grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridColumns {
    pub cols: usize,
    pub item: Pixels,
}

/// The fewest columns whose items are no wider than `spec.max`, but never so
/// many that items get narrower than `spec.min` (`min` wins when the two
/// conflict), and never fewer than `spec.min_columns`. Items then share
/// `width` exactly, minus the gaps, at least 1 px each.
pub fn grid_columns(width: Pixels, spec: GridSpec) -> GridColumns {
    let (a, lo, hi, g) = (
        f32::from(width),
        f32::from(spec.min),
        f32::from(spec.max),
        f32::from(spec.gap),
    );
    let most = (((a + g) / (lo + g)).floor() as usize).max(1);
    let fewest = (((a + g) / (hi + g)).ceil() as usize).max(1);
    let cols = fewest.min(most).max(spec.min_columns);
    let item = (a - g * (cols as f32 - 1.)) / cols as f32;
    let item = if spec.whole_pixels {
        item.floor()
    } else {
        item
    };
    GridColumns {
        cols,
        item: px(item.max(1.)),
    }
}

/// A wrapping row of equal-width items laid out for `width`. Read
/// [`ResponsiveGrid::item_width`] to size each item and
/// [`ResponsiveGrid::columns`] for row-based limits ("two rows, then Show
/// all"); the grid itself fills its parent's width.
///
/// ```ignore
/// let grid = ResponsiveGrid::new(width, GridSpec::new(min, max, space::S12));
/// let item = grid.item_width();
/// grid.row_gap(space::S16).children(cards.map(|c| card(c).w(item)))
/// ```
pub struct ResponsiveGrid {
    base: Div,
    fit: GridColumns,
}

impl ResponsiveGrid {
    #[track_caller]
    pub fn new(width: Pixels, spec: GridSpec) -> Self {
        Self {
            base: div().w_full().flex().flex_wrap().gap(spec.gap()),
            fit: grid_columns(width, spec),
        }
    }

    /// Gap between rows; the column gap by default.
    pub fn row_gap(mut self, gap: Pixels) -> Self {
        self.base = self.base.gap_y(gap);
        self
    }

    pub fn columns(&self) -> usize {
        self.fit.cols
    }

    pub fn item_width(&self) -> Pixels {
        self.fit.item
    }

    pub fn fit(&self) -> GridColumns {
        self.fit
    }
}

div_like!(ResponsiveGrid);

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    /// The Browse poster grid before `grid_columns` (`browse.rs` `columns`),
    /// on the width inside the page insets.
    fn legacy_browse(available: f32, preferred: f32, gap: f32) -> (usize, f32) {
        let count = ((available + gap) / (preferred + gap)).floor().max(2.) as usize;
        (
            count,
            ((available - (count - 1) as f32 * gap) / count as f32).max(1.),
        )
    }

    /// Detail's `fit_grid` before `grid_columns` (also the episode grid).
    fn legacy_fit(a: f32, lo: f32, hi: f32, g: f32) -> (usize, f32) {
        let most = (((a + g) / (lo + g)).floor() as usize).max(1);
        let fewest = (((a + g) / (hi + g)).ceil() as usize).max(1);
        let cols = fewest.min(most);
        let tile = ((a - g * (cols as f32 - 1.)) / cols as f32).floor().max(1.);
        (cols, tile)
    }

    fn widths() -> impl Iterator<Item = f32> {
        (0..=16_000).map(|w| w as f32 * 0.25)
    }

    #[test]
    fn matches_the_browse_poster_grid_bit_for_bit() {
        for preferred in [140., 172., 212.] {
            let spec = GridSpec::preferred(px(preferred), px(12.))
                .min_columns(2)
                .fractional();
            for w in widths() {
                let got = grid_columns(px(w), spec);
                let (cols, item) = legacy_browse(w, preferred, 12.);
                assert_eq!(got.cols, cols, "{preferred} @ {w}");
                assert_eq!(f32::from(got.item).to_bits(), item.to_bits(), "{w}");
            }
        }
    }

    #[test]
    fn matches_the_bounded_tile_grids_bit_for_bit() {
        // (min, max, gap) of the episode, season, similar, cast and fact grids.
        let tracks = [
            (280., 360., 16.),
            (184., 300., 12.),
            (140., 200., 14.),
            (112., 160., 12.),
            (200., 340., 24.),
        ];
        for (lo, hi, g) in tracks {
            let spec = GridSpec::new(px(lo), px(hi), px(g));
            for w in widths() {
                let got = grid_columns(px(w), spec);
                let (cols, item) = legacy_fit(w, lo, hi, g);
                assert_eq!(got.cols, cols, "{lo}..{hi} @ {w}");
                assert_eq!(f32::from(got.item).to_bits(), item.to_bits(), "{w}");
            }
        }
    }

    #[test]
    fn items_fill_the_row_within_bounds() {
        let spec = GridSpec::new(px(140.), px(200.), px(14.));
        for (w, cols) in [(496., 3), (920., 5), (1224., 6), (1680., 8)] {
            let GridColumns { cols: c, item } = grid_columns(px(w), spec);
            assert_eq!(c, cols, "{w}");
            assert!(item >= px(140.) && item <= px(200.), "{w}: {item:?}");
            let used = item * c as f32 + px(14.) * (c as f32 - 1.);
            assert!(used <= px(w) && used > px(w - c as f32), "{w}");
        }
        // The minimum wins over the maximum; the column floor wins over both.
        assert_eq!(grid_columns(px(100.), spec).cols, 1);
        assert_eq!(grid_columns(px(100.), spec.min_columns(2)).cols, 2);
        assert_eq!(grid_columns(px(0.), spec.min_columns(3)).item, px(1.));
    }
}
