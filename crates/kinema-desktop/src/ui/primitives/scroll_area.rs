//! Vertical scrolling with an overlay scrollbar and keyboard scrolling.
//!
//! Accessibility: the viewport is a focusable `ScrollView` (named by
//! [`ScrollArea::label`] when given) with one tab stop and a focus ring.
//! Up/Down scroll by a line, PageUp/PageDown by a page, Home/End jump to the
//! ends. The overlay scrollbar is pointer-only and hidden from assistive
//! technology; scrolling itself is not announced.
//!
//! Lamp: the scrollbar is a thin, low-opacity ink thumb (4 px, 6 px and
//! brighter under the pointer) that appears while scrolling and fades out
//! after `SCROLLBAR_IDLE`; it never takes layout space.
use crate::ui::theme::layout::controls;
use crate::ui::theme::opacity;
use crate::{
    ui::motion::{
        self,
        interaction::{focus_ring, focus_visible},
        transition::CROSSFADE,
    },
    ui::theme::{metrics, palette, size, space},
};
use gpui::{prelude::*, *};
use std::{cell::Cell, rc::Rc, time::Instant};

/// Offset targets for a scroll key: `offset` is the current (non-positive)
/// vertical offset, `max` the scrollable extent. `None` for other keys.
fn key_target(key: &str, offset: Pixels, viewport: Pixels, max: Pixels) -> Option<Pixels> {
    let line = space::S32;
    let target = match key {
        "up" => offset + line,
        "down" => offset - line,
        "pageup" => offset + viewport,
        "pagedown" => offset - viewport,
        "home" => Pixels::ZERO,
        "end" => -max,
        _ => return None,
    };
    Some(target.clamp(-max, Pixels::ZERO))
}

