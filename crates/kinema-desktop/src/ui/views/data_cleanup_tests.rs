use super::*;
use crate::data_cleanup::SecretStores;
use ::core::prelude::v1::test;
use kinema_core::data_cleanup::Item;
use std::{cell::Cell, rc::Rc, sync::Arc};

struct Secrets {
    refuse: bool,
}
impl SecretStores for Secrets {
    fn find(&self) -> Vec<Target> {
        Vec::new()
    }
    fn delete(&self, _: &Target) -> Result<(), crate::data_cleanup::SecretDeleteError> {
        if self.refuse {
            Err(crate::data_cleanup::SecretDeleteError)
        } else {
            Ok(())
        }
    }
}

fn plan(file: &std::path::Path) -> CleanupPlan {
    CleanupPlan::new([
        Item::new(
            Reason::Catalog(CatalogProblem::Newer),
            Target::Catalog(file.to_path_buf()),
        ),
        Item::new(Reason::OldCredentials, Target::KWalletFolder(APP_ID.into())),
    ])
}

/// A full key press: buttons activate on key up, which `simulate_keystrokes`
/// does not send.
fn press(window: AnyWindowHandle, key: &str, cx: &mut TestAppContext) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.update_window(window, |_, window, cx| {
        window.dispatch_event(
            KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        theme::init(cx);
        bind_keys(cx);
    });
}

fn events(
    window: WindowHandle<DataCleanupWindow>,
    cx: &mut TestAppContext,
) -> Rc<std::cell::RefCell<Vec<DataCleanupEvent>>> {
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen.clone();
    let view = window.update(cx, |_, _, cx| cx.entity()).unwrap();
    cx.update(|cx| {
        cx.subscribe(&view, move |_, event: &DataCleanupEvent, _| {
            sink.borrow_mut().push(*event)
        })
        .detach()
    });
    seen
}

#[gpui::test]
fn exit_has_first_focus_and_escape_exits(cx: &mut TestAppContext) {
    setup(cx);
    let window = cx.add_window(|window, cx| {
        DataCleanupWindow::new(plan(std::path::Path::new("/d/catalog.sqlite3")), window, cx)
    });
    let seen = events(window, cx);
    cx.run_until_parked();
    window
        .update(cx, |view, window, _| {
            assert!(view.exit_focus.is_focused(window))
        })
        .unwrap();
    cx.simulate_keystrokes(window.into(), "escape");
    assert_eq!(*seen.borrow(), [DataCleanupEvent::Exit]);
}

#[gpui::test]
fn confirm_is_one_tab_away_and_ignored_while_deleting(cx: &mut TestAppContext) {
    setup(cx);
    let window = cx.add_window(|window, cx| {
        DataCleanupWindow::new(plan(std::path::Path::new("/d/catalog.sqlite3")), window, cx)
    });
    let seen = events(window, cx);
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "tab");
    press(window.into(), "enter", cx);
    assert_eq!(*seen.borrow(), [DataCleanupEvent::Confirm]);
    window
        .update(cx, |view, _, cx| view.set_phase(Phase::Deleting, cx))
        .unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "escape");
    assert_eq!(seen.borrow().len(), 1, "nothing while deleting");
}

fn run_ask(
    refuse: bool,
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, std::path::PathBuf, Rc<Cell<usize>>) {
    setup(cx);
    let dir = tempfile::tempdir().unwrap();
    let catalog = dir.path().join("catalog.sqlite3");
    std::fs::write(&catalog, "newer").unwrap();
    let opened = Rc::new(Cell::new(0));
    let count = opened.clone();
    let plan = plan(&catalog);
    cx.update(|cx| {
        crate::controllers::startup::ask(
            plan,
            Arc::new(Secrets { refuse }),
            Rc::new(move |_| count.set(count.get() + 1)),
            cx,
        )
    });
    cx.run_until_parked();
    let window = cx.windows()[0];
    cx.simulate_keystrokes(window, "tab");
    press(window, "enter", cx);
    cx.run_until_parked();
    (dir, catalog, opened)
}

#[gpui::test]
fn confirming_deletes_then_opens_main_and_closes_the_dialog(cx: &mut TestAppContext) {
    let (_dir, catalog, opened) = run_ask(false, cx);
    assert!(!catalog.exists());
    assert_eq!(opened.get(), 1);
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn a_failed_deletion_stays_on_the_dialog_with_try_again(cx: &mut TestAppContext) {
    let (_dir, catalog, opened) = run_ask(true, cx);
    assert!(!catalog.exists(), "what could be deleted is gone");
    assert_eq!(opened.get(), 0, "never starts half-cleaned");
    let window = cx.windows()[0];
    let view = window
        .update(cx, |root, _, _| root.downcast::<DataCleanupWindow>())
        .unwrap()
        .unwrap();
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.phase(),
            &Phase::Failed(DeleteFailure {
                failed: vec![Target::KWalletFolder(APP_ID.into())]
            })
        );
    });
}

#[test]
fn copy_names_each_item_and_warns_about_kwallet() {
    let plan = plan(std::path::Path::new("/d/catalog.sqlite3"));
    let (title, body) = group_copy(Reason::OldCredentials, &plan);
    assert_eq!(title, "Saved sign-ins from an earlier version");
    assert!(body.contains("KWallet"));
    assert_eq!(
        target_label(&Target::KeyringEntry {
            service: "kinema".into(),
            account: "tmdb".into()
        }),
        "Keyring: tmdb (kinema)"
    );
    assert_eq!(
        target_label(&Target::Catalog("/d/catalog.sqlite3".into())),
        "/d/catalog.sqlite3"
    );
}
