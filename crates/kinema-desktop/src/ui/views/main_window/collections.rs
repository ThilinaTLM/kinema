//! Hosts the sheet that names a collection over the main window.
use super::MainWindow;
use crate::ui::views::collection_sheet::{CollectionSheet, CollectionSheetClosed};
use gpui::{prelude::*, *};

impl MainWindow {
    pub(super) fn open_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let naming = self.coordinator.update(cx, |c, _| c.take_naming());
        let Some(naming) = naming.filter(|_| !self.modal_open()) else {
            return;
        };
        let coordinator = self.coordinator.clone();
        let sheet = cx.new(|cx| CollectionSheet::new(coordinator, naming, window, cx));
        self.naming_subscription = Some(cx.subscribe(
            &sheet,
            |this, _, _: &CollectionSheetClosed, cx| {
                this.naming = None;
                this.naming_subscription = None;
                cx.notify();
            },
        ));
        self.naming = Some(sheet);
        cx.notify();
    }
    /// A sheet covers the window: its shortcuts and type-to-search wait.
    pub(crate) fn modal_open(&self) -> bool {
        self.welcome_open() || self.naming.is_some()
    }
}
