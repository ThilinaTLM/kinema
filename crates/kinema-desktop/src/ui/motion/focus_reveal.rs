//! Keeps keyboard and remote focus on screen.
//!
//! GPUI moves focus without scrolling, so a control below the fold could take
//! focus unseen. While its focus shows, a control paints a [`mark`]
//! (`Pressable`, `Segmented` and `TextInput` do). A scrolling page puts
//! [`FocusReveal::start`] before its content and [`FocusReveal::end`] after it,
//! which scrolls a **newly** focused control into view, so the wheel can still
//! scroll it away.
use std::{cell::RefCell, rc::Rc};

use gpui::{prelude::*, *};

use super::interaction::focus_visible;
use crate::ui::theme::space;

/// The focused control painted last in this frame.
#[derive(Default)]
struct Marked(Option<(WeakFocusHandle, Bounds<Pixels>)>);
impl Global for Marked {}

/// Records where the control holding `focus` is, while its focus shows. Add it
/// as a child of the (relative) control.
pub fn mark(focus: &FocusHandle, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
    let focus = focus_visible(focus, window, cx).then(|| focus.downgrade())?;
    Some(
        canvas(
            move |bounds, _, cx| cx.default_global::<Marked>().0 = Some((focus, bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0(),
    )
}

/// One scrolling page's focus follower.
#[derive(Clone, Default)]
pub struct FocusReveal(Rc<RefCell<Option<WeakFocusHandle>>>);
impl FocusReveal {
    /// First child of the page: forgets controls outside it (the header).
    pub fn start(&self) -> impl IntoElement + use<> {
        canvas(
            |_, _, cx| cx.default_global::<Marked>().0 = None,
            |_, _, _, _| {},
        )
        .absolute()
        .size(Pixels::ZERO)
    }
    /// Last child of the page that `scroll` tracks.
    pub fn end(&self, scroll: &ScrollHandle) -> impl IntoElement + use<> {
        let (shown, scroll) = (self.0.clone(), scroll.clone());
        canvas(
            move |_, window, cx| {
                let marked = cx.default_global::<Marked>().0.take();
                let Some((focus, control)) = marked else {
                    *shown.borrow_mut() = None;
                    return;
                };
                if shown.borrow_mut().replace(focus.clone()) == Some(focus) {
                    return;
                }
                let view = scroll.bounds();
                let offset = scroll.offset();
                let y = reveal(
                    offset.y,
                    control.top() - view.top(),
                    control.bottom() - view.top(),
                    view.size.height,
                )
                .clamp(-scroll.max_offset().y, Pixels::ZERO);
                if y != offset.y {
                    scroll.set_offset(point(offset.x, y));
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size(Pixels::ZERO)
    }
}

/// The scroll offset nearest to `offset` that shows `top..bottom` (measured
/// from the view's top) within `room`, with space for its light. A control
/// taller than the view shows its top.
fn reveal(offset: Pixels, top: Pixels, bottom: Pixels, room: Pixels) -> Pixels {
    let (top, bottom) = (top - space::S24, bottom + space::S24);
    if top < Pixels::ZERO {
        offset - top
    } else if bottom > room {
        offset - (bottom - room).min(top)
    } else {
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::reveal;
    use ::core::prelude::v1::test;
    use gpui::px;

    #[test]
    fn a_control_is_revealed_by_the_shortest_scroll() {
        let room = px(400.);
        assert_eq!(reveal(px(-50.), px(100.), px(140.), room), px(-50.));
        assert_eq!(reveal(px(-50.), px(420.), px(460.), room), px(-134.));
        assert_eq!(reveal(px(-50.), px(-10.), px(30.), room), px(-16.));
        // Taller than the view: its top.
        assert_eq!(reveal(px(0.), px(124.), px(900.), room), px(-100.));
    }
}
