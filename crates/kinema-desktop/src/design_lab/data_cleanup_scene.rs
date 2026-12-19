//! The startup data-cleanup dialog with synthetic findings. Nothing is deleted:
//! the buttons only change the fixture's phase.
use gpui::*;
use kinema_core::data_cleanup::{APP_ID, CatalogProblem, CleanupPlan, Item, Reason, Target};

use crate::data_cleanup::DeleteFailure;
use crate::ui::views::data_cleanup::{DataCleanupEvent, DataCleanupWindow, Phase};

/// `data-cleanup`: the old app's files and sign-ins (Linux release).
/// `data-cleanup-newer`: a library from a newer version, with the warning.
/// `data-cleanup-failed`: after a deletion that left two items.
pub(super) const SCENES: [&str; 3] = ["data-cleanup", "data-cleanup-newer", "data-cleanup-failed"];

fn plan(scene: &str) -> CleanupPlan {
    let home = std::path::Path::new("/home/user");
    let legacy = [
        Item::new(
            Reason::LegacyApp,
            Target::File(home.join(".local/share/kinema/kinema.db")),
        ),
        Item::new(
            Reason::LegacyApp,
            Target::File(home.join(".local/share/kinema/logs/kinema.log")),
        ),
        Item::new(
            Reason::LegacyApp,
            Target::Tree(home.join(".cache/kinema/posters")),
        ),
        Item::new(
            Reason::LegacyApp,
            Target::Tree(home.join(".cache/kinema/torrents")),
        ),
        Item::new(
            Reason::LegacyApp,
            Target::File(home.join(".config/kinemarc")),
        ),
        Item::new(Reason::OldCredentials, Target::KWalletFolder(APP_ID.into())),
        Item::new(
            Reason::OldCredentials,
            Target::KeyringEntry {
                service: "kinema".into(),
                account: "tmdb".into(),
            },
        ),
    ];
    match scene {
        "data-cleanup-newer" => CleanupPlan::new([
            Item::new(
                Reason::Catalog(CatalogProblem::Newer),
                Target::Catalog(home.join(".local/share/kinema/catalog.sqlite3")),
            ),
            Item::new(
                Reason::Settings,
                Target::File(home.join(".config/kinema/settings.toml")),
            ),
        ]),
        _ => CleanupPlan::new(legacy),
    }
}

pub(super) fn open(scene: &str, options: WindowOptions, cx: &mut App) {
    let plan = plan(scene);
    let failed = (scene == "data-cleanup-failed").then(|| DeleteFailure {
        failed: vec![
            Target::Tree("/home/user/.cache/kinema/torrents".into()),
            Target::KWalletFolder(APP_ID.into()),
        ],
    });
    let handle = cx
        .open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut view = DataCleanupWindow::new(plan, window, cx);
                if let Some(failure) = failed {
                    view.set_phase(Phase::Failed(failure), cx);
                }
                view
            })
        })
        .unwrap_or_else(|error| panic!("data cleanup fixture window: {error}"));
    let Ok(view) = handle.entity(cx) else {
        return;
    };
    cx.subscribe(&view, |view, event, cx| match event {
        DataCleanupEvent::Exit => cx.quit(),
        DataCleanupEvent::Confirm => {
            view.update(cx, |view, cx| view.set_phase(Phase::Deleting, cx))
        }
    })
    .detach();
}
