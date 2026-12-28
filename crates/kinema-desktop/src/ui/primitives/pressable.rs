//! The interactive base of every pressable primitive: one element that owns
//! identity, semantics, focus, activation, blocking, hover/pressed feedback
//! and the focus halo. `Button`, `ListRow`, the choice controls, `Card`,
//! `Segmented` and `Tabs` options, the toggles, menu rows, the select and
//! popover triggers and the header chips are thin wrappers.
//!
//! - **Identity and semantics:** a stable `id`, a `Role`, an accessible
//!   `name`, and `selected`/`toggled` ([`ToggleState`])/`expanded` state.
//! - **Focus:** a tab stop by default (`tab_stop(false)` for options inside
//!   a group that owns focus; `tab_index` for scoped order;
//!   `focusable(false)` for rows of a widget that keeps focus itself, such as
//!   menu rows, which must never take it on click). A caller's
//!   `focus_handle` is tracked; otherwise the element keeps its own.
//! - **Activation:** one callback shape, `on_click(&ClickEvent, &mut Window,
//!   &mut App)`, for the pointer, Enter/Space and touch taps (GPUI
//!   synthesizes taps as mouse clicks). `on_secondary` receives right clicks
//!   and, unless `on_long_press` is set, touch long presses as
//!   `ClickEvent::Touch { long_press: true }`, so one handler serves a context
//!   menu everywhere. A claimed long press suppresses the long-press tooltip;
//!   otherwise GPUI shows the `tooltip` on a long press.
//! - **Blocking:** `disabled` and `busy` drop the tab stop, the click,
//!   secondary and long-press handlers, the hover feedback and the pointer
//!   cursor; a blocked element never takes focus, but one that already has it
//!   keeps it and its halo. GPUI has no `disabled` attribute, so assistive
//!   technology sees an element without a click action.
//! - **Feedback:** an optional [`StateFill`] (plus `hover_ink`, a
//!   `hover_shadow` light and a `hover_border` edge) on the hover spring of
//!   `motion::interaction`, with the pressed fill on top.
//! - **Focus halo** (the one focus treatment): while keyboard focus is
//!   visible (or `show_ring(true)` for the current option of a group that owns
//!   focus), an **opaque** host gets `lighting::halo` added to its shadows; a
//!   host that is not opaque at rest (ghost buttons, text tabs, rows, washes)
//!   gets `interaction::focus_halo`, the same light drawn as rings outside its
//!   edge, because GPUI paints an outer shadow under the whole element and a
//!   translucent face would show the glow through. Both follow the corner
//!   radius (read from the style) and never move layout. `halo(false)` is for
//!   hosts that draw their own focus (fields brighten instead).
//! - **Targets:** when the element has a fixed width or height below
//!   `Metrics::min_target`, a transparent hit area centred on it grows the
//!   pointer target to the minimum without moving layout (not inside an
//!   `overflow_hidden` element, which clips it). At pointer density every
//!   fixed-size pressable already meets the minimum, so nothing is added.
//!
//! Style it like a `div` (`Styled`, `ParentElement`, `InteractiveElement` for
//! keys and selectors, `StatefulInteractiveElement` for the remaining ARIA
//! setters); give it its corner radius with `.rounded(..)`. Pass a focus
//! handle with `focus_handle`, not `track_focus`, which Pressable replaces.
use std::rc::Rc;

use gpui::{prelude::*, *};

use crate::{
    ui::motion::{
        focus_reveal,
        interaction::{StateFill, focus_halo, focus_visible, lerp_shadows, mix, state_spring},
        transition::{FEEDBACK, Transition},
    },
    ui::primitives::tooltip::tooltip,
    ui::theme::{Density, lighting, metrics, palette},
};

/// The one callback shape for activation events.
pub type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Tri-state of a toggle or checkbox. `Mixed` is a partial state (some of a
/// season watched, some children checked).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleState {
    #[default]
    Off,
    Mixed,
    On,
}

