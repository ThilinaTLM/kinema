//! Floating layers: [`Anchored`] places one against an anchor, and
//! [`Presentation`] decides between that and a bottom sheet.
//!
//! - **Placement is logical.** A [`Placement`] is a [`Side`] of the anchor and
//!   an [`Alignment`] along that side. [`place`] is the one rule for every
//!   overlay: it puts the content on the preferred side, moves it to the
//!   opposite side when only that one fits, and clamps it into the window
//!   minus `layout::overlay::MARGIN`. `Start` and `End` are left and right
//!   (GPUI has no right-to-left layout).
//! - **The anchor** is the parent element ([`Anchored::parent`], its bounds in
//!   the same frame, with no measuring lag) or a window point
//!   ([`Anchored::point`]: a pointer position or a corner of the chrome).
//! - **Layers.** The overlay is deferred: it paints and hit-tests above the
//!   window content, popovers below menus ([`Layer`]), so a select inside a
//!   popover opens above it.
//! - **Size.** Content limits itself to [`max_size`] (the window minus the
//!   margin on each side), so a long menu scrolls instead of leaving the window.
//! - **Presentation.** [`presentation_for`] picks [`Presentation::BottomSheet`]
//!   for compact widths at touch density and [`Presentation::Anchored`]
//!   otherwise, so desktop is always anchored. A bottom sheet fills the window
//!   width at its bottom edge over a dimming scrim; content draws its surface
//!   with [`surface`] for either presentation.
//!
//! The content owns its lifecycle and focus: `Presence` plays the enter and
//! exit, and Esc or a press outside (the scrim included) dismisses it and
//! returns focus to the trigger. The bottom sheet adds a Tab trap: Tab and
//! Shift-Tab wrap inside it, and content without tab stops (a menu) keeps
//! focus. The trap intercepts the keystroke before key bindings, so it also
//! holds in windows that bind Tab to a focus action.
//!
//! Accessibility: `Anchored` adds no role or name; the content carries them
//! (`Role::Dialog` for a popover, `Role::Menu` for a menu). The scrim is
//! inert and unnamed; pressing it is an outside press.
//!
//! There is no per-window overlay host. Every overlay already restores focus
//! itself (to the element that held it when it opened) and keeps its
//! `Presence` beside the state that opens it; GPUI's deferred layers already
//! give window-wide paint order and hit testing. A host would add one more
//! mount point per window and a global registry of open overlays, while the
//! only cross-overlay rule today (one open context menu per window) is kept
//! by the menu's own registry.
use crate::{
    ui::motion::{AnimateExt, transition::CROSSFADE},
    ui::theme::{
        self, Density,
        layout::{self, SizeClass, overlay::MARGIN},
        lighting, palette, radius, size,
    },
};
use gpui::{prelude::*, *};

/// The side of the anchor the content sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    /// Left of the anchor.
    Start,
    /// Right of the anchor.
    End,
}

impl Side {
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Start => Self::End,
            Self::End => Self::Start,
        }
    }

    const fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// Which edge of the anchor the content lines up with, along its side: the
/// left or right edge for `Top`/`Bottom`, the top or bottom edge for
/// `Start`/`End`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
}

/// Where content goes relative to its anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub side: Side,
    pub align: Alignment,
}

impl Placement {
    /// Below, left edges aligned (menus at the pointer, selects, popovers).
    pub const BOTTOM_START: Self = Self::new(Side::Bottom, Alignment::Start);
    /// Below, right edges aligned (triggers near the right window edge).
    pub const BOTTOM_END: Self = Self::new(Side::Bottom, Alignment::End);
    /// Above, right edges aligned (menus over a bottom dock).
    pub const TOP_END: Self = Self::new(Side::Top, Alignment::End);

    pub const fn new(side: Side, align: Alignment) -> Self {
        Self { side, align }
    }
}

/// The content's origin, and the side it ended up on after a flip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub origin: Point<Pixels>,
    pub side: Side,
}

