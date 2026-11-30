//! Storage section.
use super::*;

impl SettingsWindow {
    pub(super) fn storage(
        &self,
        mut body: Div,
        p: theme::Palette,
        weak: WeakEntity<Self>,
        cx: &Context<Self>,
    ) -> Div {
        body = body.child(self.usage_line(p, cx))
                    .child(self.limit_row())
                    .child(Button::new("cleanup-unused", "Clean unused").disabled(self.pending.values().any(|p| matches!(p, Pending::Cleanup))).on_click(move |_, _, cx| { let _ = weak.update(cx, |this, cx| {
                        if this.fixture { this.errors.insert("Cleanup", "Fixture: freed 1.0 GiB; protected files kept.".into()); }
                        else if let Some(g) = this.coordinator.update(cx, |state, cx| state.command(AppAction::CleanupUnused, cx)) { this.pending.insert(g, Pending::Cleanup); }
                        else { this.errors.insert("Cleanup", "Application service unavailable or busy. Retry.".into()); }
                        cx.notify();
                    }); }))
                    .child(text("Only inactive managed media is removed. Original local files and protected sessions are kept.", p.subtle_foreground))
                    .child(self.location_line(p));
        body
    }
    pub(super) fn usage_line(&self, p: theme::Palette, cx: &Context<Self>) -> AnyElement {
        let usage = self.coordinator.read(cx).usage.as_ref();
        text(
            usage
                .map(|u| {
                    format!(
                        "Downloaded {} · reserved {} · limit {}",
                        bytes_label(u.downloaded_bytes),
                        bytes_label(u.reserved_bytes),
                        bytes_label(u.limit_bytes)
                    )
                })
                .unwrap_or_else(|| "Cache usage unavailable (not an empty cache).".into()),
            p.muted_foreground,
        )
    }
    pub(super) fn limit_row(&self) -> AnyElement {
        row("Limit (GiB)", self.limit.clone())
    }
    pub(super) fn location_line(&self, p: theme::Palette) -> AnyElement {
        text(
            location_label(&self.environment.media_dir),
            p.subtle_foreground,
        )
    }
}

/// The managed media folder, resolved off the UI thread by `check_environment`.
pub(super) fn location_label(dir: &Check<Option<std::path::PathBuf>>) -> String {
    match dir {
        Check::Checking => "Location: resolving…".into(),
        Check::Done(Some(path)) => format!("Location: {}", path.display()),
        Check::Done(None) => "Location: the application directories could not be resolved.".into(),
    }
}

pub(super) fn bytes_label(bytes: u64) -> String {
    format!("{:.1} GiB", bytes as f64 / (1024. * 1024. * 1024.))
}
