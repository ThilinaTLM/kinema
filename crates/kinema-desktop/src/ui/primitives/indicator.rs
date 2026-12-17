//! The gliding selection indicator shared by `Segmented` (a raised thumb
//! under the selected option) and `Tabs` (a glowing lamp underline).
//!
//! The selected option's bounds are only known after layout, so the
//! indicator is **painted**, not laid out: the row's `on_children_prepainted`
//! records the selected option's bounds (relative to the row) in the same
//! frame, and a canvas painted first (under the options) draws the indicator
//! where a [`Glide`] spring puts it. Selecting another option retargets the
//! spring (`TOGGLE`, keeping velocity); moving the indicator never relayouts.
//! While it moves the canvas requests the next frame; at rest it requests
//! none. Reduced motion snaps.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{prelude::*, *};

use crate::ui::motion::{self, Glide, transition::TOGGLE};

/// What the indicator looks like.
#[derive(Clone)]
pub(crate) enum Indicator {
    /// A rounded fill covering the option, with its own light.
    Thumb {
        fill: Hsla,
        radius: Pixels,
        shadows: Vec<BoxShadow>,
    },
    /// A bar along the option's bottom edge, inset from its sides.
    Underline {
        color: Hsla,
        thickness: Pixels,
        inset_x: Pixels,
        bottom: Pixels,
        shadows: Vec<BoxShadow>,
    },
}

#[derive(Default)]
struct Shared {
    /// The selected option's bounds relative to the row, from this frame's
    /// prepaint.
    target: Cell<Option<Bounds<Pixels>>>,
    glide: RefCell<Glide>,
}

impl Indicator {
    fn paint(&self, at: Bounds<Pixels>, window: &mut Window) {
        match self {
            Indicator::Thumb {
                fill: color,
                radius,
                shadows,
            } => {
                let radii = Corners::all(*radius);
                window.paint_drop_shadows(at, radii, shadows);
                window.paint_quad(fill(at, *color).corner_radii(*radius));
                window.paint_inset_shadows(at, radii, shadows);
            }
            Indicator::Underline {
                color,
                thickness,
                inset_x,
                bottom,
                shadows,
            } => {
                let width = (at.size.width - *inset_x * 2.).max(Pixels::ZERO);
                let bar = Bounds::new(
                    point(at.left() + *inset_x, at.bottom() - *bottom - *thickness),
                    size(width, *thickness),
                );
                let radii = Corners::all(*thickness);
                window.paint_drop_shadows(bar, radii, shadows);
                window.paint_quad(fill(bar, *color).corner_radii(*thickness));
            }
        }
    }
}

/// Lay `options` out in `row` with `indicator` gliding under the option at
/// `selected` (none when `None`). `id` keys the spring; it must be stable.
/// `row` must not add other children: options are matched by position.
pub(crate) fn gliding_row(
    id: impl Into<ElementId>,
    row: Div,
    options: Vec<AnyElement>,
    selected: Option<usize>,
    indicator: Indicator,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let shared = window
        .use_keyed_state(id, cx, |_, _| Rc::new(Shared::default()))
        .read(cx)
        .clone();
    let motion = motion::resolve(TOGGLE, cx);
    let painter = shared.clone();
    let layer = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let Some(target) = painter.target.get() else {
                return;
            };
            let (at, moving) = painter.glide.borrow_mut().step(target, motion);
            indicator.paint(at + bounds.origin, window);
            if moving {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .inset_0();
    row.child(layer)
        .children(options)
        .on_children_prepainted(move |bounds, _, _| {
            let Some(row) = bounds.first() else { return };
            shared.target.set(
                selected
                    .and_then(|index| bounds.get(index + 1))
                    .map(|option| Bounds::new(option.origin - row.origin, option.size)),
            );
        })
}
