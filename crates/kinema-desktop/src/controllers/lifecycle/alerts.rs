//! Native notification fallback for allowlisted failures while Main is hidden.
//! The policy (eligibility, coalescing, rate limit, safe text) lives in
//! `kinema_core::notifications`; this module maps media failures onto it and
//! delivers through GPUI's `show_system_notification`.
use super::Lifecycle;
use crate::media::MediaError;
use gpui::{App, SystemNotification};
use kinema_core::notifications::{ALERT_TAG, NativeAlertKind};

/// The allowlist: which terminal media failures may become native alerts.
/// Session ends, capacity refusals and admission errors stay in-app only.
pub(crate) fn alert_kind(error: &MediaError) -> Option<NativeAlertKind> {
    match error {
        MediaError::Storage | MediaError::CacheFull => Some(NativeAlertKind::StorageCritical),
        MediaError::UnsupportedRange
        | MediaError::Upstream
        | MediaError::RetryAfterExceedsBudget
        | MediaError::ConnectTimeout
        | MediaError::RequestTimeout
        | MediaError::BodyRead
        | MediaError::RenewalExhausted
        | MediaError::IdentityMismatch => Some(NativeAlertKind::AcquisitionFailed),
        MediaError::FileExceedsLimit { .. }
        | MediaError::UnknownSize
        | MediaError::Canceled
        | MediaError::Busy
        | MediaError::InvalidLocalFile => None,
    }
}

fn now_ms(owner: &Lifecycle) -> u64 {
    owner.alert_epoch.elapsed().as_millis() as u64
}

/// Record a terminal media failure the coordinator applied to its state.
pub(crate) fn report_media_failure(error: &MediaError, title: Option<&str>, cx: &mut App) {
    let Some(kind) = alert_kind(error) else {
        return;
    };
    if !cx.has_global::<Lifecycle>() {
        return;
    }
    let owner = cx.global_mut::<Lifecycle>();
    let now = now_ms(owner);
    let hidden = owner.hidden && !owner.quitting;
    owner.alerts.record(kind, title, hidden, now);
}

/// Send the coalesced alert when the policy allows. Called by the owner's watch.
pub(super) fn poll(cx: &mut App) {
    let owner = cx.global_mut::<Lifecycle>();
    if !owner.alerts.is_pending() {
        return;
    }
    let now = now_ms(owner);
    let hidden = owner.hidden && !owner.quitting;
    if let Some(alert) = owner.alerts.poll(hidden, now) {
        tracing::info!(tag = alert.tag, "Native alert sent");
        cx.show_system_notification(SystemNotification {
            tag: alert.tag.into(),
            title: alert.title.into(),
            body: alert.body.into(),
            actions: Vec::new(),
        });
    }
}

/// Activating an alert restores Main on its Transfers panel.
pub(super) fn install_response(cx: &mut App) {
    cx.on_system_notification_response(|response, cx| {
        if response.tag.as_ref() == ALERT_TAG {
            super::show_transfers(cx);
        } else {
            super::show_main(cx);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_covers_terminal_acquisition_and_storage_failures_only() {
        assert_eq!(
            alert_kind(&MediaError::CacheFull),
            Some(NativeAlertKind::StorageCritical)
        );
        assert_eq!(
            alert_kind(&MediaError::Storage),
            Some(NativeAlertKind::StorageCritical)
        );
        for error in [
            MediaError::Upstream,
            MediaError::UnsupportedRange,
            MediaError::RetryAfterExceedsBudget,
            MediaError::ConnectTimeout,
            MediaError::RequestTimeout,
            MediaError::BodyRead,
            MediaError::RenewalExhausted,
            MediaError::IdentityMismatch,
        ] {
            assert_eq!(
                alert_kind(&error),
                Some(NativeAlertKind::AcquisitionFailed),
                "{error:?}"
            );
        }
        for error in [
            MediaError::Canceled,
            MediaError::Busy,
            MediaError::UnknownSize,
            MediaError::InvalidLocalFile,
            MediaError::FileExceedsLimit { size: 2, limit: 1 },
        ] {
            assert_eq!(alert_kind(&error), None, "{error:?}");
        }
    }
}
