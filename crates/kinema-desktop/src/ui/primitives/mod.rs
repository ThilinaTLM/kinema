//! Generic, accessible UI primitives built directly on GPUI (`gpui-pre`).
//!
//! Primitives depend only on [`crate::ui::theme`] and [`crate::ui::motion`];
//! they carry no screen, controller or media-domain types. Callers pass slots
//! (`AnyElement`), plain values and callbacks.

pub mod adaptive;
pub mod alert;
pub mod assets;
pub mod badge;
pub mod button;
pub mod choice_card;
pub mod field;
pub mod icon;
pub mod indicator;
pub mod kbd;
pub mod layout;
pub mod menu;
pub mod overlay;
pub mod popover;
pub mod pressable;
pub mod progress;
pub mod scroll_area;
pub mod search_field;
pub mod segmented;
pub mod sheet;
pub mod spinner;
pub mod switch;
pub mod tabs;
pub mod text_input;
pub mod toast;
pub mod tooltip;
pub mod windowed_rows;

mod card;
mod carousel;
mod list_row;
mod section;
mod skeleton;

pub use adaptive::{Container, adaptive};
pub use badge::{Badge, BadgeTone};
pub use card::Card;
pub use carousel::Carousel;
pub use field::Field;
pub use icon::{Icon, IconName, IconSize, IconStyle, IconWeight};
pub use kbd::Kbd;
pub use layout::{
    Align, Cluster, GridColumns, GridSpec, Justify, ResponsiveGrid, SidePlacement, Split, Stack,
    grid_columns,
};
pub use list_row::ListRow;
pub use menu::{menu_item, menu_item_icon};
pub use pressable::{ClickHandler, Pressable, ToggleState};
pub use section::Section;
pub use skeleton::{Skeleton, SkeletonShape, SkeletonText};
pub use spinner::Spinner;
pub use tabs::Tabs;
pub use windowed_rows::WindowedRows;
