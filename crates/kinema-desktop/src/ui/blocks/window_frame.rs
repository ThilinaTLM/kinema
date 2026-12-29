//! The window frame: Kinema draws its own title bar in the header row.
//!
//! Every Kinema window asks for client-side decorations
//! ([`client_decorated`]). What it gets depends on the platform, and
//! [`frame_kind`] says which:
//!
//! - **Linux, client decorations granted** (Wayland compositors without
//!   server decorations, X11 with a compositor): [`WindowFrame`] draws the
//!   rounded panel, its rim and lift shadow inside a transparent inset that is
//!   also the resize border; the header is the drag region and draws
//!   [`WindowControls`] at its end. Tiled or maximized sides go full-bleed.
//! - **Linux, server decorations** (the window manager refused, or X11
//!   without a compositor): nothing is drawn; the window manager's title bar
//!   stays and the header keeps no window controls, so there is never a
//!   second title bar.
//! - **Windows**: the system title bar is hidden; the header is the caption
//!   (`WindowControlArea::Drag`) and the controls are caption buttons the
//!   platform hit-tests (snap layouts). Unqualified: built, not run natively.
//! - **macOS**: the title bar is transparent and the native traffic lights
//!   stay; the header leaves [`FrameKind::leading_inset`] for them and draws
//!   no controls. Unqualified: built, not run natively.
//!
//! Interactive header controls sit in front of the drag layer and occlude it
//! (see `Toolbar`), so pressing them never starts a window move.
use std::cell::Cell;
use std::rc::Rc;

use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::{Icon, IconName, Pressable},
    ui::theme::{Palette, lighting, metrics, palette, radius},
};
use gpui::{prelude::*, *};

use crate::ui::theme::layout::window_frame::{FRAME_INSET, TRAFFIC_LIGHTS, TRAFFIC_LIGHTS_ORIGIN};

/// How the current window is decorated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// The window manager draws the title bar and borders.
    Native,
    /// Linux client-side decorations; `Tiling` marks full-bleed sides.
    Client(Tiling),
    /// Windows: hidden system caption, our caption buttons.
    Caption,
    /// macOS: transparent title bar with the native traffic lights.
    TrafficLights,
}

impl FrameKind {
    /// Whether the header draws its own minimize / maximize / close.
    pub fn draws_controls(self) -> bool {
        matches!(self, Self::Client(_) | Self::Caption)
    }
    /// Whether the header is the window's title bar (drag region).
    pub fn header_is_titlebar(self) -> bool {
        !matches!(self, Self::Native)
    }
    /// Space at the start of the header kept clear for native controls.
    pub fn leading_inset(self, window: &Window) -> Pixels {
        match self {
            Self::TrafficLights if !window.is_fullscreen() => TRAFFIC_LIGHTS,
            _ => Pixels::ZERO,
        }
    }
    /// Sides that draw the rounded panel edge (not tiled, not maximized).
    fn tiling(self) -> Tiling {
        match self {
            Self::Client(tiling) => tiling,
            _ => Tiling::tiled(),
        }
    }
}

/// Lab only: render a frame kind the session cannot get (Xvfb has no
/// compositor, so X11 falls back to server decorations).
#[cfg(feature = "ui-probe")]
pub struct FrameOverride(pub FrameKind);
#[cfg(feature = "ui-probe")]
impl Global for FrameOverride {}
#[cfg(feature = "ui-probe")]
impl FrameOverride {
    /// `client`, `client-tiled`, `caption`, `traffic-lights` or `native`.
    pub fn parse(name: &str) -> Option<Self> {
        Some(Self(match name {
            "client" => FrameKind::Client(Tiling::default()),
            "client-tiled" => FrameKind::Client(Tiling::tiled()),
            "caption" => FrameKind::Caption,
            "traffic-lights" => FrameKind::TrafficLights,
            "native" => FrameKind::Native,
            _ => return None,
        }))
    }
    /// From `KINEMA_LAB_FRAME`, for drivers that cannot pass flags.
    pub fn from_env() -> Option<Self> {
        std::env::var("KINEMA_LAB_FRAME")
            .ok()
            .and_then(|name| Self::parse(&name))
    }
}

