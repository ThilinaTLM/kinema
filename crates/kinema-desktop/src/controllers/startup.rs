//! Startup: before any store opens, check for data this build cannot use.
//! With nothing found the main window opens at once; otherwise the cleanup
//! dialog asks, deletes on confirmation, then opens the main window. Exit
//! quits and changes nothing.
use std::{rc::Rc, sync::Arc};

use gpui::{App, AppContext, Global, Task};

use crate::data_cleanup::{self, Locations, OsSecrets, SecretStores};
use crate::ui::views::data_cleanup::{DataCleanupEvent, DataCleanupWindow, Phase, window_options};
use kinema_core::data_cleanup::CleanupPlan;

/// Opens the main window and starts the runtime.
pub type OpenMain = Rc<dyn Fn(&mut App)>;

/// Owns the running check or deletion; replacing it drops the previous one.
struct Startup {
    _task: Task<()>,
}
impl Global for Startup {}

pub fn start(open_main: OpenMain, cx: &mut App) {
    start_with(Arc::new(OsSecrets), open_main, cx);
}

fn start_with(secrets: Arc<dyn SecretStores>, open_main: OpenMain, cx: &mut App) {
    let Ok(locations) = Locations::resolve() else {
        // The stores report unresolvable directories themselves.
        open_main(cx);
        return;
    };
    let scan_secrets = secrets.clone();
    let scan = cx.background_spawn(async move { data_cleanup::scan(&locations, scan_secrets) });
    let task = cx.spawn(async move |cx| {
        let plan = scan.await;
        cx.update(|cx| {
            if plan.is_empty() {
                open_main(cx);
            } else {
                ask(plan, secrets, open_main, cx);
            }
        });
    });
    cx.set_global(Startup { _task: task });
}

pub(crate) fn ask(
    plan: CleanupPlan,
    secrets: Arc<dyn SecretStores>,
    open_main: OpenMain,
    cx: &mut App,
) {
    let shown = plan.clone();
    let opened = cx.open_window(window_options(cx), move |window, cx| {
        cx.new(|cx| DataCleanupWindow::new(shown, window, cx))
    });
    let Some((handle, view)) = opened
        .ok()
        .and_then(|handle| Some((handle, handle.entity(cx).ok()?)))
    else {
        // Without the dialog there is no consent: change nothing and stop.
        tracing::error!(
            category = "window_open",
            "Could not open the data cleanup window"
        );
        cx.quit();
        return;
    };
    cx.activate(true);
    cx.subscribe(&view, move |view, event, cx| match event {
        DataCleanupEvent::Exit => {
            tracing::info!("Startup data cleanup declined");
            cx.quit();
        }
        DataCleanupEvent::Confirm => {
            view.update(cx, |view, cx| view.set_phase(Phase::Deleting, cx));
            let plan = plan.clone();
            let secrets = secrets.clone();
            let open_main = open_main.clone();
            let work =
                cx.background_spawn(async move { data_cleanup::delete(&plan, secrets.as_ref()) });
            let view = view.clone();
            let task = cx.spawn(async move |cx| {
                let result = work.await;
                cx.update(|cx| match result {
                    Ok(()) => {
                        open_main(cx);
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                    }
                    Err(failure) => {
                        view.update(cx, |view, cx| view.set_phase(Phase::Failed(failure), cx));
                    }
                });
            });
            cx.set_global(Startup { _task: task });
        }
    })
    .detach();
}
