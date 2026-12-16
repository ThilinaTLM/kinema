//! Container-sized content: [`adaptive`] builds its children for the size its
//! parent gives it, in the same frame, and hands them that size and its
//! [`SizeClass`]. Use it for panes whose structure depends on their own width
//! (side panel versus dock, stacked versus side by side); page structure reads
//! [`crate::ui::theme::layout::window_class`] instead.
//!
//! It wraps GPUI's `container_query`, which has these rules:
//!
//! - **The parent decides the size.** The element fills its parent by default
//!   (style it like a `div` to size it otherwise); its content cannot grow or
//!   shrink it, so it is wrong for shrink-wrapped content.
//! - **The content is built during prepaint**, after the rest of the render
//!   pass. Work that must follow the content (focusing a handle the content
//!   creates, for example) belongs inside the closure.
//! - Focus and tab order, hit-testing, keyed element state and accessibility
//!   nodes work for the content as for any child (`interaction_tests` below,
//!   and the `adaptive` lab scene for the accessibility tree).
//!
//! Not interactive itself: it adds no id, role or tab stop.
use crate::ui::theme::layout::SizeClass;
use gpui::{App, ContainerQuery, IntoElement, Pixels, Size, Window, container_query};

/// What [`adaptive`] content is built for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Container {
    /// Size the parent's layout assigned (logical px).
    pub size: Size<Pixels>,
    /// Size class of [`Self::size`].
    pub class: SizeClass,
}

impl Container {
    pub fn new(size: Size<Pixels>) -> Self {
        Self {
            size,
            class: SizeClass::for_size(size),
        }
    }
}