/// Place `content` against `anchor` inside `limits` (window coordinates).
///
/// The content sits `offset` away from the anchor on `placement.side`. If it
/// does not fit there but fits on the opposite side, it flips. It is then
/// clamped into `limits` on both axes; content larger than the limits keeps
/// its start (left or top) edge inside.
pub fn place(
    anchor: Bounds<Pixels>,
    content: Size<Pixels>,
    limits: Bounds<Pixels>,
    placement: Placement,
    offset: Pixels,
) -> Placed {
    let main = |side: Side| match side {
        Side::Bottom => anchor.bottom() + offset,
        Side::Top => anchor.top() - offset - content.height,
        Side::End => anchor.right() + offset,
        Side::Start => anchor.left() - offset - content.width,
    };
    let fits = |side: Side| {
        let start = main(side);
        match side {
            Side::Bottom => start + content.height <= limits.bottom(),
            Side::Top => start >= limits.top(),
            Side::End => start + content.width <= limits.right(),
            Side::Start => start >= limits.left(),
        }
    };
    let side = placement.side;
    let side = if !fits(side) && fits(side.opposite()) {
        side.opposite()
    } else {
        side
    };
    let along = |start: Pixels, end: Pixels, length: Pixels| match placement.align {
        Alignment::Start => start,
        Alignment::Center => start + (end - start - length) / 2.,
        Alignment::End => end - length,
    };
    let (x, y) = if side.is_vertical() {
        (
            along(anchor.left(), anchor.right(), content.width),
            main(side),
        )
    } else {
        (
            main(side),
            along(anchor.top(), anchor.bottom(), content.height),
        )
    };
    Placed {
        origin: point(
            clamp_span(x, content.width, limits.left(), limits.right()),
            clamp_span(y, content.height, limits.top(), limits.bottom()),
        ),
        side,
    }
}

/// Move a span of `length` at `start` inside `low..high`, favouring `low`.
fn clamp_span(start: Pixels, length: Pixels, low: Pixels, high: Pixels) -> Pixels {
    let start = if start + length > high {
        high - length
    } else {
        start
    };
    start.max(low)
}

/// The area overlays stay inside: the viewport minus the margin (and the
/// window's client-side decoration inset) on every side.
pub fn limits(viewport: Size<Pixels>, client_inset: Pixels) -> Bounds<Pixels> {
    let edge = MARGIN + client_inset;
    Bounds {
        origin: point(edge, edge),
        size: size(
            (viewport.width - edge * 2.).max(Pixels::ZERO),
            (viewport.height - edge * 2.).max(Pixels::ZERO),
        ),
    }
}

/// Largest size of anchored content: the viewport minus the margin on each
/// side. Content applies it as `max_w`/`max_h` and scrolls beyond it.
pub fn max_size(viewport: Size<Pixels>) -> Size<Pixels> {
    size(
        (viewport.width - MARGIN * 2.).max(Pixels::ZERO),
        (viewport.height - MARGIN * 2.).max(Pixels::ZERO),
    )
}

/// How a menu or popover is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    /// Floating next to its trigger ([`Anchored`]).
    #[default]
    Anchored,
    /// Full width at the bottom of the window over a scrim.
    BottomSheet,
}

/// The presentation for a window of `class` at `density`: a bottom sheet on
/// compact widths with touch input, anchored everywhere else (pointer and TV
/// keep anchored menus at every width).
pub fn presentation_for(class: SizeClass, density: Density) -> Presentation {
    if class.is_compact() && density == Density::Touch {
        Presentation::BottomSheet
    } else {
        Presentation::Anchored
    }
}

/// [`presentation_for`] the window's class and the active density.
pub fn presentation(window: &Window, cx: &App) -> Presentation {
    presentation_for(layout::window_class(window), theme::density(cx))
}