/// The decoration the platform gave this window.
pub fn frame_kind(window: &Window, cx: &App) -> FrameKind {
    #[cfg(feature = "ui-probe")]
    if let Some(over) = cx.try_global::<FrameOverride>() {
        return over.0;
    }
    let _ = cx;
    if cfg!(target_os = "macos") {
        FrameKind::TrafficLights
    } else if cfg!(target_os = "windows") {
        FrameKind::Caption
    } else {
        match window.window_decorations() {
            Decorations::Server => FrameKind::Native,
            Decorations::Client { tiling } => FrameKind::Client(tiling),
        }
    }
}

/// Ask for client-side decorations: Linux client decorations, a hidden
/// Windows caption and a transparent macOS title bar with the traffic
/// lights placed on the header row. The title still names the window.
pub fn client_decorated(mut options: WindowOptions) -> WindowOptions {
    options.window_decorations = Some(WindowDecorations::Client);
    let title = options.titlebar.take().and_then(|titlebar| titlebar.title);
    options.titlebar = Some(TitlebarOptions {
        title,
        appears_transparent: true,
        traffic_light_position: Some(TRAFFIC_LIGHTS_ORIGIN),
    });
    options
}

/// Corner radii of full-bleed layers (backgrounds, backdrops) so they follow
/// the rounded window panel; zero on tiled sides and outside client frames.
pub fn frame_corners(window: &Window, cx: &App) -> Corners<Pixels> {
    let tiling = frame_kind(window, cx).tiling();
    let r = radius::PANEL;
    Corners {
        top_left: if tiling.top || tiling.left {
            Pixels::ZERO
        } else {
            r
        },
        top_right: if tiling.top || tiling.right {
            Pixels::ZERO
        } else {
            r
        },
        bottom_left: if tiling.bottom || tiling.left {
            Pixels::ZERO
        } else {
            r
        },
        bottom_right: if tiling.bottom || tiling.right {
            Pixels::ZERO
        } else {
            r
        },
    }
}

/// [`frame_corners`] of the title-bar header: the top corners only.
pub fn header_corners(window: &Window, cx: &App) -> Corners<Pixels> {
    Corners {
        bottom_left: Pixels::ZERO,
        bottom_right: Pixels::ZERO,
        ..frame_corners(window, cx)
    }
}

/// [`frame_corners`] of a page laid out below the header: the bottom
/// corners only (the header covers the top ones).
pub fn page_corners(window: &Window, cx: &App) -> Corners<Pixels> {
    Corners {
        top_left: Pixels::ZERO,
        top_right: Pixels::ZERO,
        ..frame_corners(window, cx)
    }
}

/// The window panel inside the client frame's transparent border, in window
/// coordinates. Use it instead of `viewport_size()` for layout and anchors:
/// with client decorations the surface also holds the shadow.
pub fn content_bounds(window: &Window, cx: &App) -> Bounds<Pixels> {
    let viewport = window.viewport_size();
    let FrameKind::Client(tiling) = frame_kind(window, cx) else {
        return Bounds::new(Point::default(), viewport);
    };
    let side = |tiled: bool| if tiled { Pixels::ZERO } else { FRAME_INSET };
    let (left, right) = (side(tiling.left), side(tiling.right));
    let (top, bottom) = (side(tiling.top), side(tiling.bottom));
    Bounds::new(
        point(left, top),
        size(
            (viewport.width - left - right).max(Pixels::ZERO),
            (viewport.height - top - bottom).max(Pixels::ZERO),
        ),
    )
}

/// Size of [`content_bounds`].
pub fn content_size(window: &Window, cx: &App) -> Size<Pixels> {
    content_bounds(window, cx).size
}

/// Apply [`frame_corners`] to a full-bleed layer.
pub fn rounded_to_frame<E: Styled>(el: E, corners: Corners<Pixels>) -> E {
    el.rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_bl(corners.bottom_left)
        .rounded_br(corners.bottom_right)
}

