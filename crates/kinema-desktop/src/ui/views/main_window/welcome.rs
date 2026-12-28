//! Hosts the first-run welcome page. It replaces the header and the page, which
//! stay as they are, until setup is finished or skipped.
use super::MainWindow;
use crate::app::{AppEvent, AppOutcome};
use crate::controllers::coordinator::CoordinatorEvent;
use crate::settings::WelcomeState;
use crate::ui::{
    primitives::button::{Button, ButtonVariant},
    views::settings::{SettingsView, WelcomeClosed},
};
use gpui::{prelude::*, *};

impl MainWindow {
    /// Opens the welcome page (or keeps the open one) and brings the window forward.
    pub(crate) fn open_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        if self.welcome.is_some() {
            return;
        }
        tracing::debug!("UI welcome opened");
        let coordinator = self.coordinator.clone();
        let welcome = cx.new(|cx| SettingsView::welcome(coordinator, window, cx));
        self.mount_welcome(welcome, window, cx);
    }
    pub(crate) fn mount_welcome(
        &mut self,
        welcome: Entity<SettingsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.welcome_return = window.focused(cx);
        self.menu = None;
        self.menu_subscription = None;
        self.welcome_subscription = Some(cx.subscribe_in(
            &welcome,
            window,
            |this, _, event: &WelcomeClosed, window, cx| this.close_welcome(event.0, window, cx),
        ));
        self.welcome = Some(welcome);
        cx.notify();
    }
    /// Skipping returns to the page underneath. Finishing ends on the titles,
    /// also when the guide was run again from Settings.
    fn close_welcome(&mut self, state: WelcomeState, window: &mut Window, cx: &mut Context<Self>) {
        self.welcome = None;
        self.welcome_subscription = None;
        let previous = self.welcome_return.take();
        if state == WelcomeState::Completed && self.settings.is_some() {
            self.close_settings(window, cx);
        } else {
            previous
                .unwrap_or_else(|| self.focus.clone())
                .focus(window, cx);
        }
        cx.notify();
    }
    /// The welcome header's only action.
    pub(super) fn skip_welcome_button(welcome: &Entity<SettingsView>) -> Button {
        let welcome = welcome.clone();
        Button::new("welcome-skip", "Skip setup")
            .variant(ButtonVariant::Ghost)
            .on_click(move |_, _, cx| {
                welcome.update(cx, |view, cx| {
                    view.finish_welcome(WelcomeState::Skipped, cx)
                });
            })
    }
    /// The welcome opens by itself once per start: on the first settings snapshot,
    /// and only while it has been neither completed nor skipped.
    pub(super) fn welcome_event(
        &mut self,
        event: &CoordinatorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            CoordinatorEvent::OpenWelcome => self.open_welcome(window, cx),
            CoordinatorEvent::App(AppEvent {
                outcome:
                    AppOutcome::Settings { settings, .. } | AppOutcome::SettingsWarning { settings, .. },
                ..
            }) if !self.welcome_checked => {
                self.welcome_checked = true;
                if settings.welcome.opens_automatically() {
                    self.open_welcome(window, cx);
                }
            }
            _ => {}
        }
    }
    pub(crate) fn welcome_open(&self) -> bool {
        self.welcome.is_some()
    }
}
