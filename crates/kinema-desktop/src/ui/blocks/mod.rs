//! App compositions built from primitives: media cards, stream cards, toggles
//! and state views.
//!
//! Blocks may use `kinema-core` domain types and `crate::artwork`, but never
//! `crate::controllers` or view types.

pub mod ambient_background;
pub mod filter_panel;
pub mod media_card;
mod media_hero;
pub mod overlay;
pub mod poster_card;
pub mod quality_tile;
pub mod skeleton_card;
pub mod state_toggle;
mod state_view;
pub mod stream_card;
pub mod thumb;
pub mod toolbar;
pub mod watch_mark;
pub mod watched_toggle;
pub mod watchlist_toggle;
pub mod window_frame;

pub use media_hero::{MediaHero, MetaItem, POSTER_ASPECT, uses_over_art};
pub use state_toggle::{StateToggle, ToggleKind, ToggleStatus};
#[cfg_attr(not(feature = "ui-probe"), allow(unused_imports))]
pub(crate) use state_view::ResourceView;
pub use state_view::{StateView, ViewSelection, ViewState, select_view};
pub use stream_card::{CardAccount, CardChip, HealthMeter, StreamCard};
