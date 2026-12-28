//! Anchored, nonmodal, focus-returning panels built directly on GPUI.
//!
//! Accessibility: the trigger is a `Button` with `expanded` state, named by
//! [`Popover::label`] (or by its content). Enter/Space/Down open the panel and
//! move focus into it; Esc or an outside press closes it and returns focus to
//! the trigger. The panel is a `Dialog` carrying the same name. It is
//! nonmodal, so Tab may leave it. The trigger is a [`Pressable`]: its focus
//! ring sits inside the trigger edge (`radius::POSTER`, the header chip radius),
//! over the face, and never shifts layout. Faces draw their own hover fill.
//!
//! Presentation: anchored below the trigger, or a bottom sheet (with a Tab
//! trap) where `overlay::presentation_for` asks for one; see
//! [`Popover::presentation`].
use crate::{
    ui::motion::{
        Presence,
        transition::{POPUP_IN, POPUP_OUT, SHEET},
    },
    ui::primitives::Pressable,
    ui::primitives::overlay::{self, Anchored, Layer, Placement, Presentation},
    ui::theme::{metrics, palette, radius, space},
};
use gpui::{prelude::*, *};

/// Shadows window-level Escape bindings (such as Back) inside an open panel,
/// so Escape reaches the panel's own key handler and only closes it. GPUI
/// dispatches bindings before key listeners.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", NoAction, Some(KEY_CONTEXT))]);
}
const KEY_CONTEXT: &str = "KinemaPopover";

struct PopoverState {
    presence: Entity<Presence>,
    focus: FocusHandle,
    trigger: FocusHandle,
    on_open: Option<OnOpen>,
    presentation: Presentation,
    _presence: Subscription,
}
type OnOpen = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;
impl PopoverState {
    fn is_open(&self, cx: &App) -> bool {
        self.presence.read(cx).is_open()
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open(cx) {
            return;
        }
        self.presence.update(cx, |presence, cx| presence.open(cx));
        self.focus.focus(window, cx);
        cx.notify();
        if let Some(on_open) = self.on_open.clone() {
            on_open(window, cx);
        }
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open(cx) {
            return;
        }
        self.trigger.focus(window, cx);
        self.presence.update(cx, |presence, cx| presence.close(cx));
        cx.notify();
    }
}

/// Lets popover content close its own panel (e.g. after a single choice).
#[derive(Clone)]
pub struct PopoverHandle(Entity<PopoverState>);
impl PopoverHandle {
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn is_open(&self, cx: &App) -> bool {
        self.0.read(cx).is_open(cx)
    }

    /// Open the existing panel and focus its content.
    pub fn show(&self, window: &mut Window, cx: &mut App) {
        self.0.update(cx, |this, cx| this.show(window, cx));
    }

    /// Close the panel and return focus to the trigger.
    pub fn dismiss(&self, window: &mut Window, cx: &mut App) {
        self.0.update(cx, |this, cx| this.dismiss(window, cx));
    }
}

/// Which trigger edge the panel lines up with; triggers near the right window
/// edge use [`PopoverAlign::End`] so the panel grows leftwards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PopoverAlign {
    #[default]
    Start,
    End,
}

type TriggerBuilder = Box<dyn FnOnce(bool) -> AnyElement>;
type ContentBuilder = Box<dyn FnOnce(PopoverHandle, &mut Window, &mut App) -> AnyElement>;

