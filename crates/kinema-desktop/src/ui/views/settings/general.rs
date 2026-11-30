//! General section.
use super::*;
use crate::controllers::coordinator::{ExportStatus, NoticeTopic};

impl SettingsWindow {
    pub(super) fn general(
        &self,
        mut body: Div,
        p: theme::Palette,
        weak: WeakEntity<Self>,
        cx: &Context<Self>,
    ) -> Div {
        body = body.child(text("Startup collection: Movies · provider order", p.foreground)).child(text("Search stays within the selected kind (Movies or Series). Provider collections are not configurable in this scaffold.", p.muted_foreground));
        let coordinator = self.coordinator.downgrade();
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(s::S8)
                .border_t(size::HAIRLINE)
                .border_color(p.border)
                .pt(s::S16)
                .child(
                    div().child(
                        Button::new("welcome-reopen", "Run setup again").on_click(
                            move |_, _, cx| {
                                let _ = coordinator.update(cx, |c, cx| c.open_welcome(cx));
                            },
                        ),
                    ),
                )
                .child(text(
                    "Shows the welcome steps for metadata, debrid, playback and storage in the main window.",
                    p.subtle_foreground,
                )),
        );
        body.child(self.library_data_block(p, weak, cx))
    }

    /// Export of personal records; the outcome is also a main-window toast.
    fn library_data_block(
        &self,
        p: theme::Palette,
        weak: WeakEntity<Self>,
        cx: &Context<Self>,
    ) -> Div {
        let status = self.coordinator.read(cx).library_export_status().cloned();
        let running = status == Some(ExportStatus::Running);
        let mut block = div()
            .flex()
            .flex_col()
            .gap(s::S8)
            .border_t(size::HAIRLINE)
            .border_color(p.border)
            .pt(s::S16)
            .child(
                div()
                    .text(TextSize::Sm)
                    .weight(Weight::Medium)
                    .text_color(p.muted_foreground)
                    .child("Library data"),
            )
            .child(text(
                "Save your Library, watched state and resume points to a JSON file. Titles are identified by IMDb or TMDB IDs; credentials, links and file locations are never included.",
                p.subtle_foreground,
            ))
            .child(
                div().child(
                    Button::new("settings-export-library", "Export library")
                        .icon(IconName::Download)
                        .busy(running)
                        .disabled(running)
                        .on_click(move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| this.export_library(window, cx));
                        }),
                ),
            );
        block = match status {
            Some(ExportStatus::Running) => block.child(text("Exporting…", p.muted_foreground)),
            Some(ExportStatus::Done(message)) => block.child(text(message, p.muted_foreground)),
            Some(ExportStatus::Failed(message)) => block.child(text(message, p.destructive)),
            None => block,
        };
        block
    }

    /// Asks for a destination with the native save prompt, then hands the path
    /// to the coordinator, which reads and writes off the UI thread.
    fn export_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.coordinator.read(cx).library_export_running() {
            return;
        }
        tracing::debug!("UI library export prompt requested");
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        let name = kinema_core::library_export::export_file_name(now_ms);
        // Environment/OS lookup only; no file I/O on the UI thread.
        let directory = directories::BaseDirs::new()
            .map(|dirs| dirs.home_dir().to_path_buf())
            .unwrap_or_default();
        let receiver = cx.prompt_for_new_path(&directory, Some(&name));
        let coordinator = self.coordinator.clone();
        self.export_prompt = Some(
            cx.spawn_in(window, async move |_, cx| match receiver.await {
                Ok(Ok(Some(path))) => {
                    coordinator.update(cx, |c, cx| c.export_library(path, cx));
                }
                Ok(Ok(None)) => {}
                _ => {
                    coordinator.update(cx, |c, cx| {
                        tracing::warn!(
                            category = "file_chooser",
                            "The export save prompt could not be opened"
                        );
                        c.set_notice(NoticeTopic::Files, "The save dialog could not be opened.");
                        cx.notify();
                    });
                }
            }),
        );
    }
}