/// The surface of overlay content: an opaque `popover` card for
/// [`Presentation::Anchored`], a full-width sheet with a rounded top for
/// [`Presentation::BottomSheet`] (never taller than the window minus
/// `layout::overlay::SHEET_TOP_CLEARANCE`). Callers add padding and content.
pub fn surface(presentation: Presentation, window: &Window, cx: &App) -> Div {
    let p = palette(cx);
    let surface = div().bg(p.surface_3).border_color(p.separator);
    match presentation {
        Presentation::Anchored => surface
            .rounded(radius::POPOVER)
            .border(size::HAIRLINE)
            .shadow(lighting::lift_3(p)),
        Presentation::BottomSheet => surface
            .w_full()
            .max_h(
                (window.viewport_size().height - layout::overlay::SHEET_TOP_CLEARANCE)
                    .max(Pixels::ZERO),
            )
            .rounded_t(radius::POPOVER)
            .border_t(size::HAIRLINE)
            .shadow(lighting::lift_3(p)),
    }
}

/// What an [`Anchored`] overlay is placed against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnchorTo {
    /// The bounds of the element the overlay is a child of.
    Parent,
    /// A point in window coordinates (an empty anchor rectangle).
    Point(Point<Pixels>),
}

/// Paint order of deferred overlays; higher layers draw above lower ones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layer {
    /// Popovers: below menus, so a select inside a popover opens above it.
    Popover,
    /// Menus and selects.
    #[default]
    Menu,
}

impl Layer {
    const fn priority(self) -> usize {
        match self {
            Self::Popover => 5,
            Self::Menu => 10,
        }
    }
}

/// A deferred floating layer placed with [`place`], or shown as a bottom
/// sheet for [`Presentation::BottomSheet`].
///
/// ```ignore
/// div().relative().child(trigger).child(
///     Anchored::parent("sort-menu")
///         .placement(Placement::BOTTOM_END)
///         .presentation(menu.read(cx).presentation())
///         .child(menu),
/// )
/// ```
///
/// Put one child in it. A parent-anchored overlay measures its parent, so
/// that parent should hug the trigger. The content keeps the width it would
/// have with nothing around it, and limits itself with [`max_size`].
#[derive(IntoElement)]
pub struct Anchored {
    id: ElementId,
    anchor: AnchorTo,
    placement: Placement,
    offset: Pixels,
    layer: Layer,
    presentation: Presentation,
    children: Vec<AnyElement>,
}

impl Anchored {
    /// Anchored to the bounds of the element it is a child of.
    pub fn parent(id: impl Into<ElementId>) -> Self {
        Self::new(id, AnchorTo::Parent)
    }

    /// Anchored to a point in window coordinates.
    pub fn point(id: impl Into<ElementId>, position: Point<Pixels>) -> Self {
        Self::new(id, AnchorTo::Point(position))
    }

    fn new(id: impl Into<ElementId>, anchor: AnchorTo) -> Self {
        Self {
            id: id.into(),
            anchor,
            placement: Placement::BOTTOM_START,
            offset: layout::overlay::GAP,
            layer: Layer::default(),
            presentation: Presentation::default(),
            children: Vec::new(),
        }
    }

    /// Side and alignment (default [`Placement::BOTTOM_START`]).
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Distance from the anchor (default `layout::overlay::GAP`).
    pub fn offset(mut self, offset: Pixels) -> Self {
        self.offset = offset;
        self
    }

    /// Paint order (default [`Layer::Menu`]).
    pub fn layer(mut self, layer: Layer) -> Self {
        self.layer = layer;
        self
    }

    /// Anchored (default) or a bottom sheet; ask [`presentation`] or let the
    /// content (`Menu::presentation`) decide.
    pub fn presentation(mut self, presentation: Presentation) -> Self {
        self.presentation = presentation;
        self
    }
}

