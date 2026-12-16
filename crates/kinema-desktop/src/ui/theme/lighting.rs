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

/// A client-decorated window panel: tight enough to fit the frame's
/// transparent border (0 1 3 / 0 3 9).
pub fn window_lift(p: &Palette) -> Vec<BoxShadow> {
    lift(p, [(1.0, 3.0, 0.45), (3.0, 9.0, 0.50)])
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

/// A solid ring of `width` around the element, following its radius (the
/// scrub knob's soft halo).
pub fn ring(color: Hsla, width: Pixels) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(0.0), color).spread_radius(width)]
}

/// The inner edge of artwork (posters, stills, photos): a 1 px line inside
/// the bounds, following the corner radius. Pass `poster_edge`, or
/// `poster_edge_hover` (or a blend) while hovered.
pub fn inner_edge(color: Hsla) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), color)
            .spread_radius(px(1.0))
            .inset(),
    ]
}

/// Rim of a hovered primary (lamp) fill: the highlight brightens a little.
pub fn rim_accent_hover() -> Vec<BoxShadow> {
    top_highlight(Hsla::white().opacity(ACCENT_RIM_HOVER))
}

const ACCENT_RIM_HOVER: f32 = 0.32;

/// An inset shadow of the palette's shadow color (scaled by its alpha).
fn inset_shade(p: &Palette, y: f32, blur: f32, alpha: f32) -> BoxShadow {
    BoxShadow::new(px(0.0), px(y), p.shadow.opacity(alpha * p.shadow.a))
        .blur_radius(px(blur))
        .inset()
}

/// A sunken track (segmented control, switch): `inset 0 1 2` at 50 %.
pub fn well(p: &Palette) -> Vec<BoxShadow> {
    vec![inset_shade(p, 1.0, 2.0, 0.50)]
}

/// A field at rest: `inset 0 1 2` at 45 %, a touch lighter than a track.
pub fn field(p: &Palette) -> Vec<BoxShadow> {
    vec![inset_shade(p, 1.0, 2.0, 0.45)]
}

/// A focused field: a 1.5 px `accent_text` ring inside the edge plus an
/// outer `accent_glow` (`0 0 16 -2`). Put it on the brightened (opaque) fill.
pub fn field_focus(p: &Palette) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), p.accent_text)
            .spread_radius(FIELD_RING)
            .inset(),
        BoxShadow::new(px(0.0), px(0.0), p.accent_glow)
            .blur_radius(px(16.0))
            .spread_radius(px(-2.0)),
    ]
}

/// An invalid field: a 1.5 px `err` ring inside the edge.
pub fn field_invalid(p: &Palette) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), p.err)
            .spread_radius(FIELD_RING)
            .inset(),
    ]
}

/// Width of a field's focus and invalid rings.
pub const FIELD_RING: Pixels = px(1.5);

/// The segmented thumb: `rim_strong` plus a tight contact shadow (`0 1 3`).
pub fn thumb(p: &Palette) -> Vec<BoxShadow> {
    let mut layers = rim_strong(p);
    layers.push(
        BoxShadow::new(px(0.0), px(1.0), p.shadow.opacity(0.45 * p.shadow.a)).blur_radius(px(3.0)),
    );
    layers
}

/// The switch knob's contact shadow (`0 1 3` at 50 %).
pub fn knob(p: &Palette) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(1.0), p.shadow.opacity(0.50 * p.shadow.a)).blur_radius(px(3.0))]
}

/// The light around a lamp marker (selection bar, tab underline): `0 0 10`.
pub fn marker(p: &Palette) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(0.0), p.accent_glow).blur_radius(px(10.0))]
}

/// The glowing head of a progress bar: `0 0 12 3`.
pub fn bead(p: &Palette) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.0), px(0.0), p.accent_glow)
            .blur_radius(px(12.0))
            .spread_radius(px(3.0)),
    ]
}

/// The [`halo`] for hosts that are not opaque (ghost buttons, text tabs,
/// rows at rest): GPUI fills an outer shadow under its whole element, so a
/// translucent host would show the glow through its face. Instead the halo
/// is drawn as rings outside the edge, each `(outset, color)` a
/// [`HALO_WIDTH`] band starting `outset` beyond the host's edge: the solid
/// `accent_text` ring, then three fading `accent_glow` bands for the bloom.
pub fn halo_rings(p: &Palette) -> [(Pixels, Hsla); 4] {
    let glow = |alpha: f32| p.accent_glow.opacity(p.accent_glow.a * alpha);
    [
        (HALO_WIDTH, p.accent_text),
        (HALO_WIDTH * 2., glow(0.55)),
        (HALO_WIDTH * 3., glow(0.28)),
        (HALO_WIDTH * 4., glow(0.10)),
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

    #[test]
    fn halo_rings_start_with_the_solid_ring_and_fade_outwards() {
        let p = Palette::dark();
        let rings = halo_rings(&p);
        assert_eq!(rings[0], (HALO_WIDTH, p.accent_text));
        for pair in rings.windows(2) {
            assert!(pair[0].0 < pair[1].0);
        }
        for pair in rings[1..].windows(2) {
            assert!(pair[0].1.a > pair[1].1.a, "the bloom fades out");
        }
    }

    #[test]
    fn field_rings_sit_inside_and_wells_are_inset() {
        let p = Palette::dark();
        assert!(field_focus(&p)[0].inset && !field_focus(&p)[1].inset);
        assert_eq!(field_focus(&p)[0].color, p.accent_text);
        assert_eq!(field_invalid(&p)[0].color, p.err);
        assert!(well(&p).iter().chain(field(&p).iter()).all(|s| s.inset));
        assert!(thumb(&p)[0].inset && !thumb(&p)[1].inset);
    }
}
