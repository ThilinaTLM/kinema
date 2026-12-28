//! The startup dialog for data this build cannot use: what will be deleted,
//! then **Delete and continue** or **Exit**. It opens before the main window;
//! `controllers::startup` runs the check and the deletion.
//!
//! Accessibility: the page is a `Dialog` named by its headline. Exit has the
//! first focus, Tab and Shift-Tab move between the two buttons and the
//! scrolling list, and Esc exits (unless deletion is running). Each group is
//! named by its heading; each item is a label (a path or a keyring entry).
use crate::data_cleanup::DeleteFailure;
use crate::ui::blocks::toolbar::Toolbar;
use crate::ui::blocks::window_frame::{self, WindowControls, WindowFrame};
use crate::ui::primitives::alert::{Alert, AlertTone};
use crate::ui::primitives::button::{Button, ButtonVariant};
use crate::ui::primitives::scroll_area::ScrollArea;
use crate::ui::theme::{
    self,
    layout::data_cleanup as metrics_of,
    space as s,
    typography::{self, TextRole, TypeExt, Weight},
};
use gpui::{prelude::FluentBuilder, *};
use kinema_core::data_cleanup::{APP_ID, CatalogProblem, CleanupPlan, Reason, Target};

actions!(data_cleanup, [NextFocus, PreviousFocus]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextFocus, Some("KinemaDataCleanup")),
        KeyBinding::new("shift-tab", PreviousFocus, Some("KinemaDataCleanup")),
    ]);
}

