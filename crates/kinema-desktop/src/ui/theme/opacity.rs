//! Named alpha / mix levels (0..=1). Color roles with a fixed alpha (washes,
//! rims, scrims) live in `Palette`; these are the levels components apply.

// --- State mixes (see `Palette::hover` & co) -----------------------------------
/// Neutral fill mixed toward `ink_1` on hover: one tone step.
pub const HOVER_MIX: f32 = 0.045;
/// Neutral fill mixed toward `ink_1` while pressed: two tone steps.
pub const PRESSED_MIX: f32 = 0.09;

// --- Surfaces -------------------------------------------------------------------
/// Header glass fill: legible over bright art yet floating (was `GLASS_ALPHA`).
pub const GLASS: f32 = 0.78;
/// Hovered overlay-button fill over art (`overlay.rs`).
pub const OVERLAY_HOVER: f32 = 0.95;
/// Facts card surface over the hero backdrop (`facts.rs` 0.86).
pub const CARD_TRANSLUCENT: f32 = 0.86;
/// Soft list-row selected hover blend of `accent` (`list_row.rs` 0.5).
pub const SELECTED_HOVER: f32 = 0.5;
/// Status washes (`Palette::ok_wash` & co): badges, alerts, toast icons.
pub const STATUS_WASH: f32 = 0.10;
/// The back layer of a duotone icon.
pub const DUOTONE: f32 = 0.20;

// --- Edges ----------------------------------------------------------------------
/// Selected ("on") button edge of `primary` (`button.rs` 0.35).
pub const SELECTED_EDGE: f32 = 0.35;
/// Highlighted card edge of `primary` (`media_card.rs` ACCENT_EDGE_ALPHA).
pub const SELECTED_EDGE_STRONG: f32 = 0.55;
/// Edge brightness at full card lift, relative to the resting edge alpha.
pub const EDGE_HOVER_GAIN: f32 = 1.75;
/// Hover gain of the `selection` alpha on selected buttons (`button.rs` 1.4).
pub const SELECTION_HOVER_GAIN: f32 = 1.4;
/// Destructive button edge (`button.rs` 0.4).
pub const DESTRUCTIVE_EDGE: f32 = 0.4;
/// Player slider track in `input` ink (`player_window.rs` 0.5).
pub const TRACK: f32 = 0.5;
/// The scrub rail (white), the buffered range over it, and the knob's halo.
pub const SCRUB_RAIL: f32 = 0.18;
pub const SCRUB_BUFFERED: f32 = 0.22;
pub const SCRUB_HALO: f32 = 0.18;

// --- Ink ------------------------------------------------------------------------
/// Secondary ink on active segmented counts (`segmented.rs` 0.75).
pub const INK_SOFT: f32 = 0.75;
/// Slider thumb/knob ink (`player_window.rs` 0.6).
pub const INK_THUMB: f32 = 0.6;
/// Faint ring of an unwatched mark (`watch_mark.rs` 0.45).
pub const INK_FAINT: f32 = 0.45;
/// Refresh indicator ink (`state_view.rs` 0.8).
pub const INK_REFRESH: f32 = 0.8;
/// Disabled over-art button (`overlay.rs` 0.6).
pub const DISABLED_OVER_ART: f32 = 0.6;

// --- Lamp controls ----------------------------------------------------------------
/// A disabled primary: `accent` over `canvas` at this level, dimmed but
/// still recognisably the lamp.
pub const DISABLED_LAMP: f32 = 0.35;
/// Ink of a disabled primary: `accent` over `accent_ink` at this level.
pub const DISABLED_LAMP_INK: f32 = 0.07;
/// A spinner's track ring, in the spinner's ink.
pub const SPINNER_TRACK: f32 = 0.18;
/// A toast's timer line (`accent`).
pub const TIMER_LINE: f32 = 0.7;
/// The scrollbar thumb's ink (`ink_1`): thin and quiet, brighter on hover.
pub const SCROLLBAR_INK: f32 = 0.28;
pub const SCROLLBAR_INK_HOVER: f32 = 0.45;
/// Peak of the loading sheen band (white), and the soft top light of a
/// tinted poster placeholder.
pub const SHEEN: f32 = 0.07;
/// A menu separator: a faint ink line, inset.
pub const MENU_SEPARATOR: f32 = 0.06;
/// The play disc's soft white glow on hover.
pub const DISC_GLOW: f32 = 0.22;
/// Glass controls over artwork: white at rest and hovered.
pub const GLASS_ON_ART: f32 = 0.10;
pub const GLASS_ON_ART_HOVER: f32 = 0.16;
pub const PLACEHOLDER_LIGHT: f32 = 0.06;

