//! Lamp light tokens: depth comes from light, not lines.
//!
//! - [`rim`] / [`rim_strong`]: the key light, a 1 px inset highlight along the
//!   top edge of a raised surface. Inset shadows are drawn inside the bounds
//!   and never change layout.
//! - [`lift_1`]..[`lift_3`]: paired soft shadows (a tight contact shadow plus
//!   a wide ambient one) for raised, hovered and floating surfaces.
//! - [`halo`]: the focus light, a 2 px `accent_text` ring outside the edge plus
//!   a glow. Put it on an opaque host: GPUI paints outer shadows as a filled
//!   shape under the element, so a transparent host shows the fill through.
//! - [`glow`]: a colored bloom (the primary button on hover, lamp markers).
//!
//! Combine layers with [`stack`]; pass the result to `Styled::shadow`.

use gpui::{BoxShadow, Hsla, Pixels, px};

use super::Palette;

/// Concatenate shadow layers: `stack([rim(p), lift_1(p)])`.
pub fn stack<const N: usize>(layers: [Vec<BoxShadow>; N]) -> Vec<BoxShadow> {
    layers.into_iter().flatten().collect()
}

fn top_highlight(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(1.0), color).inset()]
}

/// Key-light rim of a raised surface (rows, cards, controls at rest).
pub fn rim(p: &Palette) -> Vec<BoxShadow> {
    top_highlight(p.rim)
}

/// Stronger rim for floating surfaces (menus, toasts, the segmented thumb).
pub fn rim_strong(p: &Palette) -> Vec<BoxShadow> {
    top_highlight(p.rim_strong)
}

/// Rim of a primary (lamp) fill: a brighter white highlight on orange.
pub fn rim_accent() -> Vec<BoxShadow> {
    top_highlight(Hsla::white().opacity(ACCENT_RIM))
}

const ACCENT_RIM: f32 = 0.28;

/// One lift layer: `(y offset, blur, alpha)`.
type Layer = (f32, f32, f32);

fn lift(p: &Palette, layers: [Layer; 2]) -> Vec<BoxShadow> {
    layers
        .into_iter()
        .map(|(y, blur, alpha)| {
            BoxShadow::new(px(0.0), px(y), p.shadow.opacity(alpha * p.shadow.a))
                .blur_radius(px(blur))
        })
        .collect()
}

/// Raised at rest: posters and cards (0 1 2 / 0 4 12).
pub fn lift_1(p: &Palette) -> Vec<BoxShadow> {
    lift(p, [(1.0, 2.0, 0.40), (4.0, 12.0, 0.28)])
}

/// Hovered or tooltips (0 2 6 / 0 16 36).
pub fn lift_2(p: &Palette) -> Vec<BoxShadow> {
    lift(p, [(2.0, 6.0, 0.45), (16.0, 36.0, 0.45)])
}

/// Floating: menus, popovers, toasts and sheets (0 4 10 / 0 28 64).
pub fn lift_3(p: &Palette) -> Vec<BoxShadow> {
    lift(p, [(4.0, 10.0, 0.50), (28.0, 64.0, 0.60)])
}

/// Width of the focus halo's solid ring.
pub const HALO_WIDTH: Pixels = px(2.0);
const HALO_BLUR: Pixels = px(18.0);

/// Focus light: a [`HALO_WIDTH`] `accent_text` ring plus an `accent_glow`
/// bloom, both outside the host's edge. It never moves layout.
pub fn halo(p: &Palette) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), p.accent_glow)
            .blur_radius(HALO_BLUR)
            .spread_radius(HALO_WIDTH),
        BoxShadow::new(px(0.0), px(0.0), p.accent_text).spread_radius(HALO_WIDTH),
    ]
}

/// A soft colored bloom under the host, offset down (`0 6 22 -4`).
pub fn glow(color: Hsla) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(6.0), color)
            .blur_radius(px(22.0))
            .spread_radius(px(-4.0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rims_are_one_pixel_inset_top_highlights() {
        for p in [Palette::dark(), Palette::light()] {
            for (shadow, color) in [(rim(&p), p.rim), (rim_strong(&p), p.rim_strong)] {
                assert_eq!(shadow.len(), 1);
                assert!(shadow[0].inset);
                assert_eq!(shadow[0].offset.y, px(1.0));
                assert_eq!(shadow[0].blur_radius, px(0.0));
                assert_eq!(shadow[0].color, color);
            }
        }
    }

    #[test]
    fn lifts_pair_two_outer_layers_and_grow() {
        let p = Palette::dark();
        let lifts = [lift_1(&p), lift_2(&p), lift_3(&p)];
        for l in &lifts {
            assert_eq!(l.len(), 2);
            assert!(l.iter().all(|s| !s.inset));
        }
        for pair in lifts.windows(2) {
            assert!(pair[0][1].blur_radius < pair[1][1].blur_radius);
            assert!(pair[0][1].offset.y < pair[1][1].offset.y);
        }
        // Light mode scales every layer by the palette's shadow alpha.
        let light = Palette::light();
        assert!(lift_1(&light)[0].color.a < lift_1(&p)[0].color.a);
    }

    #[test]
    fn halo_rings_outside_with_accent_text_and_glow() {
        let p = Palette::dark();
        let h = halo(&p);
        assert!(h.iter().all(|s| !s.inset && s.spread_radius == HALO_WIDTH));
        assert_eq!(h[1].color, p.accent_text);
        assert_eq!(h[0].color, p.accent_glow);
        assert_eq!(stack([rim(&p), halo(&p)]).len(), 3);
    }
}
