//! Poster-card hover choreography, expressed in motion presets.
//!
//! Posters never move. Enter: the hover **light** (edge, sheen, shadow) and
//! the facts start at once, with no intent delay ([`HOVER`],
//! [`CARD_OVERLAY`]); the four text rows come in at most two stagger groups
//! 20 ms apart, so everything settles in about 200 ms. Exit: everything
//! leaves together ([`CARD_OVERLAY_OUT`]). Every channel is a spring that
//! keeps its velocity when the pointer passes back and forth.

use std::time::Duration;

use gpui::Pixels;

use super::{
    transition::{CARD_OVERLAY, CARD_OVERLAY_OUT, HOVER, Resolved},
    tween::Tween,
};
use crate::ui::theme::motion::{delay, entry};

/// Number of text rows (title, facts, genres, synopsis).
pub const ROWS: usize = 4;
/// Distance text rows travel while fading in (at progress 0); equals
/// `CARD_OVERLAY`'s rise.
pub const ROW_RISE: Pixels = crate::ui::theme::motion::distance::SM;

fn ms(d: Duration) -> f32 {
    d.as_secs_f32() * 1000.
}

/// Stagger group of text row `row`: rows split into at most
/// [`delay::STAGGER_GROUPS`] groups.
pub fn group(row: usize) -> usize {
    (row * delay::STAGGER_GROUPS / ROWS).min(delay::STAGGER_GROUPS - 1)
}

/// Current values for one poster card, each 0 (rest) to 1 (hovered).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardHoverValues {
    /// Hover light: edge brightness, top sheen and the raised shadow.
    pub light: f32,
    pub scrim: f32,
    pub rows: [f32; ROWS],
}

/// Per-card hover state: light, scrim and the staggered text rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardHover {
    light: Tween,
    scrim: Tween,
    rows: [Tween; ROWS],
}

impl Default for CardHover {
    fn default() -> Self {
        Self {
            light: Tween::at(0.),
            scrim: Tween::at(0.),
            rows: [Tween::at(0.); ROWS],
        }
    }
}

impl CardHover {
    /// Point every channel at the hovered/idle state.
    pub fn set_hovered(&mut self, now: f32, hovered: bool, reduced: bool) {
        self.set_target(now, hovered, reduced);
    }

    /// Point every channel at `hovered` (pointer hover or keyboard focus,
    /// which behave the same now that there is no intent delay). Under
    /// reduced motion the light and facts crossfade without staggering.
    pub fn set_target(&mut self, now: f32, hovered: bool, reduced: bool) {
        let to = if hovered { 1. } else { 0. };
        let preset = |p: super::Transition| -> Resolved { p.resolved(reduced) };
        let (light, enter, exit) = (
            preset(HOVER),
            preset(CARD_OVERLAY),
            preset(CARD_OVERLAY_OUT),
        );
        if hovered {
            // Entries start visible (`entry::FROM`) unless already on their way.
            let lift_floor = |t: &mut Tween| {
                if !reduced && t.value(now) < entry::FROM && t.target() == 0. {
                    t.snap(entry::FROM);
                }
            };
            self.light.retarget(now, to, 0., light.spring);
            lift_floor(&mut self.scrim);
            self.scrim.retarget(now, to, 0., enter.spring);
            for (i, row) in self.rows.iter_mut().enumerate() {
                lift_floor(row);
                let stagger = if reduced {
                    0.
                } else {
                    ms(delay::STAGGER) * group(i) as f32
                };
                row.retarget(now, to, stagger, enter.spring);
            }
        } else {
            self.light.retarget(now, to, 0., exit.spring);
            self.scrim.retarget(now, to, 0., exit.spring);
            for row in &mut self.rows {
                row.retarget(now, to, 0., exit.spring);
            }
        }
    }

    pub fn values(&self, now: f32) -> CardHoverValues {
        CardHoverValues {
            light: self.light.value(now),
            scrim: self.scrim.value(now),
            rows: self.rows.map(|r| r.value(now)),
        }
    }

    pub fn settled(&self, now: f32) -> bool {
        self.light.settled(now)
            && self.scrim.settled(now)
            && self.rows.iter().all(|r| r.settled(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::motion::transition::Effect;

    #[test]
    fn rows_rise_by_the_preset_distance_in_two_groups() {
        assert_eq!(CARD_OVERLAY.effect, Effect::Rise(ROW_RISE));
        assert_eq!((0..ROWS).map(group).collect::<Vec<_>>(), [0, 0, 1, 1]);
    }

    #[test]
    fn hover_responds_in_the_first_frame_and_settles_fast() {
        let mut h = CardHover::default();
        h.set_hovered(0., true, false);
        let first = h.values(0.);
        assert!(first.scrim >= entry::FROM, "facts visible at once");
        assert!(h.values(16.).light > 0.05, "light moves in the first frame");
        let v = h.values(30.);
        assert!(v.rows[0] > v.rows[2], "second group trails");
        assert_eq!(v.rows[0], v.rows[1]);
        assert!(h.settled(260.), "done in about 220 ms");
        assert_eq!(h.values(260.).rows, [1.; 4]);
        h.set_hovered(300., false, false);
        let v = h.values(330.);
        assert!(v.rows.iter().all(|r| (r - v.rows[0]).abs() < 1e-6));
        assert!(h.settled(420.));
        assert_eq!(
            h.values(420.),
            CardHoverValues {
                light: 0.,
                scrim: 0.,
                rows: [0.; 4]
            }
        );
    }

    #[test]
    fn a_pass_back_and_forth_keeps_progress() {
        let mut h = CardHover::default();
        h.set_hovered(0., true, false);
        let at = h.values(40.).scrim;
        h.set_hovered(40., false, false);
        assert!((h.values(40.).scrim - at).abs() < 1e-6, "no snap");
        h.set_hovered(60., true, false);
        assert!(h.values(60.).scrim > 0.);
    }

    #[test]
    fn reduced_motion_crossfades_without_stagger() {
        let mut h = CardHover::default();
        h.set_hovered(0., true, true);
        let v = h.values(30.);
        assert!(v.rows.iter().all(|r| (r - v.rows[0]).abs() < 1e-6));
        assert!(h.settled(120.));
        assert_eq!(h.values(120.).light, 1.);
    }
}
