//! Library export: one read-only snapshot on the catalog owner (FIFO local
//! queue), then serialization and an atomic file write on the background
//! executor. The UI thread never waits on SQL or file I/O. One export runs at a
//! time; its generation rejects a late result after a newer export started.
use super::AppCoordinator;
use crate::catalog::library::{LibraryOperation, LibraryResult};
use crate::catalog_worker::local::{LocalEvent, LocalRequest, LocalSubmit};
use gpui::{Context, Task};
use kinema_core::library_export::ExportSummary;
use std::path::PathBuf;

/// Disjoint from personal (low), flow (bit 62) and playback (bit 63) request IDs.
const EXPORT_NAMESPACE: u64 = (1 << 63) | (1 << 62);

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ExportStatus {
    Running,
    Done(String),
    Failed(String),
}

#[derive(Default)]
pub(super) struct ExportState {
    generation: u64,
    /// The queued snapshot read and where its document goes.
    request: Option<(u64, PathBuf)>,
    status: Option<ExportStatus>,
    /// Owns the background write; replaced only after it finished.
    write: Option<Task<()>>,
}

/// Toast description for a finished export.
pub(crate) fn summary_message(summary: ExportSummary) -> String {
    let plural = |n: u64, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let mut message = format!(
        "Saved {} and {}.",
        plural(summary.titles, "title", "titles"),
        plural(summary.episodes, "episode", "episodes")
    );
    if summary.skipped.titles > 0 {
        message.push_str(&format!(
            " Skipped {} without an IMDb or TMDB ID",
            plural(summary.skipped.titles, "title", "titles")
        ));
        if summary.skipped.episodes > 0 {
            message.push_str(&format!(
                " ({})",
                plural(summary.skipped.episodes, "episode", "episodes")
            ));
        }
        message.push('.');
    }
    message
}

impl AppCoordinator {
    pub(crate) fn library_export_status(&self) -> Option<&ExportStatus> {
        self.library_export.status.as_ref()
    }

    pub(crate) fn library_export_running(&self) -> bool {
        self.library_export.status == Some(ExportStatus::Running)
    }

    /// Starts an export to `path`, which the user chose in a save prompt.
    pub(crate) fn export_library(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.library_export_running() {
            return;
        }
        let Some(generation) = self.library_export.generation.checked_add(1) else {
            self.finish_export(ExportStatus::Failed("Export limit reached.".into()), cx);
            return;
        };
        self.library_export.generation = generation;
        let request_id = EXPORT_NAMESPACE | generation;
        let submitted = match &self.worker {
            Err(error) => Err(error.clone()),
            Ok(worker) => match worker.submit_local(LocalRequest {
                request_id,
                generation,
                operation: LibraryOperation::Export,
            }) {
                LocalSubmit::Queued => Ok(()),
                LocalSubmit::Full => Err("Kinema is busy saving changes. Retry.".into()),
                LocalSubmit::Closed => Err("The catalog worker is not running.".into()),
            },
        };
        match submitted {
            Ok(()) => {
                tracing::debug!("Library export requested");
                self.library_export.request = Some((request_id, path));
                self.library_export.status = Some(ExportStatus::Running);
                cx.notify();
            }
            Err(error) => self.finish_export(ExportStatus::Failed(error), cx),
        }
    }

    /// Consumes the export snapshot result, taking ownership of the document
    /// (no copy on the UI thread). Returns other requests' events unchanged.
    pub(super) fn apply_export_event(
        &mut self,
        event: LocalEvent,
        cx: &mut Context<Self>,
    ) -> Option<LocalEvent> {
        let id = event.request.request_id;
        if self
            .library_export
            .request
            .as_ref()
            .is_none_or(|(current, _)| *current != id)
        {
            // A superseded export's result is consumed; anything else passes on.
            return (id & EXPORT_NAMESPACE != EXPORT_NAMESPACE).then_some(event);
        }
        let (_, path) = self.library_export.request.take()?;
        let document = match event.result {
            Ok(LibraryResult::Export(document)) => document,
            Ok(_) => {
                self.finish_export(
                    ExportStatus::Failed("Unexpected catalog result.".into()),
                    cx,
                );
                return None;
            }
            Err(error) => {
                self.finish_export(ExportStatus::Failed(error), cx);
                return None;
            }
        };
        let write = cx.background_executor().spawn(async move {
            crate::library_export::write(&path, &document).map(|()| document.summary())
        });
        // No generation check on completion: `export_library` refuses to start
        // while the status is Running, and only this completion ends Running,
        // so the finishing write is always the current export.
        self.library_export.write = Some(cx.spawn(async move |this, cx| {
            let result = write.await;
            let _ = this.update(cx, |this, cx| {
                this.finish_export(
                    match result {
                        Ok(summary) => ExportStatus::Done(summary_message(summary)),
                        Err(error) => ExportStatus::Failed(error.to_string()),
                    },
                    cx,
                );
            });
        }));
        None
    }