impl ParentElement for Anchored {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Anchored {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let layer = match self.presentation {
            Presentation::Anchored => AnchoredLayer {
                target: Target::Anchor(self.anchor),
                placement: self.placement,
                offset: self.offset,
                children: self.children,
            },
            Presentation::BottomSheet => AnchoredLayer {
                target: Target::Window,
                placement: self.placement,
                offset: Pixels::ZERO,
                children: vec![sheet_frame(self.id, self.children, window, cx).into_any_element()],
            },
        };
        deferred(layer).priority(self.layer.priority())
    }
}

struct SheetFocus {
    root: FocusHandle,
    end: FocusHandle,
    /// The Tab trap. An interceptor, because it runs before key bindings: a
    /// window that binds Tab to an action would otherwise move focus first.
    /// Dropped with this state when the sheet unmounts.
    _trap: Subscription,
}

/// The window-sized frame of a bottom sheet: a scrim, the content at the
/// bottom edge, and a Tab trap.
fn sheet_frame(
    id: ElementId,
    children: Vec<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let p = *palette(cx);
    let viewport = window.viewport_size();
    let focus = window.use_keyed_state((id.clone(), "sheet-focus"), cx, |_, cx| {
        let root = cx.focus_handle();
        let end = cx.focus_handle();
        let trap = {
            let (root, end) = (root.clone(), end.clone());
            cx.intercept_keystrokes(move |event, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.key == "tab"
                    && !keystroke.modifiers.control
                    && !keystroke.modifiers.alt
                    && !keystroke.modifiers.platform
                    && root.contains_focused(window, cx)
                {
                    cx.stop_propagation();
                    trap_tab(&root, &end, keystroke.modifiers.shift, window, cx);
                }
            })
        };
        SheetFocus {
            root,
            end,
            _trap: trap,
        }
    });
    let (root, end) = {
        let focus = focus.read(cx);
        (focus.root.clone(), focus.end.clone())
    };
    div()
        .id(id)
        .w(viewport.width)
        .h(viewport.height)
        .flex()
        .flex_col()
        .justify_end()
        .track_focus(&root)
        .tab_group()
        .tab_stop(false)
        .child(
            div()
                .id("overlay-scrim")
                .absolute()
                .inset_0()
                .bg(p.backdrop)
                .occlude()
                .animate_enter("overlay-scrim", CROSSFADE, cx),
        )
        .children(children)
        .child(
            div()
                .id("overlay-sheet-end")
                .track_focus(&end)
                .tab_stop(false)
                .size(Pixels::ZERO),
        )
}

/// Move focus to the next (or previous) tab stop inside `root`, wrapping at
/// the ends. Content without tab stops (a menu that holds focus itself) keeps
/// the focus it had.
fn trap_tab(root: &FocusHandle, end: &FocusHandle, back: bool, window: &mut Window, cx: &mut App) {
    let before = window.focused(cx);
    let step = |window: &mut Window, cx: &mut App| {
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
    };
    step(window, cx);
    if root.contains_focused(window, cx) && !root.is_focused(window) {
        return;
    }
    if back {
        end.focus(window, cx);
    } else {
        root.focus(window, cx);
    }
    step(window, cx);
    if root.contains_focused(window, cx) && !root.is_focused(window) && !end.is_focused(window) {
        return;
    }
    match before {
        Some(before) => before.focus(window, cx),
        None => root.focus(window, cx),
    }
}

/// Where the layer's content goes.
#[derive(Clone, Copy)]
enum Target {
    Anchor(AnchorTo),
    /// The window's top-left corner (bottom-sheet frames, sized to the window).
    Window,
}

/// The element behind [`Anchored`]: lays its children out at their own size,
/// then moves them to the placed origin in prepaint.
struct AnchoredLayer {
    target: Target,
    placement: Placement,
    offset: Pixels,
    children: Vec<AnyElement>,
}

struct LayerLayout {
    /// The node the children are laid out in.
    layer: LayoutId,
    children: Vec<LayoutId>,
}