/// The trigger toggles a floating panel below its bounds (or a bottom sheet,
/// see [`Popover::presentation`]). Content may contain arbitrary interactive
/// children. Anchored, it is intentionally not a modal focus trap; as a bottom
/// sheet it traps Tab.
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    trigger: Option<TriggerBuilder>,
    content: Option<ContentBuilder>,
    align: PopoverAlign,
    label: Option<SharedString>,
    presentation: Option<Presentation>,
    opener: Option<FocusHandle>,
    on_handle: Option<Box<dyn FnOnce(PopoverHandle)>>,
    on_open: Option<OnOpen>,
}
impl Popover {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            trigger: None,
            content: None,
            align: PopoverAlign::Start,
            label: None,
            presentation: None,
            opener: None,
            on_handle: None,
            on_open: None,
        }
    }
    pub fn trigger(mut self, trigger: impl IntoElement + 'static) -> Self {
        self.trigger = Some(Box::new(move |_| trigger.into_any_element()));
        self
    }
    /// Trigger that reflects whether the panel is open (pressed styling).
    pub fn trigger_with<E: IntoElement>(mut self, build: impl FnOnce(bool) -> E + 'static) -> Self {
        self.trigger = Some(Box::new(move |open| build(open).into_any_element()));
        self
    }
    pub fn content(mut self, content: impl IntoElement + 'static) -> Self {
        self.content = Some(Box::new(move |_, _, _| content.into_any_element()));
        self
    }
    /// Content built only while open, with a handle to close the panel.
    pub fn content_with<E: IntoElement>(
        mut self,
        build: impl FnOnce(PopoverHandle, &mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.content = Some(Box::new(move |handle, window, cx| {
            build(handle, window, cx).into_any_element()
        }));
        self
    }
    /// Receive the current rendered panel's handle for programmatic show/dismiss.
    /// This uses the same keyed state and focus behavior as clicking its trigger.
    pub fn on_handle(mut self, callback: impl FnOnce(PopoverHandle) + 'static) -> Self {
        self.on_handle = Some(Box::new(callback));
        self
    }

    /// Runs each time the panel opens (by click, key or handle).
    pub fn on_open(mut self, on_open: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(std::rc::Rc::new(on_open));
        self
    }

    pub fn align(mut self, align: PopoverAlign) -> Self {
        self.align = align;
        self
    }
    /// Force a presentation. By default it follows the window class and
    /// density (`overlay::presentation`), which is always anchored on desktop.
    pub fn presentation(mut self, presentation: Presentation) -> Self {
        self.presentation = Some(presentation);
        self
    }
    /// A panel without a trigger of its own, opened through its handle from
    /// something else (a menu entry). It fills and hangs off its parent;
    /// closing returns focus to `opener`.
    pub fn untriggered(mut self, opener: FocusHandle) -> Self {
        self.opener = Some(opener);
        self
    }
    /// Accessible name of the trigger when its content is icon-only.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}
impl RenderOnce for Popover {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| {
            let presence = cx.new(|_| Presence::new(POPUP_IN, POPUP_OUT));
            PopoverState {
                _presence: cx.observe(&presence, |_, _, cx| cx.notify()),
                presence,
                focus: cx.focus_handle(),
                trigger: cx.focus_handle().tab_stop(true),
                on_open: None,
                presentation: Presentation::Anchored,
            }
        });
        let presentation = self
            .presentation
            .unwrap_or_else(|| overlay::presentation(window, cx));
        let on_open = self.on_open.take();
        let opener = self.opener.take();
        let triggered = opener.is_none();
        state.update(cx, |state, cx| {
            if let Some(opener) = opener {
                state.trigger = opener;
            }
            state.on_open = on_open;
            if state.presentation != presentation {
                state.presentation = presentation;
                let (enter, exit) = match presentation {
                    Presentation::Anchored => (POPUP_IN, POPUP_OUT),
                    Presentation::BottomSheet => (SHEET, SHEET),
                };
                state
                    .presence
                    .update(cx, |presence, _| presence.set_transitions(enter, exit));
            }
        });
        if let Some(callback) = self.on_handle {
            callback(PopoverHandle(state.clone()));
        }
        let p = *palette(cx);
        let m = metrics(cx);
        let click_state = state.clone();
        let key_state = state.clone();
        let presence = state.read(cx).presence.clone();
        let open = presence.read(cx).is_open();
        let trigger = self.trigger.map(|build| build(open));
        let panel_label = self.label.clone();
        let button = triggered.then(|| {
            Pressable::new("popover-trigger", Role::Button)
                .focus_handle(state.read(cx).trigger.clone())
                .expanded(open)
                .when_some(self.label, |el, label| el.name(label))
                .rounded(radius::POSTER)
                .on_click(move |_, window, cx| {
                    click_state.update(cx, |this, cx| {
                        if this.is_open(cx) {
                            this.dismiss(window, cx);
                        } else {
                            this.show(window, cx);
                        }
                    });
                })
                .on_key_down(move |event, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space" | "down") {
                        key_state.update(cx, |this, cx| {
                            this.show(window, cx);
                        });
                        cx.stop_propagation();
                    }
                })
                .children(trigger)
        });
        let mut root = div()
            .id(self.id)
            .relative()
            .flex()
            .flex_col()
            .when(!triggered, |el| el.size_full())
            .children(button);
        if presence.read(cx).is_visible() {
            let outside_state = state.clone();
            let key_state = state.clone();
            let max = overlay::max_size(window.viewport_size());
            let anchored = presentation == Presentation::Anchored;
            let panel = overlay::surface(presentation, window, cx)
                .id("popover-panel")
                .key_context(KEY_CONTEXT)
                .role(Role::Dialog)
                .when_some(panel_label, |el, label| el.aria_label(label))
                .track_focus(&state.read(cx).focus)
                .occlude()
                .when(anchored, |el| {
                    el.max_w(max.width).max_h(max.height.max(m.row))
                })
                .text_color(p.ink_1)
                .overflow_y_scroll()
                .p(space::S12)
                .on_mouse_down_out(move |_, window, cx| {
                    outside_state.update(cx, |this, cx| this.dismiss(window, cx));
                })
                .on_key_down(move |event, window, cx| {
                    if event.keystroke.key == "escape" {
                        key_state.update(cx, |this, cx| this.dismiss(window, cx));
                        cx.stop_propagation();
                    }
                })
                .children(
                    self.content
                        .map(|build| build(PopoverHandle(state.clone()), window, cx)),
                );
            let panel = presence.read(cx).animate(panel, "popover", cx);
            root = root.child(
                Anchored::parent("popover-overlay")
                    .placement(match self.align {
                        PopoverAlign::Start => Placement::BOTTOM_START,
                        PopoverAlign::End => Placement::BOTTOM_END,
                    })
                    .layer(Layer::Popover)
                    .presentation(presentation)
                    .child(panel),
            );
        }
        root
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
mod interaction_tests {
    use super::Popover;
    use gpui::{
        AppContext, Context, IntoElement, ParentElement, Render, TestAppContext, Window, div,
    };
    struct Fixture;
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Popover::new("test-popover")
                .trigger(div().child("Open"))
                .content(div().child("Panel"))
        }
    }
    gpui::actions!(popover_test, [HostBack]);
    /// A page that binds Escape to Back around the popover, like the main window.
    struct Host {
        backs: usize,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            use gpui::{InteractiveElement, Styled};
            div()
                .key_context("PopoverTestHost")
                .size_full()
                .on_action(cx.listener(|this, _: &HostBack, _, _| this.backs += 1))
                .child(
                    Popover::new("test-popover")
                        .trigger(div().child("Open"))
                        .content(div().child("Panel")),
                )
        }
    }
    #[gpui::test]
    fn escape_closes_the_panel_without_reaching_a_page_back_binding(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
            super::bind_keys(cx);
            cx.bind_keys([gpui::KeyBinding::new(
                "escape",
                HostBack,
                Some("PopoverTestHost"),
            )]);
        });
        let window = cx.add_window(|_, _| Host { backs: 0 });
        let Ok(trigger) = cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
            window.focused(cx)
        }) else {
            panic!("could not draw host");
        };
        let Some(trigger) = trigger else {
            panic!("trigger did not receive focus");
        };
        cx.simulate_keystrokes(window.into(), "space");
        let drawn = cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
        });
        assert!(drawn.is_ok(), "could not draw panel: {drawn:?}");
        cx.simulate_keystrokes(window.into(), "escape");
        let closed = cx.update_window(window.into(), |_, window, _| trigger.is_focused(window));
        assert_eq!(closed.ok(), Some(true), "Escape closes the panel");
        let backs = window
            .read_with(cx, |host, _| host.backs)
            .unwrap_or_else(|e| panic!("host: {e}"));
        assert_eq!(backs, 0, "the page's Back binding does not fire");
        // With the panel closed, Escape reaches the page again.
        cx.simulate_keystrokes(window.into(), "escape");
        let backs = window
            .read_with(cx, |host, _| host.backs)
            .unwrap_or_else(|e| panic!("host: {e}"));
        assert_eq!(backs, 1);
    }
    #[gpui::test]
    fn escape_returns_to_trigger(cx: &mut TestAppContext) {
        cx.update(|cx| {
            crate::ui::theme::init(cx);
            crate::ui::theme::set_reduce_motion(true, cx);
        });
        let window = cx.add_window(|_, _| Fixture);
        let Ok(previous) = cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
            let Some(previous) = window.focused(cx) else {
                panic!("trigger did not receive focus");
            };
            previous
        }) else {
            panic!("could not draw trigger");
        };
        cx.simulate_keystrokes(window.into(), "space");
        let drawn = cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            assert!(!previous.is_focused(window));
        });
        assert!(drawn.is_ok(), "could not draw panel: {drawn:?}");
        cx.simulate_keystrokes(window.into(), "escape");
        let returned = cx.update_window(window.into(), |_, window, _| {
            assert!(previous.is_focused(window))
        });
        assert!(returned.is_ok(), "focus return update failed: {returned:?}");
    }
}