/// Content built for its container's size. The result is `Styled`; it fills
/// its parent unless sized otherwise.
pub fn adaptive<E: IntoElement>(
    render: impl 'static + FnOnce(Container, &mut Window, &mut App) -> E,
) -> ContainerQuery {
    container_query(move |size, window, cx| render(Container::new(size), window, cx))
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    //! Spike for component-library step 2: content built in prepaint keeps
    //! tab stops, hit-testing and keyed state. The test platform has no
    //! accessibility adapter, so the tree is checked in the `adaptive` lab
    //! scene with the QA driver instead.
    use super::{Container, adaptive};
    use crate::ui::theme::layout::WidthClass;
    use gpui::{
        AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, Modifiers,
        ParentElement, Render, StatefulInteractiveElement, Styled, TestAppContext,
        VisualTestContext, Window, WindowHandle, div, prelude::FluentBuilder, px, size,
    };
    use std::{cell::Cell, rc::Rc};

    struct Fixture {
        first: FocusHandle,
        second: FocusHandle,
        clicks: Rc<Cell<usize>>,
        seen: Rc<Cell<Option<Container>>>,
        /// Keyed state entity seen by the content, per frame.
        state: Rc<Cell<Option<Entity<usize>>>>,
        pane: gpui::Pixels,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (first, second) = (self.first.clone(), self.second.clone());
            let (clicks, seen, state) =
                (self.clicks.clone(), self.seen.clone(), self.state.clone());
            div()
                .id("root")
                .size_full()
                .child(div().id("pane").w(self.pane).h(px(300.)).child(adaptive(
                    move |container, window, cx| {
                        seen.set(Some(container));
                        let counter = window.use_keyed_state("counter", cx, |_, _| 0usize);
                        state.set(Some(counter.clone()));
                        let wide = container.class.width == WidthClass::Expanded;
                        div()
                            .id("content")
                            .size_full()
                            .flex()
                            .when(!wide, |el| el.flex_col())
                            .child(
                                div()
                                    .id("first")
                                    .w(px(100.))
                                    .h(px(40.))
                                    .track_focus(&first.tab_stop(true))
                                    .debug_selector(|| "first".into())
                                    .on_click(move |_, _, cx| {
                                        clicks.set(clicks.get() + 1);
                                        counter.update(cx, |n, _| *n += 1);
                                    }),
                            )
                            .child(
                                div()
                                    .id("second")
                                    .w(px(100.))
                                    .h(px(40.))
                                    .track_focus(&second.tab_stop(true)),
                            )
                    },
                )))
        }
    }

    fn setup(cx: &mut TestAppContext, pane: f32) -> (WindowHandle<Fixture>, Rc<Cell<usize>>) {
        cx.update(crate::ui::theme::init);
        let clicks = Rc::new(Cell::new(0));
        let window = cx.add_window({
            let clicks = clicks.clone();
            move |_, cx| Fixture {
                first: cx.focus_handle(),
                second: cx.focus_handle(),
                clicks,
                seen: Rc::default(),
                state: Rc::default(),
                pane: px(pane),
            }
        });
        cx.simulate_window_resize(window.into(), size(px(1200.), px(800.)));
        draw(window, cx);
        (window, clicks)
    }

    fn draw(window: WindowHandle<Fixture>, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }

    #[gpui::test]
    fn content_gets_the_container_size_and_class(cx: &mut TestAppContext) {
        let (window, _) = setup(cx, 900.);
        let seen = window.read_with(cx, |f, _| f.seen.get()).unwrap().unwrap();
        assert_eq!(seen.size, size(px(900.), px(300.)));
        assert_eq!(seen.class.width, WidthClass::Expanded);
        assert!(seen.class.compact_height);
        window
            .update(cx, |f, _, cx| {
                f.pane = px(500.);
                cx.notify();
            })
            .unwrap();
        draw(window, cx);
        let seen = window.read_with(cx, |f, _| f.seen.get()).unwrap().unwrap();
        assert_eq!(seen.size.width, px(500.));
        assert_eq!(seen.class.width, WidthClass::Compact, "same frame, no lag");
    }

    #[gpui::test]
    fn tab_order_reaches_content(cx: &mut TestAppContext) {
        let (window, _) = setup(cx, 900.);
        cx.update_window(window.into(), |_, window, cx| {
            window.focus_next(cx);
            let first = window.focused(cx).expect("first tab stop");
            window.focus_next(cx);
            let second = window.focused(cx).expect("second tab stop");
            window.focus_prev(cx);
            (first, second, window.focused(cx))
        })
        .map(|(first, second, back)| {
            window
                .read_with(cx, |f, _| {
                    assert_eq!(first, f.first, "Tab enters the content");
                    assert_eq!(second, f.second, "Tab moves on inside the content");
                    assert_eq!(back.as_ref(), Some(&f.first), "Shift-Tab returns");
                })
                .unwrap();
        })
        .unwrap();
    }

    #[gpui::test]
    fn clicks_hit_content_and_keyed_state_survives_frames(cx: &mut TestAppContext) {
        let (window, clicks) = setup(cx, 900.);
        let state = |cx: &mut TestAppContext| {
            window
                .read_with(cx, |f, _| f.state.take().expect("keyed state"))
                .unwrap()
        };
        let before = state(cx);
        let mut visual = VisualTestContext::from_window(window.into(), cx);
        let first = visual.debug_bounds("first").expect("content bounds");
        assert_eq!(first.origin, gpui::point(px(0.), px(0.)));
        visual.simulate_click(first.center(), Modifiers::default());
        draw(window, cx);
        visual.simulate_click(first.center(), Modifiers::default());
        draw(window, cx);
        assert_eq!(clicks.get(), 2, "clicks hit the content");
        let after = state(cx);
        assert_eq!(before.entity_id(), after.entity_id(), "same keyed entity");
        assert_eq!(cx.read(|cx| *after.read(cx)), 2, "state kept across frames");
        // A narrower pane rebuilds the content in another layout; the state
        // stays because its key and position in the tree do not change.
        window
            .update(cx, |f, _, cx| {
                f.pane = px(500.);
                cx.notify();
            })
            .unwrap();
        draw(window, cx);
        assert_eq!(state(cx).entity_id(), before.entity_id());
    }
}
