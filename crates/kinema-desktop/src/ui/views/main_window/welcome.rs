//! Hosts the first-run welcome sheet over the main window.
use super::MainWindow;
use crate::app::{AppEvent, AppOutcome};
use crate::controllers::coordinator::CoordinatorEvent;
use crate::ui::views::settings::{SettingsWindow, WelcomeClosed};
use gpui::{prelude::*, *};

impl MainWindow {
    /// Opens the welcome sheet (or keeps the open one) and brings the window forward.
    pub(crate) fn open_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.activate_window();
        if self.welcome.is_some() {
            return;
        }
        tracing::debug!("UI welcome opened");
        let coordinator = self.coordinator.clone();
        let welcome = cx.new(|cx| SettingsWindow::welcome(coordinator, window, cx));
        self.welcome_subscription =
            Some(cx.subscribe(&welcome, |this, _, _: &WelcomeClosed, cx| {
                this.welcome = None;
                this.welcome_subscription = None;
                cx.notify();
            }));
        self.welcome = Some(welcome);
        cx.notify();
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
