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
//!   A trigger anchors its overlay as the parent, and every such overlay
//!   opens `layout::overlay::GAP` away from it.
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
        lighting, palette, radius,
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
    /// The content's size, capped to the room it got: its own size when it
    /// fits, otherwise the space on its side (main axis) or inside the limits
    /// (cross axis). Content shrinks to it and scrolls.
    pub size: Size<Pixels>,
}

/// Place `content` against `anchor` inside `limits` (window coordinates).
///
/// The content sits `offset` away from the anchor on `placement.side`, so it
/// never covers its trigger. When it is longer than the room on that side, it
/// moves to the opposite side only when that side has clearly more room
/// (`layout::overlay::FLIP_ROOM_RATIO` times as much); on the side it takes,
/// its length is capped to the room there. Across the side, it is capped to
/// the limits, a `Start` or `End` alignment that does not fit swaps to the
/// anchor's other edge when that fits, and it is then clamped into `limits`.
pub fn place(
    anchor: Bounds<Pixels>,
    content: Size<Pixels>,
    limits: Bounds<Pixels>,
    placement: Placement,
    offset: Pixels,
) -> Placed {
    let room = |side: Side| {
        match side {
            Side::Bottom => limits.bottom() - anchor.bottom() - offset,
            Side::Top => anchor.top() - offset - limits.top(),
            Side::End => limits.right() - anchor.right() - offset,
            Side::Start => anchor.left() - offset - limits.left(),
        }
        .max(Pixels::ZERO)
    };
    let length = |size: Size<Pixels>, side: Side| {
        if side.is_vertical() {
            size.height
        } else {
            size.width
        }
    };
    let preferred = placement.side;
    let side = if length(content, preferred) > room(preferred)
        && room(preferred.opposite()) >= room(preferred) * layout::overlay::FLIP_ROOM_RATIO
    {
        preferred.opposite()
    } else {
        preferred
    };
    let fitted = if side.is_vertical() {
        size(
            content.width.min(limits.size.width),
            content.height.min(room(side)),
        )
    } else {
        size(
            content.width.min(room(side)),
            content.height.min(limits.size.height),
        )
    };
    let main = match side {
        Side::Bottom => anchor.bottom() + offset,
        Side::Top => anchor.top() - offset - fitted.height,
        Side::End => anchor.right() + offset,
        Side::Start => anchor.left() - offset - fitted.width,
    };
    // Along the side: a Start or End alignment that would leave the limits
    // swaps to the anchor's other edge when that one fits, so the content
    // still lines up with an edge of its trigger instead of being clamped
    // to a position that matches neither.
    let along = |start: Pixels, end: Pixels, length: Pixels, low: Pixels, high: Pixels| {
        let at = |align: Alignment| match align {
            Alignment::Start => start,
            Alignment::Center => start + (end - start - length) / 2.,
            Alignment::End => end - length,
        };
        let fits = |position: Pixels| position >= low && position + length <= high;
        let preferred = at(placement.align);
        let other = match placement.align {
            Alignment::Start => at(Alignment::End),
            Alignment::End => at(Alignment::Start),
            Alignment::Center => preferred,
        };
        if !fits(preferred) && fits(other) {
            other
        } else {
            preferred
        }
    };
    let (x, y) = if side.is_vertical() {
        (
            along(
                anchor.left(),
                anchor.right(),
                fitted.width,
                limits.left(),
                limits.right(),
            ),
            main,
        )
    } else {
        (
            main,
            along(
                anchor.top(),
                anchor.bottom(),
                fitted.height,
                limits.top(),
                limits.bottom(),
            ),
        )
    };
    Placed {
        origin: point(
            clamp_span(x, fitted.width, limits.left(), limits.right()),
            clamp_span(y, fitted.height, limits.top(), limits.bottom()),
        ),
        side,
        size: fitted,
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
    let surface = div().bg(p.surface_3);
    let light = lighting::stack([lighting::rim_strong(p), lighting::lift_3(p)]);
    match presentation {
        Presentation::Anchored => surface.rounded(radius::POPOVER).shadow(light),
        Presentation::BottomSheet => surface
            .w_full()
            .max_h(
                (window.viewport_size().height - layout::overlay::SHEET_TOP_CLEARANCE)
                    .max(Pixels::ZERO),
            )
            .rounded_t(radius::SHEET)
            .shadow(light),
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

    /// Distance from a point anchor (default `layout::overlay::GAP`), for
    /// an overlay that does not hang off a trigger: zero at the pointer, or
    /// a clearance from a corner of the chrome. Overlays anchored to their
    /// trigger ([`Anchored::parent`]) always keep `GAP`, so every trigger
    /// opens its overlay at the same distance.
    pub fn offset(mut self, offset: Pixels) -> Self {
        debug_assert!(
            matches!(self.anchor, AnchorTo::Point(_)),
            "a trigger-anchored overlay keeps layout::overlay::GAP"
        );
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
        let (target, offset, children) = match self.presentation {
            Presentation::Anchored => (Target::Anchor(self.anchor), self.offset, self.children),
            Presentation::BottomSheet => (
                Target::Window,
                Pixels::ZERO,
                vec![sheet_frame(self.id, self.children, window, cx).into_any_element()],
            ),
        };
        // The content's frame: as large as its content, never larger than
        // the size it is laid out in (the room `place` gave it), so a
        // scrolling child shrinks to the room instead of overflowing it.
        let content = div()
            .flex()
            .flex_col()
            .max_w(relative(1.))
            .max_h(relative(1.))
            .children(children)
            .into_any_element();
        let layer = AnchoredLayer {
            target,
            placement: self.placement,
            offset,
            content,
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

/// The element behind [`Anchored`]: takes no space where it is declared,
/// then in prepaint lays its content out on its own at its natural size,
/// [`place`]s it against the anchor (whose bounds are known by then), lays it
/// out again in the capped size when it got less room, and prepaints it at
/// the placed origin.
struct AnchoredLayer {
    target: Target,
    placement: Placement,
    offset: Pixels,
    content: AnyElement,
}

impl IntoElement for AnchoredLayer {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for AnchoredLayer {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        let style = match self.target {
            // A frame that fills the parent: its bounds are the anchor.
            Target::Anchor(AnchorTo::Parent) => Style {
                position: Position::Absolute,
                inset: Edges::all(Pixels::ZERO.into()),
                ..Style::default()
            },
            Target::Anchor(AnchorTo::Point(_)) | Target::Window => Style {
                position: Position::Absolute,
                size: size(Pixels::ZERO.into(), Pixels::ZERO.into()),
                ..Style::default()
            },
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let natural = self.content.layout_as_root(
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
            window,
            cx,
        );
        let (origin, fitted) = match self.target {
            Target::Window => (Point::default(), natural),
            Target::Anchor(anchor) => {
                let anchor = match anchor {
                    AnchorTo::Parent => bounds,
                    AnchorTo::Point(position) => Bounds::new(position, Size::default()),
                };
                let limits = limits(
                    window.viewport_size(),
                    window.client_inset().unwrap_or(Pixels::ZERO),
                );
                let placed = place(anchor, natural, limits, self.placement, self.offset);
                (placed.origin, placed.size)
            }
        };
        if fitted != natural {
            self.content.layout_as_root(
                size(
                    AvailableSpace::Definite(fitted.width),
                    AvailableSpace::Definite(fitted.height),
                ),
                window,
                cx,
            );
        }
        let origin = point(origin.x.round(), origin.y.round());
        self.content.prepaint_at(origin, window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.content.paint(window, cx);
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
            assert_eq!(
                placed,
                Placed {
                    origin,
                    side,
                    size: content
                },
                "{side:?} {align:?}"
            );
        }
    }

    #[test]
    fn flips_only_to_a_side_with_clearly_more_room() {
        let content = size(px(200.), px(150.));
        // Near the bottom: 56 px below, 486 above.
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
        assert_eq!(placed.size, content);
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
    }

    #[test]
    fn caps_to_the_room_below_instead_of_covering_the_trigger() {
        // 306 px below, 236 above: stays below, GAP under the trigger, and
        // is cut to the room (it scrolls).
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
        assert_eq!(placed.origin, at(100., 286.));
        assert_eq!(placed.size, size(px(200.), px(306.)));
        // Somewhat more room above is not enough to flip: 240 below, 320 above.
        let trigger = rect(100., 334., 80., 12.);
        let placed = place(
            trigger,
            size(px(200.), px(500.)),
            window_limits(),
            Placement::BOTTOM_START,
            px(6.),
        );
        assert_eq!(placed.side, Side::Bottom);
        assert_eq!(placed.size.height, px(240.));
        // Wider than the window: capped to the limits.
        let placed = place(
            middle,
            size(px(1000.), px(100.)),
            window_limits(),
            Placement::BOTTOM_START,
            px(6.),
        );
        assert_eq!(placed.size.width, px(WINDOW.0) - MARGIN * 2.);
        assert_eq!(placed.origin.x, MARGIN);
    }

    #[test]
    fn swaps_to_the_other_edge_of_the_anchor_when_that_fits() {
        let content = size(px(300.), px(100.));
        // A start-aligned select near the right edge lines up with its
        // right edge instead of sliding to a position matching neither.
        let right = rect(600., 100., 160., 32.);
        let placed = place(
            right,
            content,
            window_limits(),
            Placement::BOTTOM_START,
            px(6.),
        );
        assert_eq!(placed.origin, at(460., 138.));
        // End-aligned to a trigger near the left edge: its left edge.
        let left = rect(10., 100., 40., 30.);
        let placed = place(
            left,
            content,
            window_limits(),
            Placement::BOTTOM_END,
            px(6.),
        );
        assert_eq!(placed.origin.x, px(10.));
        // A pointer near the right edge: the menu opens to its left.
        let pointer = Bounds::new(at(700., 100.), Size::default());
        let placed = place(
            pointer,
            content,
            window_limits(),
            Placement::BOTTOM_START,
            Pixels::ZERO,
        );
        assert_eq!(placed.origin, at(400., 100.));
    }

    #[test]
    fn clamps_the_cross_axis_into_the_margin() {
        let content = size(px(300.), px(100.));
        // Neither edge fits (a pointer near both window edges): slide in.
        let narrow = Bounds {
            origin: point(MARGIN, MARGIN),
            size: size(px(400.), px(584.)),
        };
        let pointer = Bounds::new(at(200., 100.), Size::default());
        let placed = place(
            pointer,
            content,
            narrow,
            Placement::BOTTOM_START,
            Pixels::ZERO,
        );
        assert_eq!(placed.origin, at(108., 100.));
        // End-aligned to a trigger at the left edge: slide right.
        let trigger = rect(2., 100., 40., 30.);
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

    #[test]
    fn every_anchor_defaults_to_the_overlay_gap() {
        assert_eq!(Anchored::parent("a").offset, layout::overlay::GAP);
        assert_eq!(
            Anchored::point("b", point(px(1.), px(1.))).offset,
            layout::overlay::GAP
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "keeps layout::overlay::GAP")]
    fn a_trigger_anchored_overlay_cannot_pick_its_own_gap() {
        let _ = Anchored::parent("a").offset(Pixels::ZERO);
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
    fn point_anchor_near_the_right_edge_opens_to_its_left(cx: &mut TestAppContext) {
        let window = open(
            cx,
            Bounds::new(point(px(100.), px(100.)), size(px(80.), px(30.))),
        );
        let panel = bounds(cx, window, "point-panel");
        assert_eq!(panel.origin, point(px(700.) - px(300.), px(100.)));
    }

    /// A trigger in the middle of the window with a scrolling panel taller
    /// than the room below it.
    struct TallFixture;
    impl Render for TallFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .absolute()
                    .left(px(100.))
                    .top(px(250.))
                    .w(px(80.))
                    .h(px(30.))
                    .child(
                        Anchored::parent("tall").child(
                            div()
                                .id("tall-panel")
                                .debug_selector(|| "tall-panel".into())
                                .overflow_y_scroll()
                                .child(div().w(px(200.)).h(px(400.))),
                        ),
                    ),
            )
        }
    }

    #[gpui::test]
    fn a_tall_panel_stays_below_its_trigger_and_scrolls(cx: &mut TestAppContext) {
        cx.update(theme::init);
        let window = cx.add_window(|_, _| TallFixture);
        cx.simulate_window_resize(window.into(), size(px(800.), px(600.)));
        cx.run_until_parked();
        let panel = VisualTestContext::from_window(window.into(), cx)
            .debug_bounds("tall-panel")
            .expect("panel bounds");
        assert_eq!(panel.origin, point(px(100.), px(286.)), "GAP below");
        assert_eq!(
            panel.size,
            size(px(200.), px(600.) - MARGIN - px(286.)),
            "capped to the room below"
        );
    }

    /// A 380 px wide content (`max_w_full`) in a padded panel, in a window
    /// narrower than that.
    struct WideFixture;
    impl Render for WideFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .absolute()
                    .left(px(20.))
                    .top(px(100.))
                    .w(px(80.))
                    .h(px(30.))
                    .child(
                        Anchored::parent("wide").child(
                            div()
                                .id("wide-panel")
                                .debug_selector(|| "wide-panel".into())
                                .overflow_y_scroll()
                                .p(px(12.))
                                .child(
                                    div()
                                        .debug_selector(|| "wide-content".into())
                                        .w(px(380.))
                                        .max_w_full()
                                        .h(px(40.)),
                                ),
                        ),
                    ),
            )
        }
    }

    #[gpui::test]
    fn a_wide_panel_fits_the_window_width(cx: &mut TestAppContext) {
        cx.update(theme::init);
        let window = cx.add_window(|_, _| WideFixture);
        cx.simulate_window_resize(window.into(), size(px(390.), px(600.)));
        cx.run_until_parked();
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        let panel = visual.debug_bounds("wide-panel").expect("panel bounds");
        assert_eq!(panel.origin.x, MARGIN);
        assert_eq!(panel.size.width, px(390.) - MARGIN * 2.);
        let content = visual.debug_bounds("wide-content").expect("content bounds");
        assert_eq!(content.size.width, px(390.) - MARGIN * 2. - px(24.));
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
