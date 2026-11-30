//! Native (OS) notification policy.
//!
//! In-app surfaces (toasts, the Transfers panel) report every event while the
//! main window is visible. A native notification is only a fallback for a short
//! allowlist of terminal problems that happen while the main window is hidden,
//! so nothing is reported twice. This module decides when to send one and what
//! it says; the desktop crate maps its own events onto [`NativeAlertKind`] and
//! delivers the result.

/// Wait this long after the first event of a burst so that failures arriving
/// together (for example every download stopping on a full disk) become one
/// notification.
pub const SETTLE_MS: u64 = 1_500;
/// At most one native notification per this interval. Events during the
/// cooldown are coalesced into one summary sent when it ends.
pub const MIN_INTERVAL_MS: u64 = 60_000;
/// Longest title shown in a notification, in characters, before an ellipsis.
pub const MAX_TITLE_CHARS: usize = 60;
/// One tag for every alert, so platforms that support replacement show only
/// the newest summary.
pub const ALERT_TAG: &str = "kinema-alert";

/// The allowlisted events that may reach the OS notification center.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum NativeAlertKind {
    /// A download (acquisition) stopped with a terminal failure.
    AcquisitionFailed,
    /// Managed media storage could not be written (disk or cache full, I/O
    /// failure). Takes priority over acquisition failures in a summary.
    StorageCritical,
}

/// Safe, ready-to-show text. Never contains URLs, paths or credentials.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeAlert {
    pub tag: &'static str,
    pub title: String,
    pub body: String,
}

/// Whether an allowlisted event may become a native notification now.
/// While the main window is visible, the in-app surface already reports it.
pub const fn eligible(main_hidden: bool) -> bool {
    main_hidden
}

/// Pending, coalesced alerts plus the rate limit. Time is injected as
/// milliseconds from any monotonic epoch so the policy is testable.
#[derive(Debug, Default)]
pub struct NativeAlerts {
    acquisitions: u32,
    storage: u32,
    /// The title of the first acquisition failure in the batch, if safe.
    first_title: Option<String>,
    first_pending_ms: Option<u64>,
    last_sent_ms: Option<u64>,
}

impl NativeAlerts {
    /// Record an allowlisted event. Ignored unless [`eligible`].
    pub fn record(
        &mut self,
        kind: NativeAlertKind,
        title: Option<&str>,
        main_hidden: bool,
        now_ms: u64,
    ) {
        if !eligible(main_hidden) {
            return;
        }
        match kind {
            NativeAlertKind::AcquisitionFailed => {
                if self.acquisitions == 0 {
                    self.first_title = title.and_then(safe_title);
                }
                self.acquisitions = self.acquisitions.saturating_add(1);
            }
            NativeAlertKind::StorageCritical => self.storage = self.storage.saturating_add(1),
        }
        self.first_pending_ms.get_or_insert(now_ms);
    }

    /// Whether anything is waiting to be sent.
    pub fn is_pending(&self) -> bool {
        self.first_pending_ms.is_some()
    }

    /// Return the notification to send now, if any. Pending alerts are dropped
    /// once the main window is visible again: the in-app state reports them.
    pub fn poll(&mut self, main_hidden: bool, now_ms: u64) -> Option<NativeAlert> {
        let first = self.first_pending_ms?;
        if !eligible(main_hidden) {
            self.clear();
            return None;
        }
        if now_ms.saturating_sub(first) < SETTLE_MS {
            return None;
        }
        if self
            .last_sent_ms
            .is_some_and(|last| now_ms.saturating_sub(last) < MIN_INTERVAL_MS)
        {
            return None;
        }
        let alert = self.compose();
        self.clear();
        self.last_sent_ms = Some(now_ms);
        Some(alert)
    }

    fn clear(&mut self) {
        self.acquisitions = 0;
        self.storage = 0;
        self.first_title = None;
        self.first_pending_ms = None;
    }

    fn compose(&self) -> NativeAlert {
        let (title, body) = if self.storage > 0 {
            (
                "Kinema media storage problem".to_owned(),
                "Downloads stopped because media could not be saved. Free disk space or \
                 clean unused media in Transfers."
                    .to_owned(),
            )
        } else if self.acquisitions > 1 {
            (
                format!("{} downloads failed", self.acquisitions),
                "Open Kinema to see details in Transfers.".to_owned(),
            )
        } else {
            (
                "Download failed".to_owned(),
                match &self.first_title {
                    Some(name) => format!(
                        "\u{201c}{name}\u{201d} stopped downloading. Open Kinema to see \
                         details in Transfers."
                    ),
                    None => {
                        "A download stopped. Open Kinema to see details in Transfers.".to_owned()
                    }
                },
            )
        };
        NativeAlert {
            tag: ALERT_TAG,
            title,
            body,
        }
    }
}

/// A display title safe for a notification, or `None` to use generic text.
///
/// Control characters are removed and whitespace collapsed. Text that looks
/// like a URL or a filesystem path is rejected outright rather than edited.
pub fn safe_title(title: &str) -> Option<String> {
    let cleaned = title
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() || looks_like_location(&cleaned) {
        return None;
    }
    Some(if cleaned.chars().count() > MAX_TITLE_CHARS {
        let mut short: String = cleaned.chars().take(MAX_TITLE_CHARS - 1).collect();
        short.truncate(short.trim_end().len());
        short.push('\u{2026}');
        short
    } else {
        cleaned
    })
}