pub const TITLE: &str = "Kinema can't use some existing data";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Phase {
    Review,
    Deleting,
    Failed(DeleteFailure),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DataCleanupEvent {
    /// Delete and continue, or Try again after a failure.
    Confirm,
    /// Leave everything as it is and quit.
    Exit,
}

pub struct DataCleanupWindow {
    plan: CleanupPlan,
    phase: Phase,
    exit_focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<DataCleanupEvent> for DataCleanupWindow {}

impl DataCleanupWindow {
    pub fn new(plan: CleanupPlan, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let exit_focus = cx.focus_handle().tab_stop(true);
        let first = exit_focus.clone();
        window.defer(cx, move |window, cx| first.focus(window, cx));
        // The system close button is Exit; the controller quits.
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = this.update(cx, |view, cx| view.exit(cx));
            false
        });
        Self {
            plan,
            phase: Phase::Review,
            exit_focus,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn set_phase(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.phase = phase;
        cx.notify();
    }

    fn exit(&mut self, cx: &mut Context<Self>) {
        if self.phase != Phase::Deleting {
            cx.emit(DataCleanupEvent::Exit);
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.phase != Phase::Deleting {
            cx.emit(DataCleanupEvent::Confirm);
        }
    }
}

/// A centred window of its own, with the app's frame.
pub fn window_options(cx: &App) -> WindowOptions {
    let options = WindowOptions {
        app_id: Some(APP_ID.into()),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(metrics_of::WINDOW_WIDTH, metrics_of::WINDOW_HEIGHT),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Kinema".into()),
            ..Default::default()
        }),
        window_min_size: Some(size(metrics_of::MIN_WIDTH, metrics_of::MIN_HEIGHT)),
        ..Default::default()
    };
    window_frame::client_decorated(options)
}

/// Group heading and explanation.
pub fn group_copy(reason: Reason, plan: &CleanupPlan) -> (&'static str, String) {
    let (title, body) = match reason {
        Reason::LegacyApp => (
            "Data from the old Kinema app",
            "Files the earlier Qt version of Kinema left behind. This version doesn't use them.",
        ),
        Reason::EarlierLocation => (
            "Data from an earlier version",
            "This version keeps its data in a new place and starts fresh.",
        ),
        Reason::Catalog(CatalogProblem::Newer) => (
            "A library from a newer version",
            "This version can't open it. To keep it, exit and install the newer version.",
        ),
        Reason::Catalog(CatalogProblem::Foreign) => (
            "A library database Kinema didn't make",
            "Another program's database is where Kinema keeps its library.",
        ),
        Reason::Catalog(CatalogProblem::NotDatabase) => (
            "A damaged library database",
            "The file isn't a database Kinema can open.",
        ),
        Reason::Settings => (
            "Settings this version can't read",
            "Kinema starts again with default settings.",
        ),
        Reason::OldCredentials => (
            "Saved sign-ins from an earlier version",
            "You connect your services again after starting.",
        ),
    };
    let kwallet = plan
        .items()
        .iter()
        .any(|item| matches!(item.target, Target::KWalletFolder(_)));
    let body = if reason == Reason::OldCredentials && kwallet {
        format!("{body} KWallet may ask for your wallet password.")
    } else {
        body.to_owned()
    };
    (title, body)
}

/// One line per item: a path, or what a keyring entry is.
pub fn target_label(target: &Target) -> String {
    match target {
        Target::KeyringEntry { service, account } => format!("Keyring: {account} ({service})"),
        Target::SecretServiceItems(_) => format!("Keyring: the old app's sign-ins ({APP_ID})"),
        Target::KWalletFolder(folder) => format!("KWallet folder: {folder}"),
        other => other
            .path()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
    }
}

impl Render for DataCleanupWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let safe = crate::ui::views::settings::overscan(&m);
        let corners = window_frame::frame_corners(window, cx);
        let titlebar = window_frame::frame_kind(window, cx).header_is_titlebar();
        let compact = theme::layout::window_class(window).is_compact();
        let deleting = self.phase == Phase::Deleting;
        let failed = match &self.phase {
            Phase::Failed(failure) => failure.failed.as_slice(),
            _ => &[],
        };

        let header = titlebar.then(|| {
            let this = cx.entity().downgrade();
            div().relative().flex_none().h(m.toolbar_height()).child(
                Toolbar::new()
                    .leading(
                        div()
                            .text_at(TextRole::Title, &m)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .child("Kinema"),
                    )
                    .window_controls(WindowControls::new().on_close(move |_, cx| {
                        let _ = this.update(cx, |view, cx| view.exit(cx));
                    })),
            )
        });

        let groups =
            self.plan
                .groups()
                .into_iter()
                .enumerate()
                .map(|(index, (reason, targets))| {
                    let (title, body) = group_copy(reason, &self.plan);
                    div()
                        .id(("cleanup-group", index))
                        .role(Role::Group)
                        .aria_label(title)
                        .flex()
                        .flex_col()
                        .gap(s::S4)
                        .child(
                            div()
                                .text_at(TextRole::Title, &m)
                                .text_color(p.ink_1)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_at(TextRole::Body, &m)
                                .text_color(p.ink_2)
                                .child(body),
                        )
                        .child(div().mt(s::S4).flex().flex_col().gap(s::S2).children(
                            targets.into_iter().enumerate().map(|(row, target)| {
                                let label = target_label(target);
                                let kept = failed.contains(target);
                                div()
                                    .id(("cleanup-item", index * 10_000 + row))
                                    .role(Role::Label)
                                    .aria_value(if kept {
                                        SharedString::from(format!("{label}, not deleted"))
                                    } else {
                                        label.clone().into()
                                    })
                                    .flex()
                                    .gap(s::S8)
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_at(TextRole::Mono, &m)
                                            .text_color(p.ink_2)
                                            .child(label),
                                    )
                                    .when(kept, |el| {
                                        el.child(
                                            div()
                                                .flex_none()
                                                .text_at(TextRole::Caption, &m)
                                                .text_color(p.err)
                                                .child("Not deleted"),
                                        )
                                    })
                            }),
                        ))
                });

        let records = self.plan.loses_personal_records().then(|| {
            Alert::new(
                AlertTone::Warning,
                "Your collections, watch history and resume progress will be deleted",
            )
            .id("cleanup-records-warning")
            .body("They're in the library database listed above. This can't be undone.")
        });
        let failure = (!failed.is_empty()).then(|| {
            Alert::new(AlertTone::Error, "Some items couldn't be deleted")
                .id("cleanup-failure")
                .body("Close other programs that might use them, then try again.")
        });

        let content = div()
            .w_full()
            .max_w(metrics_of::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(if compact { s::S16 } else { s::S24 }.max(safe.x))
            .py(s::S24.max(safe.y))
            .flex()
            .flex_col()
            .gap(s::S20)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s::S8)
                    .child(
                        div()
                            .text_at(TextRole::Headline, &m)
                            .text_color(p.ink_1)
                            .child(TITLE),
                    )
                    .child(div().text_at(TextRole::Body, &m).text_color(p.ink_2).child(
                        "To continue, Kinema deletes it and starts fresh. Exit changes nothing, \
                         and Kinema asks again next time.",
                    )),
            )
            .children(groups)
            .children(records)
            .children(failure);

        let exit = Button::new("cleanup-exit", "Exit")
            .focus_handle(self.exit_focus.clone())
            .disabled(deleting)
            .on_click(cx.listener(|this, _, _, cx| this.exit(cx)));
        let confirm = Button::new(
            "cleanup-confirm",
            if failed.is_empty() {
                "Delete and continue"
            } else {
                "Try again"
            },
        )
        .variant(ButtonVariant::Destructive)
        .busy(deleting)
        .disabled(deleting)
        .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)));
        let footer = div()
            .flex_none()
            .w_full()
            .max_w(metrics_of::CONTENT_MAX_WIDTH)
            .mx_auto()
            .px(if compact { s::S16 } else { s::S24 }.max(safe.x))
            .pt(s::S16)
            .pb(s::S16.max(safe.y))
            .flex()
            .justify_end()
            .gap(s::S8)
            .child(exit)
            .child(confirm);

        let body = div()
            .id("cleanup-dialog")
            .key_context("KinemaDataCleanup")
            .role(Role::Dialog)
            .aria_label(TITLE)
            .on_action(|_: &NextFocus, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousFocus, window, cx| window.focus_prev(cx))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.exit(cx);
                }
            }))
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .text_color(p.ink_1)
            .font_family(typography::UI_FAMILY)
            .text_at(TextRole::Body, &m)
            .child(
                div().flex_1().min_h_0().child(
                    ScrollArea::new("cleanup-scroll", self.scroll.clone())
                        .label("Data to delete")
                        .child(content),
                ),
            )
            .child(footer);

        WindowFrame::new().child(
            window_frame::rounded_to_frame(div(), corners)
                .size_full()
                .flex()
                .flex_col()
                .bg(p.canvas)
                .children(header)
                .child(body),
        )
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[path = "data_cleanup_tests.rs"]
mod interaction_tests;
