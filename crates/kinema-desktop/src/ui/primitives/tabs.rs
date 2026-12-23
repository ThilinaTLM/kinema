//! Text tabs (Discover / Library, seasons): ink-only labels with a lamp
//! underline that glows and glides to the selected tab (the `TOGGLE`
//! spring). For a compact either/or inside a panel use `Segmented`.
//!
//! Accessibility: a `TabList` (named by [`Tabs::label`]) of `Tab`s with
//! `selected`, name, position and set size, and one tab stop: Left/Up and
//! Right/Down move the selection with wraparound, Home/End jump to the ends
//! (selection follows focus). Keyboard focus shows the focus halo on the
//! selected tab. The selected tab has full ink **and** the underline, never
//! colour alone.
use std::rc::Rc;

use gpui::{prelude::*, *};

use crate::{
    ui::motion::interaction::focus_visible,
    ui::primitives::Pressable,
    ui::primitives::indicator::{Indicator, gliding_row},
    ui::primitives::segmented::{ChangeHandler, navigate},
    ui::theme::layout::controls::{INDICATOR_THICKNESS, TAB_PAD_X, TAB_UNDERLINE_BOTTOM},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{ControlSize, lighting, metrics, palette, radius, space},
};

#[derive(IntoElement)]
pub struct Tabs<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<(T, SharedString)>,
    selected: T,
    on_change: Option<ChangeHandler<T>>,
    size: ControlSize,
    label: Option<SharedString>,
}

impl<T: Clone + PartialEq + 'static> Tabs<T> {
    pub fn new(
        id: impl Into<ElementId>,
        options: impl IntoIterator<Item = (T, SharedString)>,
        selected: T,
    ) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().collect(),
            selected,
            on_change: None,
            size: ControlSize::Md,
            label: None,
        }
    }
    /// Tab height (default `Md`).
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
    /// Accessible name of the group.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl<T: Clone + PartialEq + 'static> RenderOnce for Tabs<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let focus = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let ring = focus_visible(&focus, window);
        let selected = self
            .options
            .iter()
            .position(|(value, _)| value == &self.selected);
        let current = selected.unwrap_or(0);
        let options = self.options.clone();
        let keyboard = self.on_change.clone();
        let count = self.options.len();
        let tabs = self
            .options
            .into_iter()
            .enumerate()
            .map(|(index, (value, label))| {
                let active = Some(index) == selected;
                let handler = self.on_change.clone();
                Pressable::new(("tab", index), Role::Tab)
                    .name(label.clone())
                    .selected(active)
                    .tab_stop(false)
                    .show_ring(ring && active)
                    .hover_ink(if active { p.ink_1 } else { p.ink_3 }, p.ink_1)
                    .h(m.control(self.size))
                    .min_w(m.control(self.size))
                    .px(TAB_PAD_X)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::CONTROL)
                    .text(TextRole::Body)
                    .weight(Weight::Semibold)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .child(label)
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &handler {
                            handler(&value, window, cx);
                        }
                    })
                    .into_any_element()
            })
            .collect();
        div()
            .id(self.id.clone())
            .flex_none()
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::TabList)
            .when_some(self.label, |el, label| el.aria_label(label))
            .on_key_down(move |event, window, cx| {
                if let Some(index) = navigate(current, options.len(), &event.keystroke.key) {
                    cx.stop_propagation();
                    if let Some(handler) = &keyboard {
                        handler(&options[index].0, window, cx);
                    }
                }
            })
            .child(gliding_row(
                (self.id, "underline"),
                div().relative().flex().gap(space::S2),
                tabs,
                selected,
                Indicator::Underline {
                    color: p.accent,
                    thickness: INDICATOR_THICKNESS,
                    inset_x: TAB_PAD_X,
                    bottom: TAB_UNDERLINE_BOTTOM,
                    shadows: lighting::marker(&p),
                },
                window,
                cx,
            ))
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(clippy::unwrap_used, reason = "test setup must succeed")]
mod interaction_tests {
    use super::Tabs;
    use gpui::{AppContext, Context, IntoElement, Render, TestAppContext, Window};
    use std::{cell::RefCell, rc::Rc};

    struct Fixture {
        selected: u8,
        seen: Rc<RefCell<Vec<u8>>>,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity().downgrade();
            let seen = self.seen.clone();
            Tabs::new(
                "tabs",
                [(0u8, "Discover".into()), (1, "Library".into())],
                self.selected,
            )
            .label("Scope")
            .on_change(move |value, _, cx| {
                seen.borrow_mut().push(*value);
                let value = *value;
                let _ = this.update(cx, |fixture, cx| {
                    fixture.selected = value;
                    cx.notify();
                });
            })
        }
    }

    #[gpui::test]
    fn arrows_move_and_wrap(cx: &mut TestAppContext) {
        cx.update(crate::ui::theme::init);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.add_window({
            let seen = seen.clone();
            move |_, _| Fixture { selected: 0, seen }
        });
        cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
        })
        .unwrap();
        for key in ["right", "right", "home", "end"] {
            cx.simulate_keystrokes(handle.into(), key);
            cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }
        assert_eq!(*seen.borrow(), vec![1, 0, 0, 1]);
    }
}
