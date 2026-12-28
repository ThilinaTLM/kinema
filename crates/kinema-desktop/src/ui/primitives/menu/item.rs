//! Plain action menu entries used by context menus and overflow menus.
use gpui::{App, SharedString, Window};

use super::MenuItem;
use crate::ui::primitives::icon::IconName;

pub fn menu_item(
    label: &'static str,
    handler: impl Fn(&mut Window, &mut App) + 'static,
) -> MenuItem {
    MenuItem::action(label, handler)
}

/// Action entry with a leading icon.
pub fn menu_item_icon(
    label: impl Into<SharedString>,
    icon: IconName,
    handler: impl Fn(&mut Window, &mut App) + 'static,
) -> MenuItem {
    MenuItem::action(label, handler).icon(icon)
}
