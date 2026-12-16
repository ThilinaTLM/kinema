//! `MediaCard`: the raised, clipped container for media tiles.
//!
//! Lamp: a `surface_2` card with the key-light rim and `lift_1`, `POSTER`
//! radius and an inset inner edge. On hover the card never moves: it blends
//! to `lift_2` and its edge brightens, driven by the same [`CardHover`]
//! springs as the poster card. An accent edge (next up) is a lamp ring
//! drawn inside. The card fills its host, which owns identity, focus,
//! clicks and context menus.
use crate::{
    ui::motion::{self, CardHover, interaction},
    ui::theme::{lighting, opacity, palette, radius, size},
};
use gpui::{prelude::*, *};
use std::time::Instant;

struct HoverState {
    hover: CardHover,
    origin: Instant,
    hovered: bool,
}

#[derive(IntoElement)]
pub struct MediaCard {
    id: ElementId,
    accent_edge: bool,
    children: Vec<AnyElement>,
}

impl MediaCard {
    /// `id` must be stable across renders: it keys the hover tween.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            accent_edge: false,
            children: Vec::new(),
        }
    }
    /// Accent edge, e.g. for the next-up episode.
    pub fn accent_edge(mut self, accent: bool) -> Self {
        self.accent_edge = accent;
        self
    }
}

impl ParentElement for MediaCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for MediaCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| HoverState {
            hover: CardHover::default(),
            origin: Instant::now(),
            hovered: false,
        });
        let reduced = cx.reduce_motion() || motion::reduced(cx);
        let (lift, animating) = state.update(cx, |s, _| {
            let now = s.origin.elapsed().as_secs_f32() * 1000.;
            s.hover.set_hovered(now, s.hovered, reduced);
            (s.hover.values(now).light, !s.hover.settled(now))
        });
        if animating {
            window.request_animation_frame();
        }
        let edge = if self.accent_edge {
            p.accent.opacity(opacity::SELECTED_EDGE_STRONG)
        } else {
            interaction::mix(p.poster_edge, p.poster_edge_hover, lift)
        };
        let mut light = lighting::rim(&p);
        light.extend(interaction::lerp_shadows(
            &lighting::lift_1(&p),
            &lighting::lift_2(&p),
            lift,
        ));
        div()
            .id(self.id)
            .size_full()
            .relative()
            .rounded(radius::POSTER)
            .bg(p.surface_2)
            .shadow(light)
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(radius::POSTER)
                    .children(self.children),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius::POSTER)
                    .shadow(vec![
                        BoxShadow::new(Pixels::ZERO, Pixels::ZERO, edge)
                            .spread_radius(if self.accent_edge {
                                size::HAIRLINE * 2.
                            } else {
                                size::HAIRLINE
                            })
                            .inset(),
                    ]),
            )
            .on_hover(move |hovered, window, cx| {
                state.update(cx, |s, _| s.hovered = *hovered);
                window.refresh();
            })
    }
}