/// The resize edge under `pos` in a window of `size` whose untiled sides
/// have a transparent border of `inset`. Corners take a little more room.
pub fn resize_edge(
    pos: Point<Pixels>,
    inset: Pixels,
    size: Size<Pixels>,
    tiling: Tiling,
) -> Option<ResizeEdge> {
    let corner = inset * 2.;
    let top = !tiling.top && pos.y < inset;
    let bottom = !tiling.bottom && pos.y > size.height - inset;
    let left = !tiling.left && pos.x < inset;
    let right = !tiling.right && pos.x > size.width - inset;
    let near_top = !tiling.top && pos.y < corner;
    let near_bottom = !tiling.bottom && pos.y > size.height - corner;
    let near_left = !tiling.left && pos.x < corner;
    let near_right = !tiling.right && pos.x > size.width - corner;
    Some(match () {
        _ if (top || left) && near_top && near_left => ResizeEdge::TopLeft,
        _ if (top || right) && near_top && near_right => ResizeEdge::TopRight,
        _ if (bottom || left) && near_bottom && near_left => ResizeEdge::BottomLeft,
        _ if (bottom || right) && near_bottom && near_right => ResizeEdge::BottomRight,
        _ if top => ResizeEdge::Top,
        _ if bottom => ResizeEdge::Bottom,
        _ if left => ResizeEdge::Left,
        _ if right => ResizeEdge::Right,
        _ => return None,
    })
}

fn resize_cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// The root of every window. With Linux client decorations it draws the
/// rounded canvas panel (rim and lift shadow) inside a transparent border
/// that resizes the window; otherwise it is a plain full-size box.
#[derive(IntoElement)]
pub struct WindowFrame {
    children: Vec<AnyElement>,
}
impl WindowFrame {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }
}
impl Default for WindowFrame {
    fn default() -> Self {
        Self::new()
    }
}
impl ParentElement for WindowFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}
impl RenderOnce for WindowFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let kind = frame_kind(window, cx);
        // Log what the platform granted, once per change (diagnostics for
        // window-manager reports; no user data).
        let seen = window.use_keyed_state("window-frame-kind", cx, |_, _| Cell::new(None));
        if seen.read(cx).get() != Some(kind) {
            seen.read(cx).set(Some(kind));
            let controls = window.window_controls();
            tracing::debug!(
                category = "window_frame",
                ?kind,
                maximize = controls.maximize,
                minimize = controls.minimize,
                window_menu = controls.window_menu,
                "Window frame"
            );
        }
        let FrameKind::Client(tiling) = kind else {
            return div().size_full().children(self.children).into_any_element();
        };
        let p = *palette(cx);
        let inset = FRAME_INSET;
        window.set_client_inset(inset);
        let corners = frame_corners(window, cx);
        let panel = rounded_to_frame(
            div()
                .id("window-panel")
                .relative()
                .size_full()
                .cursor(CursorStyle::Arrow)
                .bg(p.canvas)
                .when(!tiling.is_tiled(), |el| {
                    el.shadow(lighting::window_lift(&p))
                })
                // Pointer moves over the panel are not resize hovers.
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .children(self.children)
                .child(
                    // The rim, painted over the content (inset shadows paint
                    // under children).
                    rounded_to_frame(
                        div()
                            .absolute()
                            .inset_0()
                            .shadow(lighting::inner_edge(p.rim_strong)),
                        corners,
                    ),
                ),
            corners,
        );
        div()
            .id("window-frame")
            .size_full()
            .bg(transparent_black())
            .when(!tiling.top, |el| el.pt(inset))
            .when(!tiling.bottom, |el| el.pb(inset))
            .when(!tiling.left, |el| el.pl(inset))
            .when(!tiling.right, |el| el.pr(inset))
            .child(
                canvas(
                    |_, window, _| {
                        window.insert_hitbox(
                            Bounds::new(Point::default(), window.window_bounds().get_bounds().size),
                            HitboxBehavior::Normal,
                        )
                    },
                    move |_, hitbox, window, _| {
                        let size = window.window_bounds().get_bounds().size;
                        if let Some(edge) =
                            resize_edge(window.mouse_position(), inset, size, tiling)
                        {
                            window.set_cursor_style(resize_cursor(edge), &hitbox);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_move(|_, window, _| window.refresh())
            .on_mouse_down(MouseButton::Left, move |event, window, _| {
                let size = window.window_bounds().get_bounds().size;
                if let Some(edge) = resize_edge(event.position, inset, size, tiling) {
                    window.start_window_resize(edge);
                }
            })
            .child(panel)
            .into_any_element()
    }
}

/// The header's drag layer: put it first in the header (behind the
/// controls). A press and move drags the window; a double click maximizes
/// (Linux) or runs the platform's title-bar action (macOS); a right click
/// opens the window manager's menu (Linux). Not focusable, no role.
#[derive(IntoElement)]
pub struct DragRegion {
    id: ElementId,
}
impl DragRegion {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into() }
    }
}
impl RenderOnce for DragRegion {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        drag_region(self.id, window, cx)
    }
}