impl ToggleState {
    pub fn is_on(self) -> bool {
        self == Self::On
    }
    /// The state a click requests: anything short of `On` turns on.
    pub fn next(self) -> Self {
        match self {
            Self::On => Self::Off,
            Self::Off | Self::Mixed => Self::On,
        }
    }
}

impl From<bool> for ToggleState {
    fn from(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }
}

/// `None` is the partial state, as in a tri-state checkbox model.
impl From<Option<bool>> for ToggleState {
    fn from(on: Option<bool>) -> Self {
        on.map_or(Self::Mixed, Self::from)
    }
}

impl From<ToggleState> for Toggled {
    fn from(state: ToggleState) -> Self {
        match state {
            ToggleState::Off => Toggled::False,
            ToggleState::Mixed => Toggled::Mixed,
            ToggleState::On => Toggled::True,
        }
    }
}

/// Per-element state kept across frames.
struct PressState {
    hovered: bool,
    focus: FocusHandle,
}

/// See the module docs. The id must be stable across renders.
#[derive(IntoElement)]
pub struct Pressable {
    id: ElementId,
    base: Stateful<Div>,
    children: Vec<AnyElement>,
    role: Role,
    name: Option<SharedString>,
    selected: Option<bool>,
    toggled: Option<ToggleState>,
    expanded: Option<bool>,
    tab_stop: bool,
    tab_index: Option<isize>,
    focus: Option<FocusHandle>,
    focusable: bool,
    halo: bool,
    ink: Option<(Hsla, Hsla)>,
    disabled: bool,
    busy: bool,
    tooltip: Option<SharedString>,
    fill: Option<StateFill>,
    shadows: Option<(Vec<BoxShadow>, Vec<BoxShadow>)>,
    borders: Option<(Hsla, Hsla)>,
    transition: Transition,
    show_ring: bool,
    on_click: Option<ClickHandler>,
    on_secondary: Option<ClickHandler>,
    on_long_press: Option<ClickHandler>,
}