// --- Imagery --------------------------------------------------------------------
/// Darkening of a substitute image (`thumb.rs` FALLBACK_DIM).
pub const DIM_FALLBACK: f32 = 0.4;
/// Darkening of a substitute image while the real one loads (LOADING_DIM).
pub const DIM_LOADING: f32 = 0.55;
/// Extra darkening of a muted (e.g. watched) frame (MUTED_DIM).
pub const DIM_MUTED: f32 = 0.3;
/// Static sheen under reduced motion (`thumb.rs` STATIC_PULSE).
pub const STATIC_PULSE: f32 = 0.35;
/// Lowest alpha of the skeleton pulse (`skeleton.rs` PULSE_MIN).
pub const PULSE_MIN: f32 = 0.5;
/// Skeleton-card sheen at rest (`skeleton_card.rs` 0.35).
pub const SKELETON_SHEEN: f32 = 0.35;
/// Skeleton-card pulse floor and span (`skeleton_card.rs` 0.15 + 0.5 t).
pub const SKELETON_PULSE_MIN: f32 = 0.15;
pub const SKELETON_PULSE_SPAN: f32 = 0.5;
/// Poster-card scrim gradient peak (`poster_card.rs` 0.92).
pub const POSTER_SCRIM_PEAK: f32 = 0.92;
/// Player bottom text scrim (`player_window.rs` 0.7).
pub const PLAYER_SCRIM: f32 = 0.7;
/// Peak opacity of the main-window header scrim (`main_window.rs` SCRIM_ALPHA).
pub const HEADER_SCRIM: f32 = 0.92;
/// Hero veil and side scrim defaults (`media_hero.rs`): an even veil over
/// the backdrop, then the reading scrim from the start edge (its peak, and
/// what it leaves over the far side), and a light shade at the end edge.
pub const HERO_VEIL: f32 = 0.15;
pub const HERO_SIDE_SCRIM: f32 = 0.95;
pub const HERO_SIDE_SCRIM_FLOOR: f32 = 0.25;
pub const HERO_END_SCRIM: f32 = 0.35;
/// Ambient artwork wash peak, dark/light (`ambient_background.rs`).
pub const AMBIENT_DARK: f32 = 0.14;
pub const AMBIENT_LIGHT: f32 = 0.07;
/// Secondary-color strength in the ambient wash.
pub const AMBIENT_SECONDARY: f32 = 0.45;
/// Artwork wash strength of `Palette::tinted`, dark/light.
pub const ART_WASH_DARK: f32 = 0.14;
pub const ART_WASH_LIGHT: f32 = 0.07;
/// Browse brand wash (amber, violet) per theme (`browse.rs`).
pub const BRAND_WASH_DARK: (f32, f32) = (0.16, 0.10);
pub const BRAND_WASH_LIGHT: (f32, f32) = (0.08, 0.05);
/// Initial fade-in floor of the main-window content (`main_window.rs` 0.5 + 0.5 t).
pub const CONTENT_FADE_MIN: f32 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_valid_alphas() {
        for v in [
            HOVER_MIX,
            PRESSED_MIX,
            GLASS,
            OVERLAY_HOVER,
            CARD_TRANSLUCENT,
            SELECTED_HOVER,
            STATUS_WASH,
            DUOTONE,
            SELECTED_EDGE,
            SELECTED_EDGE_STRONG,
            DESTRUCTIVE_EDGE,
            TRACK,
            INK_SOFT,
            INK_THUMB,
            INK_FAINT,
            INK_REFRESH,
            DISABLED_OVER_ART,
            DIM_FALLBACK,
            DIM_LOADING,
            DIM_MUTED,
            STATIC_PULSE,
            PULSE_MIN,
            SKELETON_SHEEN,
            SKELETON_PULSE_MIN,
            POSTER_SCRIM_PEAK,
            PLAYER_SCRIM,
            HEADER_SCRIM,
            HERO_VEIL,
            HERO_SIDE_SCRIM,
            AMBIENT_DARK,
            AMBIENT_LIGHT,
            AMBIENT_SECONDARY,
            ART_WASH_DARK,
            ART_WASH_LIGHT,
            CONTENT_FADE_MIN,
        ] {
            assert!((0.0..=1.0).contains(&v));
        }
        const {
            assert!(HOVER_MIX < PRESSED_MIX);
            assert!(SKELETON_PULSE_MIN + SKELETON_PULSE_SPAN <= 1.0);
        }
    }
}