fn looks_like_location(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    lower.contains("://")
        || lower.contains("www.")
        || text.contains('\\')
        || text.starts_with('/')
        || text.starts_with('~')
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIDDEN: bool = true;
    const VISIBLE: bool = false;

    fn some<T>(value: Option<T>) -> T {
        let Some(value) = value else {
            panic!("expected a value");
        };
        value
    }

    fn settled(alerts: &mut NativeAlerts, now: u64) -> Option<NativeAlert> {
        alerts.poll(HIDDEN, now + SETTLE_MS)
    }

    #[test]
    fn nothing_is_recorded_while_main_is_visible() {
        let mut alerts = NativeAlerts::default();
        alerts.record(NativeAlertKind::AcquisitionFailed, Some("Film"), VISIBLE, 0);
        alerts.record(NativeAlertKind::StorageCritical, None, VISIBLE, 0);
        assert!(!alerts.is_pending());
        assert_eq!(settled(&mut alerts, 0), None);
    }

    #[test]
    fn single_failure_names_the_title_after_settling() {
        let mut alerts = NativeAlerts::default();
        alerts.record(NativeAlertKind::AcquisitionFailed, Some("Film"), HIDDEN, 0);
        assert_eq!(alerts.poll(HIDDEN, SETTLE_MS - 1), None);
        let alert = some(alerts.poll(HIDDEN, SETTLE_MS));
        assert_eq!(alert.tag, ALERT_TAG);
        assert_eq!(alert.title, "Download failed");
        assert!(alert.body.contains("\u{201c}Film\u{201d}"));
        assert!(!alerts.is_pending());
    }

    #[test]
    fn burst_coalesces_into_one_summary() {
        let mut alerts = NativeAlerts::default();
        for at in [0, 10, 20] {
            alerts.record(NativeAlertKind::AcquisitionFailed, Some("Film"), HIDDEN, at);
        }
        let alert = some(settled(&mut alerts, 0));
        assert_eq!(alert.title, "3 downloads failed");
        assert!(!alert.body.contains("Film"));
        assert_eq!(settled(&mut alerts, 0), None);
    }

    #[test]
    fn storage_takes_priority_over_acquisition_failures() {
        let mut alerts = NativeAlerts::default();
        alerts.record(NativeAlertKind::AcquisitionFailed, Some("Film"), HIDDEN, 0);
        alerts.record(NativeAlertKind::StorageCritical, None, HIDDEN, 5);
        let alert = some(settled(&mut alerts, 0));
        assert_eq!(alert.title, "Kinema media storage problem");
    }

    #[test]
    fn rate_limit_defers_and_coalesces_until_the_interval_ends() {
        let mut alerts = NativeAlerts::default();
        alerts.record(NativeAlertKind::AcquisitionFailed, Some("A"), HIDDEN, 0);
        assert!(settled(&mut alerts, 0).is_some());
        let sent = SETTLE_MS;
        alerts.record(
            NativeAlertKind::AcquisitionFailed,
            Some("B"),
            HIDDEN,
            sent + 100,
        );
        alerts.record(
            NativeAlertKind::AcquisitionFailed,
            Some("C"),
            HIDDEN,
            sent + 200,
        );
        assert_eq!(alerts.poll(HIDDEN, sent + MIN_INTERVAL_MS - 1), None);
        assert!(alerts.is_pending());
        let alert = some(alerts.poll(HIDDEN, sent + MIN_INTERVAL_MS));
        assert_eq!(alert.title, "2 downloads failed");
    }

    #[test]
    fn showing_main_drops_pending_alerts() {
        let mut alerts = NativeAlerts::default();
        alerts.record(NativeAlertKind::StorageCritical, None, HIDDEN, 0);
        assert_eq!(alerts.poll(VISIBLE, SETTLE_MS), None);
        assert!(!alerts.is_pending());
        assert_eq!(settled(&mut alerts, 0), None);
    }

    #[test]
    fn unsafe_titles_fall_back_to_generic_text() {
        for title in [
            "https://example.com/file.mkv",
            "www.example.com",
            "/home/user/Movies/film.mkv",
            "~/film.mkv",
            "C:\\Users\\me\\film.mkv",
            "c:/media/film.mkv",
            "a\\b",
            "  \n\t ",
        ] {
            assert_eq!(safe_title(title), None, "{title:?}");
            let mut alerts = NativeAlerts::default();
            alerts.record(NativeAlertKind::AcquisitionFailed, Some(title), HIDDEN, 0);
            let alert = some(settled(&mut alerts, 0));
            assert!(alert.body.starts_with("A download stopped"), "{title:?}");
        }
    }

    #[test]
    fn safe_titles_are_cleaned_and_bounded() {
        assert_eq!(
            safe_title(" AC/DC:\tLet\u{7}There  Be Rock ").as_deref(),
            Some("AC/DC: Let There Be Rock")
        );
        let long = "x".repeat(MAX_TITLE_CHARS + 10);
        let short = some(safe_title(&long));
        assert_eq!(short.chars().count(), MAX_TITLE_CHARS);
        assert!(short.ends_with('\u{2026}'));
        assert_eq!(
            safe_title("Show · S01E02").as_deref(),
            Some("Show · S01E02")
        );
    }

    #[test]
    fn counters_saturate() {
        let mut alerts = NativeAlerts {
            acquisitions: u32::MAX,
            first_pending_ms: Some(0),
            ..NativeAlerts::default()
        };
        alerts.record(NativeAlertKind::AcquisitionFailed, None, HIDDEN, 0);
        assert_eq!(alerts.acquisitions, u32::MAX);
    }
}