fn drag_region(id: ElementId, window: &mut Window, cx: &mut App) -> AnyElement {
    let kind = frame_kind(window, cx);
    if !kind.header_is_titlebar() {
        return div().absolute().into_any_element();
    }
    let pressed = window
        .use_keyed_state(id.clone(), cx, |_, _| Rc::new(Cell::new(false)))
        .read(cx)
        .clone();
    let (down, up, out, moved) = (pressed.clone(), pressed.clone(), pressed.clone(), pressed);
    let controls = window.window_controls();
    let resizable = window.is_resizable();
    div()
        .id(id)
        .absolute()
        .inset_0()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, move |_, _, _| down.set(true))
        .on_mouse_up(MouseButton::Left, move |_, _, _| up.set(false))
        .on_mouse_down_out(move |_, _, _| out.set(false))
        .on_mouse_move(move |_, window, _| {
            if moved.replace(false) {
                window.start_window_move();
            }
        })
        .on_click(move |event, window, _| {
            if event.click_count() != 2 {
                return;
            }
            match kind {
                FrameKind::TrafficLights => window.titlebar_double_click(),
                FrameKind::Client(_) if controls.maximize && resizable => window.zoom_window(),
                _ => {}
            }
        })
        .when(
            matches!(kind, FrameKind::Client(_)) && controls.window_menu,
            |el| {
                el.on_mouse_down(MouseButton::Right, |event, window, _| {
                    window.show_window_menu(event.position)
                })
            },
        )
        .into_any_element()
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Control {
    fn name(self) -> &'static str {
        match self {
            Self::Minimize => "Minimize",
            Self::Maximize => "Maximize",
            Self::Restore => "Restore",
            Self::Close => "Close",
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::Minimize => "window-minimize",
            Self::Maximize => "window-maximize",
            Self::Restore => "window-restore",
            Self::Close => "window-close",
        }
    }
    fn icon(self) -> IconName {
        match self {
            Self::Minimize => IconName::Minus,
            Self::Maximize => IconName::WindowMaximize,
            Self::Restore => IconName::WindowRestore,
            Self::Close => IconName::Close,
        }
    }
    fn area(self) -> WindowControlArea {
        match self {
            Self::Minimize => WindowControlArea::Min,
            Self::Maximize | Self::Restore => WindowControlArea::Max,
            Self::Close => WindowControlArea::Close,
        }
    }
}

/// Which controls to draw: the ones the window manager supports and this
/// window allows, always in minimize, maximize, close order.
fn controls(
    supported: gpui::WindowControls,
    minimizable: bool,
    resizable: bool,
    maximized: bool,
) -> Vec<Control> {
    let mut out = Vec::new();
    if supported.minimize && minimizable {
        out.push(Control::Minimize);
    }
    if supported.maximize && resizable {
        out.push(if maximized {
            Control::Restore
        } else {
            Control::Maximize
        });
    }
    out.push(Control::Close);
    out
}

/// Minimize, maximize/restore and close as quiet Lamp icon buttons; close
/// lights `err` on hover. Empty unless the header is our title bar with
/// drawn controls, and hidden in fullscreen.
/// Width [`WindowControls`] takes in a header row (zero when it draws none),
/// for layouts that budget text beside it.
pub fn controls_width(window: &Window, cx: &App) -> Pixels {
    if !frame_kind(window, cx).draws_controls() || window.is_fullscreen() {
        return Pixels::ZERO;
    }
    let count = controls(
        window.window_controls(),
        window.is_minimizable(),
        window.is_resizable(),
        window.is_maximized(),
    )
    .len();
    if count == 0 {
        return Pixels::ZERO;
    }
    metrics(cx).icon_target * count as f32
        + crate::ui::theme::layout::header::TRAILING_GAP * (count - 1) as f32
}

