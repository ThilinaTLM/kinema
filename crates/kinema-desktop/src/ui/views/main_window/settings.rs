//! Hosts the Settings page. It covers the current route, which stays mounted,
//! so Back returns to the same page with its scroll and focus.
use super::{HeaderMenu, MainWindow, Route};
use crate::controllers::coordinator::SettingsDestination;
use crate::ui::{
    primitives::{button::Button, icon::IconName},
    theme::{
        self, space as s,
        typography::{TextRole, TypeExt, Weight},
    },
    views::settings::{Section, SettingsView},
};
use gpui::{prelude::*, *};

impl MainWindow {
    /// Browse is what the user sees: no title and no Settings over it.
    pub(super) fn on_browse(&self) -> bool {
        self.settings.is_none() && matches!(self.route, Route::Browse)
    }

    /// Opens Settings, or shows `destination` in the open page. Without a
    /// destination an open page stays where it is.
    pub(super) fn open_settings(
        &mut self,
        destination: Option<SettingsDestination>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_open = self.settings.is_some();
        let Some(settings) = self.mount_settings(window, cx) else {
            return;
        };
        settings.update(cx, |view, cx| match destination {
            Some(destination) => view.show_destination(destination, window, cx),
            None if !was_open => view.show_home(window, cx),
            None => {}
        });
    }
    pub(super) fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(settings) = self.mount_settings(window, cx) {
            settings.update(cx, |view, cx| view.show(Section::About, window, cx));
        }
    }
    /// Brings the window forward (the request may come from the tray or a
    /// player) and mounts the page. `None` while a sheet waits for an answer.
    fn mount_settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<SettingsView>> {
        crate::ui::views::player::leave_active_fullscreen(cx);
        crate::controllers::lifecycle::restore_current(window, cx);
        if self.modal_open() || self.coordinator.read(cx).quit_requested {
            return None;
        }
        if let Some(settings) = self.settings.clone() {
            settings.update(cx, |view, cx| view.revisit(cx));
            return Some(settings);
        }
        tracing::debug!(route = "settings", "UI route changed");
        self.settings_return = window.focused(cx);
        if matches!(self.route, Route::Browse) {
            self.browse
                .update(cx, |b, cx| b.remember_context(window, cx));
        }
        // The page and kind menus belong to the header Settings replaces.
        if matches!(&self.menu, Some((which, _)) if *which != HeaderMenu::More) {
            self.menu = None;
            self.menu_subscription = None;
        }
        let coordinator = self.coordinator.clone();
        let settings = cx.new(|cx| SettingsView::new(coordinator, Section::Streaming, window, cx));
        self.settings = Some(settings.clone());
        cx.notify();
        Some(settings)
    }
    /// Leaves Settings for the page underneath, as it was.
    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!("UI settings closed");
        let previous = self.settings_return.take();
        self.discard_settings();
        match (&self.route, previous) {
            (Route::Browse, _) => self.browse.update(cx, |b, cx| {
                b.window_activated(window, cx);
                b.restore_focus(window, cx);
            }),
            (Route::Detail(_), Some(previous)) => previous.focus(window, cx),
            (Route::Detail(_), None) => self.focus.focus(window, cx),
        }
        cx.notify();
    }
    /// Drops the page (and anything half typed in it) on the way to another
    /// one. A save already sent still completes in the coordinator.
    pub(super) fn discard_settings(&mut self) {
        self.settings = None;
        self.settings_return = None;
    }

    /// The header's leading slot: Back and where the user is.
    pub(super) fn settings_heading(
        &self,
        title: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let inside = self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.read(cx).on_section_page(window));
        let back = if inside { "Back to Settings" } else { "Back" };
        div()
            .flex()
            .items_center()
            .gap(s::S8)
            .child(
                div()
                    .flex_none()
                    .debug_selector(|| "settings-back".into())
                    .child(
                        Button::icon_button("settings-back", IconName::ArrowLeft, back)
                            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                    ),
            )
            .child(
                div()
                    .text_at(TextRole::Title, &theme::metrics(cx))
                    .weight(Weight::Semibold)
                    .child(title),
            )
    }

    /// Native fixture seam: shows a prepared Settings page.
    #[cfg(feature = "ui-probe")]
    pub(crate) fn show_settings_fixture(
        &mut self,
        settings: Entity<SettingsView>,
        cx: &mut Context<Self>,
    ) {
        self.settings = Some(settings);
        cx.notify();
    }
}
