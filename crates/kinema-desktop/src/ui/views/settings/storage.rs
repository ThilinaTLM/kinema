//! Storage section: usage card (amount, meter, legend, Clean up), Limit
//! presets with Custom, the media Folder with Open, and Export library.
//!
//! Sizes are shown as "GB" and counted in binary units (1 GB = 2³⁰ bytes),
//! matching the stored limit.
use super::rows::{self, SettingRow, Status};
use super::*;
use crate::controllers::coordinator::{ExportStatus, NoticeTopic};
use crate::ui::primitives::choice_card::ChoiceChip;
use crate::ui::primitives::tooltip::tooltip;

const GB: u64 = 1024 * 1024 * 1024;
/// Limit presets, in GB.
pub(super) const LIMIT_PRESETS: [u64; 4] = [10, 20, 50, 100];

/// `gb` in bytes; `None` for 0 or an overflow.
pub(super) fn gb_bytes(gb: u64) -> Option<u64> {
    gb.checked_mul(GB).filter(|bytes| *bytes > 0)
}
/// Whole GB in `bytes` (rounded down; the Custom field's text).
pub(super) fn whole_gb(bytes: u64) -> u64 {
    bytes / GB
}
/// The preset `bytes` is exactly, if any.
pub(super) fn limit_preset(bytes: u64) -> Option<u64> {
    LIMIT_PRESETS
        .into_iter()
        .find(|gb| gb_bytes(*gb) == Some(bytes))
}
/// A typed Custom limit: a positive whole number of GB.
pub(super) fn parse_limit(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok().and_then(gb_bytes)
}

pub(super) fn bytes_label(bytes: u64) -> String {
    format!("{} GB", gb_number(bytes))
}
/// One decimal place, the number alone ("14.0").
fn gb_number(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / GB as f64)
}
/// A limit has no decimals when it is whole ("20 GB").
fn limit_label(bytes: u64) -> String {
    if bytes.is_multiple_of(GB) {
        format!("{} GB", bytes / GB)
    } else {
        bytes_label(bytes)
    }
}