#[derive(IntoElement, Default)]
pub struct WindowControls {
    /// Close action instead of removing the window (e.g. the main window's
    /// close route with its quit confirmation).
    on_close: Option<CloseHandler>,
    close_only: bool,
}
impl WindowControls {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn on_close(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
    /// Only Close, for headers of phone width. Dragging, double click and
    /// the window menu still minimize and maximize.
    pub fn close_only(mut self, close_only: bool) -> Self {
        self.close_only = close_only;
        self
    }
}
impl RenderOnce for WindowControls {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let kind = frame_kind(window, cx);
        if !kind.draws_controls() || window.is_fullscreen() {
            return div().into_any_element();
        }
        let p = *palette(cx);
        let m = metrics(cx);
        let list = controls(
            window.window_controls(),
            window.is_minimizable(),
            window.is_resizable(),
            window.is_maximized(),
        );
        let close_only = self.close_only;
        let on_close = self.on_close;
        div()
            .id("window-controls")
            .debug_selector(|| "window-controls".into())
            .flex_none()
            .flex()
            .items_center()
            .gap(crate::ui::theme::layout::header::TRAILING_GAP)
            .occlude()
            .children(
                list.into_iter()
                    .filter(move |control| !close_only || *control == Control::Close)
                    .map(|control| {
                        let close = control == Control::Close;
                        let on_close = on_close.clone();
                        let fill = if close {
                            StateFill::new(transparent_black(), p.err, p.err)
                        } else {
                            StateFill::new(transparent_black(), p.surface_3, p.surface_4)
                        };
                        let hover_ink = if close {
                            Palette::dark().ink_1
                        } else {
                            p.ink_1
                        };
                        div().window_control_area(control.area()).child(
                            Pressable::new(control.id(), Role::Button)
                                .name(control.name())
                                .tooltip(control.name())
                                .tab_stop(false)
                                .fill(fill)
                                .hover_ink(p.ink_2, hover_ink)
                                .size(m.icon_target)
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(radius::CONTROL)
                                .child(Icon::new(control.icon()).size(m.icon_sm).inherit())
                                .on_click(move |_, window, cx| match control {
                                    Control::Minimize => window.minimize_window(),
                                    Control::Maximize | Control::Restore => window.zoom_window(),
                                    Control::Close => match &on_close {
                                        Some(handler) => handler(window, cx),
                                        None => window.remove_window(),
                                    },
                                }),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    const ALL: gpui::WindowControls = gpui::WindowControls {
        fullscreen: true,
        maximize: true,
        minimize: true,
        window_menu: true,
    };

    #[test]
    fn controls_follow_platform_support_and_window_flags() {
        use Control::*;
        assert_eq!(
            controls(ALL, true, true, false),
            [Minimize, Maximize, Close]
        );
        assert_eq!(controls(ALL, true, true, true), [Minimize, Restore, Close]);
        let none = gpui::WindowControls {
            maximize: false,
            minimize: false,
            ..ALL
        };
        assert_eq!(controls(none, true, true, false), [Close]);
        assert_eq!(controls(ALL, false, false, false), [Close]);
    }

    #[test]
    fn resize_edges_skip_tiled_sides_and_prefer_corners() {
        let size = size(px(800.), px(600.));
        let inset = px(10.);
        let free = Tiling::default();
        let at = |x: f32, y: f32, tiling| resize_edge(point(px(x), px(y)), inset, size, tiling);
        assert_eq!(at(400., 300., free), None);
        assert_eq!(at(400., 2., free), Some(ResizeEdge::Top));
        assert_eq!(at(798., 300., free), Some(ResizeEdge::Right));
        assert_eq!(at(2., 2., free), Some(ResizeEdge::TopLeft));
        // Within the corner allowance along the top edge.
        assert_eq!(at(15., 2., free), Some(ResizeEdge::TopLeft));
        assert_eq!(at(795., 595., free), Some(ResizeEdge::BottomRight));
        let maximized = Tiling::tiled();
        assert_eq!(at(2., 2., maximized), None);
        let left = Tiling {
            left: true,
            ..Tiling::default()
        };
        assert_eq!(at(2., 300., left), None);
        assert_eq!(at(2., 2., left), Some(ResizeEdge::Top));
    }

    #[test]
    fn only_client_and_caption_frames_draw_controls() {
        assert!(!FrameKind::Native.draws_controls());
        assert!(!FrameKind::TrafficLights.draws_controls());
        assert!(FrameKind::Caption.draws_controls());
        assert!(FrameKind::Client(Tiling::default()).draws_controls());
        assert!(!FrameKind::Native.header_is_titlebar());
        assert!(FrameKind::TrafficLights.header_is_titlebar());
    }
}