impl IntoElement for AnchoredLayer {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for AnchoredLayer {
    type RequestLayoutState = LayerLayout;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayerLayout) {
        let children = self
            .children
            .iter_mut()
            .map(|child| child.request_layout(window, cx))
            .collect::<Vec<_>>();
        // Like GPUI's `anchored`: an absolute flex node that takes no space.
        let layer = window.request_layout(
            Style {
                position: Position::Absolute,
                display: Display::Flex,
                ..Style::default()
            },
            children.iter().copied(),
            cx,
        );
        let root = match self.target {
            Target::Anchor(AnchorTo::Parent) => {
                // The layer sits in an empty box, so the content sizes as if
                // nothing were around it; that box sits in a frame that fills
                // the parent, whose bounds are the anchor.
                let empty = window.request_layout(
                    Style {
                        position: Position::Absolute,
                        size: size(Pixels::ZERO.into(), Pixels::ZERO.into()),
                        ..Style::default()
                    },
                    [layer],
                    cx,
                );
                window.request_layout(
                    Style {
                        position: Position::Absolute,
                        inset: Edges::all(Pixels::ZERO.into()),
                        ..Style::default()
                    },
                    [empty],
                    cx,
                )
            }
            Target::Anchor(AnchorTo::Point(_)) | Target::Window => layer,
        };
        (root, LayerLayout { layer, children })
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut LayerLayout,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(content) = layout
            .children
            .iter()
            .map(|id| window.layout_bounds(*id))
            .reduce(|all, child| all.union(&child))
        else {
            return;
        };
        let origin = match self.target {
            Target::Window => Point::default(),
            Target::Anchor(anchor) => {
                let anchor = match anchor {
                    AnchorTo::Parent => bounds,
                    AnchorTo::Point(position) => Bounds::new(position, Size::default()),
                };
                let limits = limits(
                    window.viewport_size(),
                    window.client_inset().unwrap_or(Pixels::ZERO),
                );
                place(anchor, content.size, limits, self.placement, self.offset).origin
            }
        };
        let offset = origin - window.layout_bounds(layout.layer).origin;
        let offset = point(offset.x.round(), offset.y.round());
        window.with_element_offset(offset, |window| {
            for child in &mut self.children {
                child.prepaint(window, cx);
            }
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LayerLayout,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        for child in &mut self.children {
            child.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use theme::layout::WidthClass;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }
    const WINDOW: (f32, f32) = (800., 600.);
    fn window_limits() -> Bounds<Pixels> {
        limits(size(px(WINDOW.0), px(WINDOW.1)), Pixels::ZERO)
    }
    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    #[test]
    fn places_on_each_side_with_each_alignment() {
        let trigger = rect(300., 200., 100., 40.);
        let content = size(px(60.), px(30.));
        let cases = [
            (Side::Bottom, Alignment::Start, at(300., 246.)),
            (Side::Bottom, Alignment::Center, at(320., 246.)),
            (Side::Bottom, Alignment::End, at(340., 246.)),
            (Side::Top, Alignment::Start, at(300., 164.)),
            (Side::End, Alignment::Start, at(406., 200.)),
            (Side::End, Alignment::Center, at(406., 205.)),
            (Side::Start, Alignment::End, at(234., 210.)),
        ];
        for (side, align, origin) in cases {
            let placed = place(
                trigger,
                content,
                window_limits(),
                Placement::new(side, align),
                px(6.),
            );
            assert_eq!(placed, Placed { origin, side }, "{side:?} {align:?}");
        }
    }

    #[test]
    fn flips_to_the_opposite_side_only_when_that_fits() {
        let content = size(px(200.), px(150.));
        // Near the bottom: below does not fit, above does.
        let low = rect(100., 500., 80., 30.);
        let placed = place(
            low,
            content,
            window_limits(),
            Placement::BOTTOM_START,
            px(6.),
        );
        assert_eq!(placed.side, Side::Top);
        assert_eq!(placed.origin, at(100., 344.));
        // Near the right edge: End flips to Start.
        let right = rect(700., 100., 40., 40.);
        let placed = place(
            right,
            content,
            window_limits(),
            Placement::new(Side::End, Alignment::Start),
            px(6.),
        );
        assert_eq!(placed.side, Side::Start);
        assert_eq!(placed.origin.x, px(494.));
        // Fits on neither side: stays and is clamped inside the margin.
        let tall = size(px(200.), px(400.));
        let middle = rect(100., 250., 80., 30.);
        let placed = place(
            middle,
            tall,
            window_limits(),
            Placement::BOTTOM_START,
            px(6.),
        );
        assert_eq!(placed.side, Side::Bottom);
        assert_eq!(placed.origin, at(100., 192.));
    }

    #[test]
    fn clamps_the_cross_axis_into_the_margin() {
        let content = size(px(300.), px(100.));
        // A point anchor near the right edge (a pointer): slide left.
        let pointer = Bounds::new(at(700., 100.), Size::default());
        let placed = place(
            pointer,
            content,
            window_limits(),
            Placement::BOTTOM_START,
            Pixels::ZERO,
        );
        assert_eq!(placed.origin, at(492., 100.));
        // End-aligned to a trigger near the left edge: slide right.
        let trigger = rect(10., 100., 40., 30.);
        let placed = place(
            trigger,
            content,
            window_limits(),
            Placement::BOTTOM_END,
            px(6.),
        );
        assert_eq!(placed.origin.x, MARGIN);
        // Wider than the window: the start edge stays inside.
        let wide = size(px(1000.), px(100.));
        let placed = place(
            trigger,
            wide,
            window_limits(),
            Placement::BOTTOM_END,
            px(6.),
        );
        assert_eq!(placed.origin.x, MARGIN);
    }

    #[test]
    fn limits_and_max_size_leave_the_margin() {
        let viewport = size(px(WINDOW.0), px(WINDOW.1));
        assert_eq!(
            max_size(viewport),
            size(px(WINDOW.0) - MARGIN * 2., px(WINDOW.1) - MARGIN * 2.)
        );
        assert_eq!(max_size(size(px(4.), px(4.))), Size::default());
        let inset = limits(viewport, px(10.));
        assert_eq!(inset.origin, point(MARGIN + px(10.), MARGIN + px(10.)));
        assert_eq!(inset.size.width, px(WINDOW.0) - (MARGIN + px(10.)) * 2.);
    }

    #[test]
    fn only_compact_touch_windows_use_bottom_sheets() {
        for width in [
            WidthClass::Compact,
            WidthClass::Medium,
            WidthClass::Expanded,
        ] {
            for compact_height in [false, true] {
                let class = SizeClass {
                    width,
                    compact_height,
                };
                for density in Density::ALL {
                    let sheet = width == WidthClass::Compact && density == Density::Touch;
                    assert_eq!(
                        presentation_for(class, density),
                        if sheet {
                            Presentation::BottomSheet
                        } else {
                            Presentation::Anchored
                        },
                        "{class:?} {density:?}"
                    );
                }
            }
        }
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    use super::*;
    use crate::ui::primitives::{button::Button, popover::Popover};
    use core::prelude::v1::test;
    use gpui::{TestAppContext, VisualTestContext, WindowHandle, px};

    /// A trigger at `trigger`, with a 200 × 150 panel anchored below it, and a
    /// 300 × 100 panel at a window point near the right edge.
    struct Fixture {
        trigger: Bounds<Pixels>,
        point: Point<Pixels>,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .left(self.trigger.origin.x)
                        .top(self.trigger.origin.y)
                        .w(self.trigger.size.width)
                        .h(self.trigger.size.height)
                        .child(
                            Anchored::parent("panel").child(
                                div()
                                    .w(px(200.))
                                    .h(px(150.))
                                    .debug_selector(|| "parent-panel".into()),
                            ),
                        ),
                )
                .child(
                    Anchored::point("point", self.point)
                        .offset(Pixels::ZERO)
                        .child(
                            div()
                                .w(px(300.))
                                .h(px(100.))
                                .debug_selector(|| "point-panel".into()),
                        ),
                )
        }
    }

    fn open(cx: &mut TestAppContext, trigger: Bounds<Pixels>) -> WindowHandle<Fixture> {
        cx.update(theme::init);
        let window = cx.add_window(move |_, _| Fixture {
            trigger,
            point: point(px(700.), px(100.)),
        });
        cx.simulate_window_resize(window.into(), size(px(800.), px(600.)));
        cx.run_until_parked();
        window
    }

    fn bounds(
        cx: &mut TestAppContext,
        window: WindowHandle<Fixture>,
        name: &'static str,
    ) -> Bounds<Pixels> {
        VisualTestContext::from_window(window.into(), cx)
            .debug_bounds(name)
            .expect("panel bounds")
    }

    #[gpui::test]
    fn parent_anchor_places_below_and_flips_near_the_bottom(cx: &mut TestAppContext) {
        let window = open(
            cx,
            Bounds::new(point(px(100.), px(100.)), size(px(80.), px(30.))),
        );
        let panel = bounds(cx, window, "parent-panel");
        assert_eq!(
            panel.origin,
            point(px(100.), px(136.)),
            "GAP below the trigger"
        );
        assert_eq!(
            panel.size,
            size(px(200.), px(150.)),
            "content keeps its size"
        );
        let window = open(
            cx,
            Bounds::new(point(px(100.), px(500.)), size(px(80.), px(30.))),
        );
        let panel = bounds(cx, window, "parent-panel");
        assert_eq!(panel.origin, point(px(100.), px(344.)), "flipped above");
    }

    #[gpui::test]
    fn point_anchor_is_clamped_into_the_margin(cx: &mut TestAppContext) {
        let window = open(
            cx,
            Bounds::new(point(px(100.), px(100.)), size(px(80.), px(30.))),
        );
        let panel = bounds(cx, window, "point-panel");
        assert_eq!(panel.origin, point(px(800.) - MARGIN - px(300.), px(100.)));
    }

    struct SheetFixture;
    impl Render for SheetFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                Popover::new("sheet-popover")
                    .presentation(Presentation::BottomSheet)
                    .trigger(div().child("Open"))
                    .content(
                        div()
                            .debug_selector(|| "sheet-content".into())
                            .child(Button::new("inside-one", "One"))
                            .child(Button::new("inside-two", "Two")),
                    ),
            )
        }
    }

    #[gpui::test]
    fn bottom_sheet_spans_the_bottom_traps_tab_and_returns_focus(cx: &mut TestAppContext) {
        cx.update(|cx| {
            theme::init(cx);
            theme::set_reduce_motion(true, cx);
        });
        let window = cx.add_window(|_, _| SheetFixture);
        cx.simulate_window_resize(window.into(), size(px(360.), px(700.)));
        cx.run_until_parked();
        let trigger = cx
            .update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.focus_next(cx);
                window.focused(cx).expect("trigger focus")
            })
            .unwrap();
        cx.simulate_keystrokes(window.into(), "space");
        cx.run_until_parked();
        let content = VisualTestContext::from_window(window.into(), cx)
            .debug_bounds("sheet-content")
            .expect("sheet content");
        // The content sits inside the popover's padding, in a sheet that
        // spans the window.
        let padding = theme::space::S12;
        assert_eq!(content.left(), padding);
        assert_eq!(content.right(), px(360.) - padding);
        for key in ["tab", "tab", "tab", "shift-tab", "shift-tab", "shift-tab"] {
            cx.simulate_keystrokes(window.into(), key);
            cx.update_window(window.into(), |_, window, cx| {
                assert!(
                    !trigger.is_focused(window) && window.focused(cx).is_some(),
                    "{key}: focus stays in the sheet"
                );
            })
            .unwrap();
        }
        cx.simulate_keystrokes(window.into(), "escape");
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, _| {
            assert!(trigger.is_focused(window), "Esc returns to the trigger");
        })
        .unwrap();
    }
}