fn thumb_height(handle: &ScrollHandle) -> Pixels {
    let viewport = handle.bounds().size.height;
    let content = viewport + handle.max_offset().y;
    if content <= Pixels::ZERO {
        return viewport;
    }
    (viewport * (viewport / content))
        .max(controls::SCROLLBAR_THUMB_MIN)
        .min(viewport)
}
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    handle: ScrollHandle,
    gutter: Pixels,
    label: Option<SharedString>,
    children: Vec<AnyElement>,
}
impl ScrollArea {
    pub fn new(id: impl Into<ElementId>, handle: ScrollHandle) -> Self {
        Self {
            id: id.into(),
            handle,
            gutter: Pixels::ZERO,
            label: None,
            children: Vec::new(),
        }
    }
    /// Reserve end padding so content never touches the overlay scrollbar.
    /// Full-bleed pages leave it off; columns beside other content use it.
    /// Accessible name of the scroll region.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    pub fn gutter(mut self, gutter: Pixels) -> Self {
        self.gutter = gutter;
        self
    }
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }
    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.children
            .extend(children.into_iter().map(IntoElement::into_any_element));
        self
    }
}
impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let focus = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let ring = focus_visible(&focus, window, cx);
        let keys = self.handle.clone();
        let paint_handle = self.handle.clone();
        let pointer = self.handle.clone();
        let drag = window
            .use_keyed_state(self.id.clone(), cx, |_, _| {
                std::rc::Rc::new(std::cell::Cell::new(None::<(Pixels, Pixels)>))
            })
            .read(cx)
            .clone();
        let start_drag = drag.clone();
        let release_drag = drag.clone();
        let release_outside = drag.clone();
        let drag_handle = self.handle.clone();
        let activity = window
            .use_keyed_state((self.id.clone(), "activity"), cx, |_, _| {
                Rc::new(Cell::new((Pixels::ZERO, Instant::now())))
            })
            .read(cx)
            .clone();
        let fade_drag = drag.clone();
        let smooth = window
            .use_keyed_state((self.id.clone(), "wheel"), cx, |_, _| {
                motion::SmoothWheel::new()
            })
            .read(cx)
            .clone();
        let wheel = smooth.listener(&self.handle, motion::Axis::Y, window, cx);
        let probe = smooth.probe(&self.handle);
        let fade = motion::resolve(CROSSFADE, cx);
        let reduced = motion::reduced(cx);
        div()
            .id(self.id)
            .relative()
            .size_full()
            .min_h_0()
            .on_mouse_move(move |event, window, cx| {
                if let Some((start_y, start_offset)) = drag.get() {
                    let max = drag_handle.max_offset().y;
                    let travel = drag_handle.bounds().size.height - thumb_height(&drag_handle);
                    if travel > Pixels::ZERO {
                        let mut offset = drag_handle.offset();
                        offset.y = (start_offset - max * ((event.position.y - start_y) / travel))
                            .clamp(-max, Pixels::ZERO);
                        drag_handle.set_offset(offset);
                        window.refresh();
                    }
                    cx.stop_propagation();
                }
            })
            .on_mouse_up(MouseButton::Left, move |_, _, _| release_drag.set(None))
            .on_mouse_up_out(MouseButton::Left, move |_, _, _| release_outside.set(None))
            .child(probe)
            .child(
                div()
                    .id("viewport")
                    .role(Role::ScrollView)
                    .when_some(self.label.clone(), |el, label| el.aria_label(label))
                    .size_full()
                    .pr(self.gutter)
                    .overflow_y_scroll()
                    .track_scroll(&self.handle)
                    .on_scroll_wheel(wheel)
                    .track_focus(&focus)
                    .tab_stop(true)
                    .on_key_down(move |event, window, cx| {
                        let mut offset = keys.offset();
                        let Some(y) = key_target(
                            event.keystroke.key.as_str(),
                            offset.y,
                            keys.bounds().size.height,
                            keys.max_offset().y,
                        ) else {
                            return;
                        };
                        offset.y = y;
                        keys.set_offset(offset);
                        window.refresh();
                        cx.stop_propagation();
                    })
                    .children(self.children),
            )
            .child(
                div()
                    .id("scrollbar")
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(controls::SCROLLBAR_HOVER_WIDTH)
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        let bounds = pointer.bounds();
                        let max = pointer.max_offset().y;
                        let height = thumb_height(&pointer);
                        let travel = bounds.size.height - height;
                        if max > Pixels::ZERO && travel > Pixels::ZERO {
                            let top =
                                bounds.top() + travel * (-pointer.offset().y / max).clamp(0.0, 1.0);
                            if event.position.y < top || event.position.y > top + height {
                                let fraction = ((event.position.y - bounds.top() - height / 2.0)
                                    / travel)
                                    .clamp(0.0, 1.0);
                                let mut offset = pointer.offset();
                                offset.y = -max * fraction;
                                pointer.set_offset(offset);
                                window.refresh();
                            }
                            start_drag.set(Some((event.position.y, pointer.offset().y)));
                        }
                        cx.stop_propagation();
                    })
                    .child(
                        canvas(
                            move |_, _, _| (),
                            move |bounds, _, window, _| {
                                let viewport = paint_handle.bounds().size.height;
                                let max = paint_handle.max_offset().y;
                                if max <= Pixels::ZERO || viewport <= Pixels::ZERO {
                                    return;
                                }
                                let fraction = viewport / (viewport + max);
                                let height = (bounds.size.height * fraction)
                                    .max(controls::SCROLLBAR_THUMB_MIN)
                                    .min(bounds.size.height);
                                let progress = (-paint_handle.offset().y / max).clamp(0.0, 1.0);
                                let top = bounds.top() + (bounds.size.height - height) * progress;
                                // Fade: full while scrolling/dragging/hovered, then ease to idle.
                                let offset = paint_handle.offset().y;
                                let (last, _) = activity.get();
                                if (last - offset).abs() > size::SUBPIXEL {
                                    activity.set((offset, Instant::now()));
                                }
                                let pointed = fade_drag.get().is_some()
                                    || bounds.contains(&window.mouse_position());
                                let active = pointed;
                                let alpha = if reduced || active {
                                    1.0
                                } else {
                                    let hold = crate::ui::theme::motion::timing::SCROLLBAR_IDLE;
                                    let elapsed = activity.get().1.elapsed();
                                    let t = if elapsed <= hold {
                                        window.request_animation_frame();
                                        0.0
                                    } else if fade.is_instant() {
                                        1.0
                                    } else {
                                        // Fades over twice the preset duration.
                                        let t = ((elapsed - hold).as_secs_f32()
                                            / (fade.duration.as_secs_f32() * 2.0))
                                            .min(1.0);
                                        if t < 1.0 {
                                            window.request_animation_frame();
                                        }
                                        fade.progress_at(t)
                                    };
                                    1.0 - t
                                };
                                if alpha <= 0.0 {
                                    return;
                                }
                                // Slim rounded thumb inset from the edge; widens on hover.
                                let (width, ink) = if pointed {
                                    (
                                        controls::SCROLLBAR_THUMB_HOVER,
                                        opacity::SCROLLBAR_INK_HOVER,
                                    )
                                } else {
                                    (controls::SCROLLBAR_THUMB, opacity::SCROLLBAR_INK)
                                };
                                let width = bounds.size.width.min(width);
                                let left = bounds.right() - width - space::S2;
                                window.paint_quad(
                                    fill(
                                        Bounds::new(point(left, top), size(width, height)),
                                        p.ink_1.opacity(ink * alpha),
                                    )
                                    .corner_radii(width / 2.0),
                                );
                            },
                        )
                        .size_full(),
                    ),
            )
            .when(ring, |el| el.child(focus_ring(&p, &m, Pixels::ZERO)))
    }
}