impl Pressable {
    pub fn new(id: impl Into<ElementId>, role: Role) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            children: Vec::new(),
            role,
            name: None,
            selected: None,
            toggled: None,
            expanded: None,
            tab_stop: true,
            tab_index: None,
            focus: None,
            focusable: true,
            halo: true,
            ink: None,
            disabled: false,
            busy: false,
            tooltip: None,
            fill: None,
            shadows: None,
            borders: None,
            transition: FEEDBACK,
            show_ring: false,
            on_click: None,
            on_secondary: None,
            on_long_press: None,
        }
    }
    /// Accessible name. Required for every pressable (icon-only ones too).
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }
    pub fn toggled(mut self, state: impl Into<ToggleState>) -> Self {
        self.toggled = Some(state.into());
        self
    }
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }
    /// `false` for an option inside a group that owns focus and arrow keys.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }
    /// Position within the enclosing `tab_group`.
    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = Some(index);
        self
    }
    /// Track this handle instead of the element's own (to focus it from code).
    pub fn focus_handle(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }
    /// `false` for a row of a widget that keeps keyboard focus itself (menu
    /// rows): no focus handle, no tab stop, and a click never moves focus.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }
    /// `false` when the host draws its own focus (fields); default `true`.
    pub fn halo(mut self, halo: bool) -> Self {
        self.halo = halo;
        self
    }
    /// Ink at rest and at full hover (pressed keeps the hover ink), blended on
    /// the hover spring: ghost and text controls brighten their label.
    pub fn hover_ink(mut self, rest: Hsla, hover: Hsla) -> Self {
        self.ink = Some((rest, hover));
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Work in flight: inert like `disabled` (blocks repeats) but styled by the owner.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
    /// Rest, hover and pressed fills. Without one the element keeps its own
    /// background and shows no hover feedback (its face may draw it).
    pub fn fill(mut self, fill: StateFill) -> Self {
        self.fill = Some(fill);
        self
    }
    /// Shadow stacks at rest and at full hover, blended on the hover spring.
    pub fn hover_shadow(mut self, rest: Vec<BoxShadow>, hover: Vec<BoxShadow>) -> Self {
        self.shadows = Some((rest, hover));
        self
    }
    /// Edge colours at rest and at full hover, blended on the hover spring.
    pub fn hover_border(mut self, rest: Hsla, hover: Hsla) -> Self {
        self.borders = Some((rest, hover));
        self
    }
    /// Preset of the hover spring (default `FEEDBACK`; cards lift with `HOVER`).
    pub fn transition(mut self, preset: Transition) -> Self {
        self.transition = preset;
        self
    }
    /// Draw the focus halo regardless of this element's own focus: for the
    /// current option of a group that owns focus (roving or active descendant).
    pub fn show_ring(mut self, show: bool) -> Self {
        self.show_ring = show;
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
    /// Shared-handler form of [`Pressable::on_click`].
    pub fn on_click_rc(mut self, handler: Option<ClickHandler>) -> Self {
        self.on_click = handler;
        self
    }
    /// Right click, and touch long press unless `on_long_press` is set.
    pub fn on_secondary(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_secondary = Some(Rc::new(handler));
        self
    }
    /// Touch long press, as `ClickEvent::Touch { long_press: true }`.
    pub fn on_long_press(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_long_press = Some(Rc::new(handler));
        self
    }
    /// Disabled or busy: no tab stop, activation or hover feedback.
    pub fn is_blocked(&self) -> bool {
        self.disabled || self.busy
    }
    /// The handler a long press reaches, if any.
    fn long_press_handler(&self) -> Option<ClickHandler> {
        self.on_long_press
            .clone()
            .or_else(|| self.on_secondary.clone())
    }
}

/// Half the shortfall of `extent` below `min`: the hit area grown on each side.
pub(crate) fn hit_slop(extent: Option<Pixels>, min: Pixels) -> Pixels {
    extent.map_or(Pixels::ZERO, |extent| {
        ((min - extent) / 2.).max(Pixels::ZERO)
    })
}

/// A fixed pixel length from a style refinement, if the element has one.
fn fixed_length(length: Option<Length>, rem: Pixels) -> Option<Pixels> {
    match length? {
        Length::Definite(DefiniteLength::Absolute(length)) => Some(length.to_pixels(rem)),
        _ => None,
    }
}

/// Dispatch touch long presses that start on this element (a hitbox-checked
/// listener; GPUI has no element-level long-press listener).
pub(crate) fn long_press_listener(handler: ClickHandler) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                if phase.bubble()
                    && event.phase == TouchPhase::Started
                    && !window.default_prevented()
                    && hitbox.is_hovered(window)
                {
                    window.prevent_default();
                    cx.stop_propagation();
                    let click = ClickEvent::Touch(TouchClickEvent {
                        position: event.start_position,
                        tap_count: 1,
                        long_press: true,
                    });
                    handler(&click, window, cx);
                }
            })
        },
    )
    .absolute()
    .size_full()
}

