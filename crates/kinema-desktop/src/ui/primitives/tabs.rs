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
use std::{cell::Cell, ops::Range, rc::Rc};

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
    scrollable: bool,
}

/// A scrolling strip and the tab it last brought into view.
#[derive(Clone, Default)]
struct Strip {
    scroll: ScrollHandle,
    shown: Rc<Cell<Option<usize>>>,
}

/// The scroll offset nearest to `offset` that shows `tab` (its span along the
/// strip, measured from the strip's start edge) within `room`.
fn reveal(offset: Pixels, tab: Range<Pixels>, room: Pixels) -> Pixels {
    if tab.start < Pixels::ZERO {
        offset - tab.start
    } else if tab.end > room {
        offset - (tab.end - room).min(tab.start)
    } else {
        offset
    }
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
            scrollable: false,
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
    /// Narrow rows: the tabs shrink to the room there is and scroll sideways,
    /// with the selected tab brought into view whenever it changes.
    pub fn scrollable(mut self) -> Self {
        self.scrollable = true;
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
        let ring = focus_visible(&focus, window, cx);
        let strip = window
            .use_keyed_state((self.id.clone(), "strip"), cx, |_, _| Strip::default())
            .read(cx)
            .clone();
        let scrollable = self.scrollable;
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
                let follow = (scrollable && active).then(|| {
                    let strip = strip.clone();
                    canvas(
                        move |tab, window, _| {
                            if strip.shown.replace(Some(index)) == Some(index) {
                                return;
                            }
                            let view = strip.scroll.bounds();
                            let offset = strip.scroll.offset();
                            let x = reveal(
                                offset.x,
                                tab.left() - view.left()..tab.right() - view.left(),
                                view.size.width,
                            );
                            if x != offset.x {
                                strip.scroll.set_offset(point(x, offset.y));
                                window.request_animation_frame();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0()
                });
                Pressable::new(("tab", index), Role::Tab)
                    .name(label.clone())
                    .selected(active)
                    // The group holds focus, so arrows and the ring follow the selection.
                    .focusable(false)
                    .show_ring(ring && active)
                    .hover_ink(if active { p.ink_1 } else { p.ink_3 }, p.ink_1)
                    .h(m.control(self.size))
                    .min_w(m.control(self.size))
                    .px(TAB_PAD_X)
                    .flex_none()
                    .whitespace_nowrap()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::CONTROL)
                    .text(TextRole::Body)
                    .weight(Weight::Semibold)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .child(label)
                    .children(follow)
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
            .map(|el| {
                if scrollable {
                    el.flex()
                        .min_w_0()
                        .overflow_x_scroll()
                        .track_scroll(&strip.scroll)
                } else {
                    el.flex_none()
                }
            })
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
                div().relative().flex_none().flex().gap(space::S2),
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

#[cfg(test)]
mod tests {
    use super::reveal;
    use ::core::prelude::v1::test;
    use gpui::px;

    #[test]
    fn a_strip_scrolls_just_enough_to_show_the_selected_tab() {
        let room = px(200.);
        // In view: unchanged. Past the end or the start: flush with that edge.
        assert_eq!(reveal(px(-30.), px(10.)..px(90.), room), px(-30.));
        assert_eq!(reveal(px(-30.), px(180.)..px(260.), room), px(-90.));
        assert_eq!(reveal(px(-90.), px(-40.)..px(40.), room), px(-50.));
        // Longer than the strip: its start shows.
        assert_eq!(reveal(px(0.), px(50.)..px(400.), room), px(-50.));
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
