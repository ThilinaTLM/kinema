//! Density-independent sizes: lines and panel widths.
//!
//! Controls, rows, chips, icons, targets, the focus ring and page/toolbar
//! insets depend on the input density and live in [`super::metrics`]. What
//! stays here is the same at every density: hairlines and seams are physical
//! line widths, and panel widths are capped by the window's size class, not
//! by how the user points.

use gpui::{Pixels, px};

// Lines
pub const HAIRLINE: Pixels = px(1.0);

/// Tolerance for comparing laid-out offsets, and the overlap that hides seams
/// between stacked paint strips.
pub const SUBPIXEL: Pixels = px(0.5);

// Panels
pub const SHEET_WIDTH: Pixels = px(560.0);
pub const POPOVER_WIDTH: Pixels = px(380.0);
pub const ACTION_COLUMN: Pixels = px(400.0);