/// What the usage card shows: the space counted against the limit, how much
/// of it is downloaded, and the rest held for files still downloading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Usage {
    pub(super) used: u64,
    pub(super) limit: u64,
    pub(super) downloaded: u64,
    pub(super) reserved: u64,
}
impl Usage {
    /// `None` when the media service could not total its files (an
    /// unavailable reading is never shown as an empty cache).
    pub(super) fn from_snapshot(snapshot: &crate::media::UsageSnapshot) -> Option<Self> {
        if snapshot.reserved_bytes == u64::MAX {
            return None;
        }
        let used = snapshot.reserved_bytes.max(snapshot.downloaded_bytes);
        Some(Self {
            used,
            limit: snapshot.limit_bytes,
            downloaded: snapshot.downloaded_bytes,
            reserved: used - snapshot.downloaded_bytes,
        })
    }
    /// Meter fractions of the limit: (downloaded, reserved), each clamped so
    /// together they never exceed the bar.
    pub(super) fn fractions(&self) -> (f32, f32) {
        if self.limit == 0 {
            return (0., 0.);
        }
        let of = |bytes: u64| (bytes as f64 / self.limit as f64).clamp(0., 1.) as f32;
        let downloaded = of(self.downloaded);
        (downloaded, of(self.reserved).min(1. - downloaded))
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

impl SettingsWindow {
    pub(super) fn storage(&self, body: Div, p: theme::Palette, cx: &Context<Self>) -> Div {
        body.child(self.usage_card(&p, cx))
            .child(div().mt(s::S12).child(rows::list(
                "storage-list",
                "Storage",
                [self.limit_setting(&p, cx), self.folder_row(&p)],
                &p,
            )))
            .child(rows::group_label("Library", false, &p))
            .child(rows::list(
                "library-list",
                "Library",
                [self.export_row(cx)],
                &p,
            ))
    }

    fn usage_card(&self, p: &theme::Palette, cx: &Context<Self>) -> AnyElement {
        let usage = self
            .coordinator
            .read(cx)
            .usage
            .as_ref()
            .and_then(Usage::from_snapshot);
        let cleaning = self
            .pending
            .values()
            .any(|pending| matches!(pending, Pending::Cleanup));
        let weak = cx.entity().downgrade();
        let clean = Button::new("cleanup-unused", "Clean up")
            .size(crate::ui::primitives::button::ButtonSize::Md)
            .busy(cleaning)
            .tooltip(CLEANUP_TIP)
            .on_click(move |_, _, cx| {
                let _ = weak.update(cx, |this, cx| this.clean_up(cx));
            });
        let card = div()
            .id("storage-usage")
            .role(Role::Group)
            .p(s::S16)
            .flex()
            .flex_col()
            .gap(s::S12)
            .rounded(theme::radius::POPOVER)
            .bg(p.surface_1)
            .shadow(theme::lighting::rim(p));
        let Some(usage) = usage else {
            return card
                .aria_label("Storage use unavailable")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s::S12)
                        .child(div().flex_1().child(rows::status_line(
                            &Status::new(Tone::Warn, "Storage use is unavailable"),
                            false,
                            false,
                            p,
                        )))
                        .child(clean),
                )
                .into_any_element();
        };
        let (downloaded, reserved) = usage.fractions();
        let summary = format!(
            "{} of {} used",
            bytes_label(usage.used),
            limit_label(usage.limit)
        );
        let legend = |color: Hsla, label: String| {
            div()
                .flex()
                .items_center()
                .gap(s::S6)
                .child(
                    div()
                        .size(theme::layout::settings::STATUS_DOT)
                        .rounded(theme::radius::PILL)
                        .bg(color),
                )
                .child(label)
        };
        let reserved_ink = p
            .accent
            .opacity(theme::layout::settings::METER_RESERVED_OPACITY);
        card.aria_label(SharedString::from(summary))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s::S12)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_baseline()
                            .gap(s::S6)
                            .child(
                                div()
                                    .text(TextRole::Headline)
                                    .weight(Weight::Bold)
                                    .tabular()
                                    .child(gb_number(usage.used)),
                            )
                            .child(
                                div()
                                    .text(TextRole::Body)
                                    .weight(Weight::Medium)
                                    .text_color(p.ink_3)
                                    .child(format!("of {}", limit_label(usage.limit))),
                            ),
                    )
                    .child(clean),
            )
            .child(
                div()
                    .h(theme::layout::settings::METER_HEIGHT)
                    .w_full()
                    .flex()
                    .rounded(theme::radius::PILL)
                    .overflow_hidden()
                    .bg(p.surface_3)
                    .child(div().h_full().w(relative(downloaded)).bg(p.accent))
                    .child(div().h_full().w(relative(reserved)).bg(reserved_ink)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s::S16)
                    .text(TextRole::Body)
                    .text_color(p.ink_3)
                    .child(legend(
                        p.accent,
                        format!("Downloaded {}", bytes_label(usage.downloaded)),
                    ))
                    .child(
                        div()
                            .id("storage-reserved")
                            .tooltip(tooltip(RESERVED_TIP))
                            .child(legend(
                                reserved_ink,
                                format!("Reserved {}", bytes_label(usage.reserved)),
                            )),
                    ),
            )
            .into_any_element()
    }

    fn clean_up(&mut self, cx: &mut Context<Self>) {
        if self.fixture {
            self.errors
                .insert("Cleanup", "Freed 1.0 GB. Files in use were kept.".into());
        } else if let Some(g) = self
            .coordinator
            .update(cx, |state, cx| state.command(AppAction::CleanupUnused, cx))
        {
            self.pending.insert(g, Pending::Cleanup);
        } else {
            self.errors.insert(
                "Cleanup",
                "Kinema is busy. Try cleaning up again in a moment.".into(),
            );
        }
        cx.notify();
    }

    fn limit_setting(&self, p: &theme::Palette, cx: &Context<Self>) -> AnyElement {
        let current = self.settings.media_limit_bytes;
        let preset = limit_preset(current).filter(|_| !self.custom_limit);
        let mut chips = div()
            .id("storage-limit-options")
            .role(Role::RadioGroup)
            .aria_label("Storage limit")
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s::S6);
        for gb in LIMIT_PRESETS {
            let weak = cx.entity().downgrade();
            chips = chips.child(
                ChoiceChip::new(("storage-limit", gb as usize), format!("{gb} GB"))
                    .selected(preset == Some(gb))
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.choose_limit(Some(gb), cx));
                    }),
            );
        }
        let custom = self.custom_limit || preset.is_none();
        let weak = cx.entity().downgrade();
        chips = chips.child(
            ChoiceChip::new("storage-limit-custom", "Custom")
                .selected(custom)
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.choose_limit(None, cx);
                        this.limit.read(cx).focus_handle(cx).focus(window, cx);
                    });
                }),
        );
        if custom {
            chips = chips.child(
                div()
                    .flex()
                    .items_center()
                    .gap(s::S6)
                    .child(div().w(s::S48 * 2.).child(self.limit.clone()))
                    .child(div().text_color(p.ink_3).child("GB")),
            );
        }
        SettingRow::new("storage-limit-row", "Limit")
            .info(LIMIT_TIP)
            .wrap(true)
            .control(chips)
            .into_any_element()
    }

    /// A preset applies at once; `None` (Custom) shows the field, which
    /// applies on Enter or when it loses focus.
    pub(super) fn choose_limit(&mut self, gb: Option<u64>, cx: &mut Context<Self>) {
        match gb {
            Some(gb) => {
                self.custom_limit = false;
                self.errors.remove("Cache limit");
                self.limit
                    .update(cx, |input, cx| input.set_text(gb.to_string(), cx));
                if gb_bytes(gb) != Some(self.settings.media_limit_bytes) {
                    self.change("Cache limit", SettingChange::LimitGb(gb), cx);
                }
            }
            None => self.custom_limit = true,
        }
        cx.notify();
    }

    fn folder_row(&self, p: &theme::Palette) -> AnyElement {
        let (path, folder) = match &self.environment.media_dir {
            Check::Checking => (SharedString::from("Looking…"), None),
            Check::Done(Some(dir)) => (dir.display().to_string().into(), Some(dir.clone())),
            Check::Done(None) => (SharedString::from("Unavailable"), None),
        };
        let open = Button::new("storage-open-folder", "Open")
            .size(crate::ui::primitives::button::ButtonSize::Md)
            .name("Open the storage folder")
            .disabled(folder.is_none())
            .on_click(move |_, _, cx| {
                if let Some(folder) = &folder {
                    // The platform opens it off the UI thread, without a shell.
                    cx.open_with_system(folder);
                }
            });
        SettingRow::new("storage-folder", "Folder")
            .control(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(s::S12)
                    .child(
                        div()
                            .id("storage-folder-path")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text(TextRole::Mono)
                            .text_color(p.ink_3)
                            .tooltip(tooltip(path.clone()))
                            .child(path),
                    )
                    .child(open),
            )
            .into_any_element()
    }

    fn export_row(&self, cx: &Context<Self>) -> AnyElement {
        let status = self.coordinator.read(cx).library_export_status().cloned();
        let running = status == Some(ExportStatus::Running);
        let weak = cx.entity().downgrade();
        let mut row = SettingRow::new("library-export", "Export library")
            .info(EXPORT_TIP)
            .action(
                Button::new("settings-export-library", "Export…")
                    .size(crate::ui::primitives::button::ButtonSize::Md)
                    .busy(running)
                    .on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| this.export_library(window, cx));
                    }),
            );
        row = match status {
            Some(ExportStatus::Running) => row.status(Status::new(Tone::Busy, "Exporting…")),
            Some(ExportStatus::Done(message)) => row.status(Status::new(Tone::Ok, message)),
            Some(ExportStatus::Failed(message)) => row.status(Status::new(Tone::Error, message)),
            None => row,
        };
        row.into_any_element()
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

    // The welcome sheet's Storage step reuses these.
    pub(super) fn usage_line(&self, p: theme::Palette, cx: &Context<Self>) -> AnyElement {
        let usage = self
            .coordinator
            .read(cx)
            .usage
            .as_ref()
            .and_then(Usage::from_snapshot);
        text(
            usage
                .map(|u| {
                    format!(
                        "{} of {} used ({} downloaded)",
                        bytes_label(u.used),
                        limit_label(u.limit),
                        bytes_label(u.downloaded)
                    )
                })
                .unwrap_or_else(|| "Storage use is unavailable.".into()),
            p.ink_2,
        )
    }
    pub(super) fn limit_row(&self) -> AnyElement {
        row("Limit (GB)", self.limit.clone())
    }
    pub(super) fn location_line(&self, p: theme::Palette) -> AnyElement {
        text(location_label(&self.environment.media_dir), p.ink_3)
    }
}

const CLEANUP_TIP: &str =
    "Removes downloads that aren't playing. Your own files and anything in use are kept.";
const RESERVED_TIP: &str = "Space held for files that are still downloading.";
const LIMIT_TIP: &str =
    "Downloads stop at the limit. Clean up to make room; nothing is removed on its own.";
const EXPORT_TIP: &str = "Saves your Library, watched history and resume points as a JSON file. \
     Keys and file locations are never included.";
