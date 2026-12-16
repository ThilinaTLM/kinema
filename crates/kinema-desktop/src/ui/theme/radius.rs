//! Corner geometry. Lamp's shape scale: controls 8, posters 10, panels 14,
//! sheets 20, pills. A nested corner is its container's radius minus the
//! padding between them (a 12 px menu with 5 px padding has 7 px rows), so
//! the small steps below exist for those insides.

use gpui::{Pixels, px};

/// Badges, chips, checkboxes and keycaps.
pub const CHIP: Pixels = px(5.0);
/// Buttons, fields, segmented items, list and menu rows.
pub const CONTROL: Pixels = px(8.0);
/// Posters, stills and artwork cards.
pub const POSTER: Pixels = px(10.0);
/// Menus, popovers, toasts and tooltips' larger cousins.
pub const POPOVER: Pixels = px(12.0);
/// Panels and grouped lists on the canvas.
pub const PANEL: Pixels = px(14.0);
/// Modal sheets.
pub const SHEET: Pixels = px(20.0);
/// Pills and circles; clamped by GPUI to half the shorter side.
pub const PILL: Pixels = px(9999.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_scale_matches_the_board_and_is_ordered() {
        assert_eq!(
            [CONTROL, POSTER, PANEL, SHEET],
            [px(8.0), px(10.0), px(14.0), px(20.0)]
        );
        let all = [CHIP, CONTROL, POSTER, POPOVER, PANEL, SHEET, PILL];
        assert!(all.windows(2).all(|w| w[0] < w[1]));
    }
}