    fn finish_export(&mut self, status: ExportStatus, cx: &mut Context<Self>) {
        if matches!(status, ExportStatus::Failed(_)) {
            tracing::warn!(category = "library_export", "Library export failed");
        }
        self.library_export.status = Some(status);
        cx.notify();
    }

    /// Closes the outcome toast if it still shows `seen`.
    pub(crate) fn dismiss_library_export(&mut self, seen: &ExportStatus, cx: &mut Context<Self>) {
        if self.library_export.status.as_ref() == Some(seen) && *seen != ExportStatus::Running {
            self.library_export.status = None;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinema_core::library_export::SkippedCounts;

    #[test]
    fn summary_names_counts_and_skips() {
        assert_eq!(
            summary_message(ExportSummary {
                titles: 1,
                episodes: 0,
                skipped: SkippedCounts::default()
            }),
            "Saved 1 title and 0 episodes."
        );
        assert_eq!(
            summary_message(ExportSummary {
                titles: 12,
                episodes: 40,
                skipped: SkippedCounts {
                    titles: 2,
                    episodes: 3
                }
            }),
            "Saved 12 titles and 40 episodes. Skipped 2 titles without an IMDb or TMDB ID (3 episodes)."
        );
        assert_eq!(
            summary_message(ExportSummary {
                titles: 0,
                episodes: 0,
                skipped: SkippedCounts {
                    titles: 1,
                    episodes: 0
                }
            }),
            "Saved 0 titles and 0 episodes. Skipped 1 title without an IMDb or TMDB ID."
        );
    }

    #[cfg(feature = "ui-probe-test")]
    mod integration {
        #![allow(
            clippy::unwrap_used,
            reason = "Tests fail immediately when fixture setup or assertions are invalid"
        )]
        use super::*;
        use crate::catalog::library::LibraryOperation;
        use gpui::{AppContext, TestAppContext};
        use kinema_core::MediaKind;
        use kinema_core::catalog_normalized::ExternalIdentifier;
        use kinema_core::library_export::{
            ExportCollectionRef, ExportMembership, ExportSource, LibraryExport,
        };

        fn event(
            request_id: u64,
            generation: u64,
            result: Result<LibraryResult, String>,
        ) -> LocalEvent {
            LocalEvent {
                request: LocalRequest {
                    request_id,
                    generation,
                    operation: LibraryOperation::Export,
                },
                revision: 0,
                result,
            }
        }
        fn document() -> LibraryExport {
            LibraryExport::build(
                1,
                Vec::new(),
                [
                    ExportSource {
                        kind: MediaKind::Movie,
                        identifiers: vec![ExternalIdentifier {
                            namespace: "imdb".into(),
                            external_id: "tt0133093".into(),
                        }],
                        collections: vec![ExportMembership {
                            collection: ExportCollectionRef::Watchlist,
                            added_at: 1,
                        }],
                        hidden_at: None,
                        dismissed_at: None,
                        watched: None,
                        progress: None,
                        episodes: Vec::new(),
                    },
                    ExportSource {
                        kind: MediaKind::Movie,
                        identifiers: Vec::new(),
                        collections: vec![ExportMembership {
                            collection: ExportCollectionRef::Watchlist,
                            added_at: 2,
                        }],
                        hidden_at: None,
                        dismissed_at: None,
                        watched: None,
                        progress: None,
                        episodes: Vec::new(),
                    },
                ],
            )
        }
        /// Pretend the snapshot read for `generation` is queued.
        fn queued(c: &mut AppCoordinator, generation: u64, path: PathBuf) -> u64 {
            let id = EXPORT_NAMESPACE | generation;
            c.library_export.generation = generation;
            c.library_export.request = Some((id, path));
            c.library_export.status = Some(ExportStatus::Running);
            id
        }

        #[test]
        fn unavailable_worker_fails_honestly_and_can_be_dismissed() {
            let mut cx = TestAppContext::single();
            let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
            c.update(&mut cx, |c, cx| {
                c.export_library(PathBuf::from("unused.json"), cx);
                let status = c.library_export_status().cloned().unwrap();
                assert!(matches!(status, ExportStatus::Failed(_)));
                assert!(c.library_export.request.is_none());
                c.dismiss_library_export(&ExportStatus::Failed("older".into()), cx);
                assert!(c.library_export_status().is_some());
                c.dismiss_library_export(&status, cx);
                assert!(c.library_export_status().is_none());
            });
        }

        #[test]
        fn snapshot_is_written_and_reported_with_skips() {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("library.json");
            let mut cx = TestAppContext::single();
            let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
            c.update(&mut cx, |c, cx| {
                let id = queued(c, 1, path.clone());
                // A second request while running is ignored, not queued.
                c.export_library(dir.path().join("other.json"), cx);
                assert_eq!(c.library_export.generation, 1);
                let result = Ok(LibraryResult::Export(Box::new(document())));
                assert!(c.apply_export_event(event(id, 1, result), cx).is_none());
                assert!(c.library_export_running());
            });
            cx.run_until_parked();
            c.update(&mut cx, |c, _| {
                assert_eq!(
                    c.library_export_status(),
                    Some(&ExportStatus::Done(
                        "Saved 1 title and 0 episodes. Skipped 1 title without an IMDb or TMDB ID."
                            .into()
                    ))
                );
            });
            assert_eq!(
                LibraryExport::from_json(&std::fs::read(&path).unwrap()).unwrap(),
                document()
            );
        }

        #[test]
        fn read_and_write_failures_are_reported() {
            let dir = tempfile::tempdir().unwrap();
            let mut cx = TestAppContext::single();
            let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
            c.update(&mut cx, |c, cx| {
                let id = queued(c, 1, dir.path().join("a.json"));
                assert!(
                    c.apply_export_event(event(id, 1, Err("Storage failed.".into())), cx)
                        .is_none()
                );
                assert_eq!(
                    c.library_export_status(),
                    Some(&ExportStatus::Failed("Storage failed.".into()))
                );
                let id = queued(c, 2, dir.path().join("missing").join("a.json"));
                let result = Ok(LibraryResult::Export(Box::new(document())));
                assert!(c.apply_export_event(event(id, 2, result), cx).is_none());
            });
            cx.run_until_parked();
            c.update(&mut cx, |c, _| {
                assert_eq!(
                    c.library_export_status(),
                    Some(&ExportStatus::Failed(
                        crate::library_export::ExportWriteError::Location.to_string()
                    ))
                );
            });
        }

        #[test]
        fn stale_and_foreign_events_are_routed_correctly() {
            let dir = tempfile::tempdir().unwrap();
            let mut cx = TestAppContext::single();
            let c = cx.new(|cx| AppCoordinator::fixture(vec![], None, cx));
            c.update(&mut cx, |c, cx| {
                queued(c, 3, dir.path().join("a.json"));
                // An older export's result is consumed without touching state.
                let stale = event(EXPORT_NAMESPACE | 2, 2, Err("late".into()));
                assert!(c.apply_export_event(stale, cx).is_none());
                assert!(c.library_export_running());
                // Personal, flow and playback request IDs are not export events.
                for id in [7, (1 << 62) | 7, (1 << 63) | 7] {
                    assert!(
                        c.apply_export_event(event(id, 0, Err("other".into())), cx)
                            .is_some()
                    );
                }
                assert!(c.library_export_running());
            });
        }
    }
}