#[cfg(test)]
mod tests {
    use super::key_target;
    use gpui::px;

    #[test]
    fn keys_scroll_and_clamp_to_the_extent() {
        let (view, max) = (px(400.0), px(1000.0));
        assert_eq!(key_target("home", px(-500.0), view, max), Some(px(0.0)));
        assert_eq!(key_target("end", px(0.0), view, max), Some(px(-1000.0)));
        assert_eq!(key_target("pagedown", px(0.0), view, max), Some(px(-400.0)));
        assert_eq!(key_target("pageup", px(-100.0), view, max), Some(px(0.0)));
        assert_eq!(key_target("down", px(-990.0), view, max), Some(px(-1000.0)));
        assert!(key_target("up", px(-100.0), view, max) > Some(px(-100.0)));
        assert_eq!(key_target("a", px(0.0), view, max), None);
        // No overflow: nothing to scroll.
        assert_eq!(key_target("end", px(0.0), view, px(0.0)), Some(px(0.0)));
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(clippy::unwrap_used)]
mod wheel_tests {
    use super::ScrollArea;
    use crate::ui::theme::{self, layout::controls};
    use ::core::prelude::v1::test;
    use gpui::{prelude::*, *};
    use std::time::{Duration, Instant};

    struct Fixture(ScrollHandle);
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                ScrollArea::new("wheel-area", self.0.clone())
                    .children((0..200).map(|i| div().child(format!("Row {i}")))),
            )
        }
    }

    fn setup(
        reduced: bool,
        cx: &mut TestAppContext,
    ) -> (ScrollHandle, WindowHandle<Fixture>, VisualTestContext) {
        cx.update(|cx| {
            theme::init(cx);
            theme::set_reduce_motion(reduced, cx);
        });
        let handle = ScrollHandle::new();
        let window = cx.add_window({
            let handle = handle.clone();
            move |_, _| Fixture(handle)
        });
        let visual = VisualTestContext::from_window(window.into(), cx);
        visual.simulate_resize(size(px(400.), px(300.)));
        draw(window, cx);
        assert!(handle.max_offset().y > Pixels::ZERO);
        (handle, window, visual)
    }

    fn draw(window: WindowHandle<Fixture>, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
    }

    fn wheel(visual: &mut VisualTestContext, delta: ScrollDelta) {
        visual.simulate_event(ScrollWheelEvent {
            position: point(px(200.), px(150.)),
            delta,
            ..Default::default()
        });
    }

    #[gpui::test]
    fn a_wheel_notch_glides_instead_of_jumping(cx: &mut TestAppContext) {
        let (handle, window, mut visual) = setup(false, cx);
        let expected = controls::WHEEL_LINE * -3.;
        wheel(&mut visual, ScrollDelta::Lines(point(0., -3.)));
        assert_eq!(handle.offset().y, Pixels::ZERO, "no jump on the event");
        let start = Instant::now();
        let mut intermediate = false;
        while handle.offset().y != expected {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "glide never settled"
            );
            std::thread::sleep(Duration::from_millis(8));
            cx.update_window(window.into(), |_, window, cx| {
                window.simulate_next_frame(cx)
            })
            .unwrap();
            let y = handle.offset().y;
            intermediate |= y < Pixels::ZERO && y > expected;
            assert!(y <= Pixels::ZERO && y >= expected, "{y:?}");
        }
        assert!(intermediate, "the notch passed through in-between offsets");
    }

    #[gpui::test]
    fn touchpad_and_reduced_motion_scroll_at_once_by_the_notch_distance(cx: &mut TestAppContext) {
        let (handle, _, mut visual) = setup(false, cx);
        wheel(&mut visual, ScrollDelta::Pixels(point(px(0.), px(-40.))));
        assert_eq!(handle.offset().y, px(-40.));

        let (handle, _, mut visual) = setup(true, cx);
        let expected = controls::WHEEL_LINE * -3.;
        wheel(&mut visual, ScrollDelta::Lines(point(0., -3.)));
        assert_eq!(handle.offset().y, expected);
    }
}