impl Styled for Pressable {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Pressable {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl InteractiveElement for Pressable {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

/// For ARIA setters (`aria_position_in_set`, …). Pressable's own `on_click`,
/// `tooltip`, `tab_stop` and focus methods take precedence over the trait's.
impl StatefulInteractiveElement for Pressable {}

/// Whether a fill fully hides what is behind it (an outer shadow under it
/// stays invisible).
fn is_opaque(fill: Option<Hsla>) -> bool {
    fill.is_some_and(|fill| fill.a >= 1.0)
}

impl RenderOnce for Pressable {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let blocked = self.is_blocked();
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| PressState {
            hovered: false,
            focus: cx.focus_handle(),
        });
        let (hovered, own_focus) = {
            let state = state.read(cx);
            (state.hovered && !blocked, state.focus.clone())
        };
        let focusable = self.focusable;
        // A remote has no pointer to read a disabled control's reason with, so
        // at TV density it stays a tab stop. It still takes no clicks.
        let inert = blocked && m.density != Density::Tv;
        let focus = self
            .focus
            .take()
            .unwrap_or(own_focus)
            .tab_stop(focusable && self.tab_stop && !inert);
        let focus = match self.tab_index {
            Some(index) => focus.tab_index(index),
            None => focus,
        };
        let ring =
            self.halo && (self.show_ring || (focusable && focus_visible(&focus, window, cx)));
        let mark = focusable
            .then(|| focus_reveal::mark(&focus, window, cx))
            .flatten();
        let rem = window.rem_size();
        let style = self.base.style();
        let radius = style
            .corner_radii
            .top_left
            .map_or(Pixels::ZERO, |r| r.to_pixels(rem));
        let slop = point(
            hit_slop(fixed_length(style.size.width, rem), m.min_target),
            hit_slop(fixed_length(style.size.height, rem), m.min_target),
        );
        // The face behind the halo: the rest fill, else the caller's background.
        let face = self.fill.map(|fill| fill.rest).or_else(|| {
            style
                .background
                .as_ref()
                .and_then(|fill| fill.color())
                .and_then(|color| color.as_solid())
        });
        let own_shadows = style.box_shadow.clone().unwrap_or_default();
        // Opaque hosts take the halo as a shadow; others draw it as rings.
        let (halo_shadow, halo_rings) = match (ring, is_opaque(face)) {
            (false, _) => (Vec::new(), false),
            (true, true) => (lighting::halo(&p), false),
            (true, false) => (Vec::new(), true),
        };
        let on_hover = move |value: &bool, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| {
                if state.hovered != *value {
                    state.hovered = *value;
                    cx.notify();
                }
            })
        };
        let long_press = self.long_press_handler().filter(|_| !blocked);
        let click = self.on_click.clone().filter(|_| !blocked);
        let secondary = self.on_secondary.clone().filter(|_| !blocked);
        let has_slop = !blocked && (slop.x > Pixels::ZERO || slop.y > Pixels::ZERO);
        // The grown hit area sits under the content, so nested controls win.
        let slop_area = has_slop.then(|| {
            let click = click.clone();
            div()
                .id("pressable-hit-area")
                .absolute()
                .top(-slop.y)
                .bottom(-slop.y)
                .left(-slop.x)
                .right(-slop.x)
                .cursor_pointer()
                .on_hover(on_hover.clone())
                .when_some(click, |el, click| {
                    el.on_click(move |event, window, cx| {
                        cx.stop_propagation();
                        click(event, window, cx);
                    })
                })
        });
        let mut el = self
            .base
            .relative()
            // A container is a face whose owner carries the semantics; GPUI
            // refuses the role itself, since it never reaches the tree.
            .when(self.role != Role::GenericContainer, |el| el.role(self.role))
            .when_some(self.name, |el, name| el.aria_label(name))
            .when_some(self.selected, |el, selected| el.aria_selected(selected))
            .when_some(self.toggled, |el, state| el.aria_toggled(state.into()))
            .when_some(self.expanded, |el, expanded| el.aria_expanded(expanded))
            // A blocked element keeps focus it already has (a button that went
            // busy on Enter) but never takes it.
            .when(focusable && (!inert || focus.is_focused(window)), |el| {
                el.track_focus(&focus)
            })
            .tab_stop(focusable && self.tab_stop && !inert)
            .when_some(self.tab_index.filter(|_| focusable), |el, index| {
                el.tab_index(index)
            })
            .when(!has_slop, |el| el.on_hover(on_hover))
            .when(!blocked, |el| el.cursor_pointer())
            .when_some(self.tooltip, |el, text| el.tooltip(tooltip(text)))
            .when_some(click, |el, click| {
                el.on_click(move |event, window, cx| click(event, window, cx))
            })
            .when_some(secondary, |el, secondary| {
                el.on_aux_click(move |event, window, cx| {
                    if event.is_right_click() {
                        secondary(event, window, cx);
                    }
                })
            })
            .children(slop_area)
            .when_some(long_press, |el, handler| {
                el.child(long_press_listener(handler))
            })
            .children(self.children)
            .children(mark)
            .when(halo_rings, |el| el.child(focus_halo(&p, radius)));
        let with_halo = move |mut shadows: Vec<BoxShadow>, halo: &[BoxShadow]| {
            shadows.extend_from_slice(halo);
            shadows
        };
        let animated = self.fill.is_some()
            || self.shadows.is_some()
            || self.borders.is_some()
            || self.ink.is_some();
        if blocked || !animated {
            if let Some(fill) = self.fill {
                el = el.bg(fill.rest);
            }
            if let Some((rest, _)) = self.ink {
                el = el.text_color(rest);
            }
            if let Some((rest, _)) = self.borders {
                el = el.border_color(rest);
            }
            let base = self.shadows.map_or(own_shadows, |(rest, _)| rest);
            if !base.is_empty() || !halo_shadow.is_empty() {
                el = el.shadow(with_halo(base, &halo_shadow));
            }
            return el.into_any_element();
        }
        if let Some(fill) = self.fill {
            let pressed = fill.pressed;
            el = el.active(move |s| s.bg(pressed));
        }
        let (fill, shadows, borders, ink) = (self.fill, self.shadows, self.borders, self.ink);
        state_spring(
            el,
            (self.id, "state"),
            hovered,
            self.transition,
            cx,
            move |el, t| {
                let el = match fill {
                    Some(fill) => el.bg(mix(fill.rest, fill.hover, t)),
                    None => el,
                };
                let el = match ink {
                    Some((rest, hover)) => el.text_color(mix(rest, hover, t)),
                    None => el,
                };
                let el = match borders {
                    Some((rest, hover)) => el.border_color(mix(rest, hover, t)),
                    None => el,
                };
                let base = match &shadows {
                    Some((rest, hover)) => lerp_shadows(rest, hover, t),
                    None => own_shadows.clone(),
                };
                if base.is_empty() && halo_shadow.is_empty() {
                    el
                } else {
                    el.shadow(with_halo(base, &halo_shadow))
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Pressable, ToggleState, hit_slop};
    use gpui::{Role, Toggled, px};

    #[test]
    fn toggle_state_converts_from_bool_and_option() {
        assert_eq!(ToggleState::from(true), ToggleState::On);
        assert_eq!(ToggleState::from(false), ToggleState::Off);
        assert_eq!(ToggleState::from(None), ToggleState::Mixed);
        assert_eq!(ToggleState::from(Some(true)), ToggleState::On);
        assert_eq!(Toggled::from(ToggleState::Mixed), Toggled::Mixed);
        assert_eq!(Toggled::from(ToggleState::On), Toggled::True);
        assert_eq!(ToggleState::Mixed.next(), ToggleState::On);
        assert_eq!(ToggleState::On.next(), ToggleState::Off);
        assert!(!ToggleState::Mixed.is_on());
    }

    #[test]
    fn hit_slop_only_grows_targets_below_the_minimum() {
        assert_eq!(hit_slop(None, px(48.)), px(0.));
        assert_eq!(hit_slop(Some(px(28.)), px(24.)), px(0.));
        assert_eq!(hit_slop(Some(px(24.)), px(24.)), px(0.));
        assert_eq!(hit_slop(Some(px(20.)), px(48.)), px(14.));
    }

    #[test]
    fn blocking_and_long_press_routing() {
        let plain = Pressable::new("p", Role::Button);
        assert!(!plain.is_blocked());
        assert!(
            Pressable::new("p", Role::Button)
                .disabled(true)
                .is_blocked()
        );
        assert!(Pressable::new("p", Role::Button).busy(true).is_blocked());
        assert!(plain.long_press_handler().is_none());
        let secondary = Pressable::new("p", Role::Button).on_secondary(|_, _, _| {});
        assert!(
            secondary.long_press_handler().is_some(),
            "long press falls back to the secondary handler"
        );
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    use super::Pressable;
    use gpui::{
        AnyWindowHandle, AppContext, ClickEvent, Context, InputEvent, IntoElement, KeyDownEvent,
        KeyUpEvent, Keystroke, LongPressEvent, MouseButton, MouseDownEvent, MouseUpEvent,
        ParentElement, Render, Role, Styled, TestAppContext, TouchPhase, Window, point, px,
    };
    use std::{cell::RefCell, rc::Rc};

    #[derive(Clone, Copy, Default)]
    struct Setup {
        disabled: bool,
        busy: bool,
        long_press: bool,
        secondary: bool,
    }

    #[derive(Debug, PartialEq)]
    enum Seen {
        Mouse,
        Keyboard,
        Secondary,
        LongPress,
    }

    struct Fixture {
        setup: Setup,
        seen: Rc<RefCell<Vec<Seen>>>,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let Setup {
                disabled,
                busy,
                long_press,
                secondary,
            } = self.setup;
            let (clicks, others) = (self.seen.clone(), self.seen.clone());
            let mut el = Pressable::new("target", Role::Button)
                .name("Target")
                .size(px(40.))
                .disabled(disabled)
                .busy(busy)
                .on_click(move |event, _, _| {
                    clicks.borrow_mut().push(match event {
                        ClickEvent::Keyboard(_) => Seen::Keyboard,
                        _ => Seen::Mouse,
                    })
                });
            if secondary {
                let seen = others.clone();
                el = el.on_secondary(move |event, _, _| {
                    seen.borrow_mut()
                        .push(if event.is_secondary() && !event.is_right_click() {
                            Seen::LongPress
                        } else {
                            Seen::Secondary
                        })
                });
            }
            if long_press {
                el = el.on_long_press(move |event, _, _| {
                    assert!(matches!(event, ClickEvent::Touch(t) if t.long_press));
                    others.borrow_mut().push(Seen::LongPress)
                });
            }
            el
        }
    }

    fn open(setup: Setup) -> (TestAppContext, AnyWindowHandle, Rc<RefCell<Vec<Seen>>>) {
        let mut cx = TestAppContext::single();
        cx.update(crate::ui::theme::init);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let window = cx.add_window({
            let seen = seen.clone();
            move |_, _| Fixture { setup, seen }
        });
        let window: AnyWindowHandle = window.into();
        cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        (cx, window, seen)
    }

    fn press(cx: &mut TestAppContext, window: AnyWindowHandle, button: MouseButton) {
        let position = point(px(20.), px(20.));
        cx.update_window(window, |_, window, cx| {
            window.dispatch_event(
                MouseDownEvent {
                    position,
                    button,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseUpEvent {
                    position,
                    button,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            window.draw(cx).clear(cx);
        })
        .unwrap();
    }

    fn keys(cx: &mut TestAppContext, window: AnyWindowHandle) {
        cx.update_window(window, |_, window, cx| {
            window.focus_next(cx);
            window.draw(cx).clear(cx);
        })
        .unwrap();
        for key in ["enter", "space"] {
            let keystroke = Keystroke::parse(key).unwrap();
            cx.update_window(window, |_, window, cx| {
                window.dispatch_event(
                    KeyDownEvent {
                        keystroke: keystroke.clone(),
                        is_held: false,
                        prefer_character_input: false,
                    }
                    .to_platform_input(),
                    cx,
                );
                window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
    }

    fn long_press(cx: &mut TestAppContext, window: AnyWindowHandle) {
        let position = point(px(20.), px(20.));
        cx.update_window(window, |_, window, cx| {
            for phase in [TouchPhase::Started, TouchPhase::Ended] {
                window.dispatch_event(
                    LongPressEvent {
                        phase,
                        start_position: position,
                        position,
                    }
                    .to_platform_input(),
                    cx,
                );
            }
        })
        .unwrap();
    }

    #[test]
    fn mouse_enter_and_space_click_once_each() {
        let (mut cx, window, seen) = open(Setup::default());
        press(&mut cx, window, MouseButton::Left);
        keys(&mut cx, window);
        assert_eq!(
            *seen.borrow(),
            vec![Seen::Mouse, Seen::Keyboard, Seen::Keyboard]
        );
    }

    #[test]
    fn disabled_and_busy_block_clicks_and_the_tab_stop() {
        for setup in [
            Setup {
                disabled: true,
                ..Setup::default()
            },
            Setup {
                busy: true,
                secondary: true,
                long_press: true,
                ..Setup::default()
            },
        ] {
            let (mut cx, window, seen) = open(setup);
            press(&mut cx, window, MouseButton::Left);
            press(&mut cx, window, MouseButton::Right);
            long_press(&mut cx, window);
            keys(&mut cx, window);
            assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
            let focused = cx
                .update_window(window, |_, window, cx| window.focused(cx))
                .unwrap();
            assert!(focused.is_none(), "a blocked pressable is not a tab stop");
        }
    }

    #[test]
    fn right_click_and_long_press_reach_their_handlers() {
        let (mut cx, window, seen) = open(Setup {
            secondary: true,
            ..Setup::default()
        });
        press(&mut cx, window, MouseButton::Right);
        long_press(&mut cx, window);
        assert_eq!(*seen.borrow(), vec![Seen::Secondary, Seen::LongPress]);

        let (mut cx, window, seen) = open(Setup {
            secondary: true,
            long_press: true,
            ..Setup::default()
        });
        long_press(&mut cx, window);
        press(&mut cx, window, MouseButton::Right);
        assert_eq!(
            *seen.borrow(),
            vec![Seen::LongPress, Seen::Secondary],
            "a dedicated long-press handler wins over the secondary one"
        );
    }

    #[test]
    fn small_targets_grow_to_the_minimum_without_moving_layout() {
        use crate::ui::theme::{Density, set_density};
        let mut cx = TestAppContext::single();
        cx.update(crate::ui::theme::init);
        cx.update(|cx| set_density(Density::Touch, cx));
        let seen = Rc::new(RefCell::new(Vec::new()));
        struct Small(Rc<RefCell<Vec<Seen>>>);
        impl Render for Small {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let seen = self.0.clone();
                gpui::div().pl(px(40.)).pt(px(40.)).child(
                    Pressable::new("small", Role::Button)
                        .name("Small")
                        .size(px(20.))
                        .on_click(move |_, _, _| seen.borrow_mut().push(Seen::Mouse)),
                )
            }
        }
        let window = cx.add_window({
            let seen = seen.clone();
            move |_, _| Small(seen)
        });
        let window: AnyWindowHandle = window.into();
        cx.update_window(window, |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        // 10 px outside the 20 px face: inside the 48 px touch target.
        let position = point(px(30.), px(30.));
        cx.update_window(window, |_, window, cx| {
            for down in [true, false] {
                if down {
                    window.dispatch_event(
                        MouseDownEvent {
                            position,
                            button: MouseButton::Left,
                            click_count: 1,
                            ..Default::default()
                        }
                        .to_platform_input(),
                        cx,
                    );
                } else {
                    window.dispatch_event(
                        MouseUpEvent {
                            position,
                            button: MouseButton::Left,
                            click_count: 1,
                            ..Default::default()
                        }
                        .to_platform_input(),
                        cx,
                    );
                }
            }
        })
        .unwrap();
        assert_eq!(*seen.borrow(), vec![Seen::Mouse], "one click, not two");
    }
}
