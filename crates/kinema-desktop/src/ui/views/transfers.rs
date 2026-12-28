//! Transfer controls use session snapshots, never infer external player state.
use crate::controllers::coordinator::{AppCoordinator, CoordinatorEvent};
use crate::ui::primitives::overlay::{self, Presentation};
use crate::ui::theme::layout::transfers::{
    LIST_MAX_HEIGHT, PANEL_RESERVE, PANEL_WIDTH, STOP_CONFIRM_RESERVE, list_height,
};
use crate::{
    app::{AppAction, AppOutcome},
    ui::blocks::StateView,
    ui::blocks::ViewState,
    ui::primitives::Badge,
    ui::primitives::BadgeTone,
    ui::primitives::alert::{Alert, AlertTone},
    ui::primitives::button::{Button, ButtonVariant},
    ui::primitives::icon::IconName,
    ui::primitives::menu::ContextMenuExt,
    ui::primitives::toast::ToastSpec,
    ui::theme::motion::timing,
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{self, space as s},
};
use gpui::{prelude::*, *};
mod rows;

pub(crate) struct Transfers {
    coordinator: Entity<AppCoordinator>,
    stop: Option<String>,
    cleanup: Option<u64>,
    /// Latest cleanup outcome: `(failed, message)`, shown as a toast.
    result: Option<(bool, String)>,
    _events: Subscription,
    _observe: Subscription,
}
impl Transfers {
    pub(crate) fn new(coordinator: Entity<AppCoordinator>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&coordinator, |_, _, cx| cx.notify());
        let events = cx.subscribe(&coordinator, |this, _, event: &CoordinatorEvent, cx| {
            if let CoordinatorEvent::App(event) = event
                && Some(event.generation) == this.cleanup
            {
                tracing::debug!(
                    generation = event.generation,
                    outcome = "applied",
                    "UI cleanup result received"
                );
                if let AppOutcome::Failed { message } = &event.outcome {
                    tracing::warn!(message, "UI cleanup failure displayed");
                }
                this.cleanup = None;
                let failed = !matches!(event.outcome, AppOutcome::Cleaned { .. });
                this.result = Some((
                    failed,
                    match &event.outcome {
                        AppOutcome::Cleaned {
                            bytes,
                            protected_files,
                        } => format!(
                            "Freed {} · {} protected files. Original local files untouched.",
                            crate::controllers::play_session::format_bytes(*bytes),
                            protected_files
                        ),
                        AppOutcome::Failed { message } => message.clone(),
                        _ => "Cleanup did not complete.".into(),
                    },
                ));
                cx.notify();
            }
        });
        Self {
            coordinator,
            cleanup: None,
            result: None,
            _events: events,
            stop: None,
            _observe: observe,
        }
    }
}
impl Transfers {
    /// The cleanup outcome as a toast: success closes itself, failure stays.
    pub(crate) fn toast_spec(&self, cx: &mut Context<Self>) -> Option<ToastSpec> {
        let (failed, message) = self.result.clone()?;
        let weak = cx.entity().downgrade();
        let seen = message.clone();
        let spec = ToastSpec::new(
            "transfers-cleanup",
            if failed {
                AlertTone::Error
            } else {
                AlertTone::Success
            },
            if failed {
                "Cleanup failed"
            } else {
                "Cleanup finished"
            },
        )
        .body(message)
        .on_closed(move |cx| {
            let _ = weak.update(cx, |t, cx| {
                if t.result.as_ref().is_some_and(|(_, m)| *m == seen) {
                    t.result = None;
                    cx.notify();
                }
            });
        });
        Some(if failed {
            spec
        } else {
            spec.timeout(timing::TOAST_TIMEOUT)
        })
    }
}
impl Render for Transfers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = overlay::presentation(window, cx) == Presentation::BottomSheet;
        let reserve = if self.stop.is_some() {
            PANEL_RESERVE + STOP_CONFIRM_RESERVE
        } else {
            PANEL_RESERVE
        };
        let list_max = list_height(window.viewport_size().height, reserve, LIST_MAX_HEIGHT);
        let p = *theme::palette(cx);
        let c = self.coordinator.read(cx);
        let sessions = c.sessions.clone();
        let usage = c.usage.clone();
        let mut content = div()
            .map(|el| {
                if sheet {
                    el.w_full()
                } else {
                    el.w(PANEL_WIDTH).max_w_full()
                }
            })
            .flex_none()
            .text(TextRole::Body)
            .p(s::S16)
            .flex()
            .flex_col()
            .gap(s::S12)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text(TextRole::Title)
                            .weight(Weight::Semibold)
                            .child("Transfers"),
                    )
                    .when(!sessions.is_empty(), |el| {
                        el.child(
                            Badge::new(format!("{} active", sessions.len()))
                                .tone(BadgeTone::Primary),
                        )
                    }),
            );
        if sessions.is_empty() {
            content = content.child(StateView::new("transfers-empty", ViewState::Empty).empty(
                IconName::Transfers,
                "Nothing playing or downloading",
                Some("Sessions you start from a title appear here.".into()),
            ));
        } else {
            let mut rows = div()
                .id("transfer-sessions")
                .role(Role::ScrollView)
                .aria_label(SharedString::from("Sessions"))
                .max_h(list_max)
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(s::S16);
            for (i, session) in sessions.iter().enumerate() {
                rows = rows.child(self.session_row(session, i, cx));
            }
            content = content.child(rows);
        }
        if let Some(id) = self.stop.clone() {
            content = content
                .child(
                    Alert::new(AlertTone::Warning, "Stop serving?")
                        .body("Your player may lose access to this media."),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(s::S8)
                        .child(Button::new("stop-cancel", "Cancel").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.stop = None;
                                cx.notify();
                            },
                        )))
                        .child(
                            Button::new("stop-confirm", "Stop")
                                .variant(ButtonVariant::Destructive)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.coordinator.update(cx, |c, cx| {
                                        c.command(AppAction::ReleaseSession(id.clone()), cx)
                                    });
                                    this.stop = None;
                                    cx.notify();
                                })),
                        ),
                );
        }
        let muted = |text: String| div().text(TextRole::BodySm).text_color(p.ink_2).child(text);
        content = content.child(match usage {
            Some(usage) => muted(format!(
                "Cache {} of {} · {} downloaded",
                crate::controllers::play_session::format_bytes(usage.reserved_bytes),
                crate::controllers::play_session::format_bytes(usage.limit_bytes),
                crate::controllers::play_session::format_bytes(usage.downloaded_bytes)
            )),
            None => muted("Cache usage unavailable".into()),
        });
        content.child(
            div().flex().justify_end().child(
                Button::new("clean-unused", "Clean unused")
                    .busy(self.cleanup.is_some())
                    .disabled(self.cleanup.is_some())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.cleanup.is_some() {
                            return;
                        }
                        this.cleanup = this
                            .coordinator
                            .update(cx, |c, cx| c.command(AppAction::CleanupUnused, cx));
                        if this.cleanup.is_none() {
                            this.result = Some((
                                true,
                                "Application service unavailable or busy. Retry.".into(),
                            ));
                        }
                        cx.notify();
                    })),
            ),
        )
    }
}
