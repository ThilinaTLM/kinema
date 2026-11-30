//! OS reduced-motion preference (read-only adapter; the UI owns the task).
//!
//! [`watch`] sends the current preference, then any change it can observe.
//! Nothing is sent when the preference cannot be read, so the caller keeps
//! "not reduced"; the failure is logged once at debug level.
//!
//! - **Linux:** the XDG desktop portal Settings interface, through zbus (no KDE
//!   or GTK library). `org.freedesktop.appearance` `reduced-motion` = 1 or
//!   `org.gnome.desktop.interface` `enable-animations` = false means reduced.
//!   `SettingChanged` signals update it live.
//! - **Windows:** `UISettings.AnimationsEnabled` (the "Animation effects" switch),
//!   read once at startup. Compile-checked only; unqualified.
//! - **macOS:** `NSWorkspace.accessibilityDisplayShouldReduceMotion`, read once
//!   at startup. Compile-checked only; unqualified.

use smol::channel::Sender;

/// Send the OS preference (`true` = reduce motion) and later changes until the
/// receiver closes or the source ends. Run it on a background executor.
pub async fn watch(updates: Sender<bool>) {
    platform::watch(updates).await;
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;

    use smol::channel::Sender;
    use smol::stream::StreamExt;
    use zbus::zvariant::{OwnedValue, Value};

    const APPEARANCE: &str = "org.freedesktop.appearance";
    const REDUCED_MOTION: &str = "reduced-motion";
    const GNOME_INTERFACE: &str = "org.gnome.desktop.interface";
    const ENABLE_ANIMATIONS: &str = "enable-animations";

    pub(super) async fn watch(updates: Sender<bool>) {
        if let Err(error) = run(&updates).await {
            tracing::debug!(
                category = "reduced_motion",
                %error,
                "Could not read the desktop portal motion setting; motion is not reduced"
            );
        }
    }

    async fn run(updates: &Sender<bool>) -> zbus::Result<()> {
        let connection = zbus::Connection::session().await?;
        let proxy = zbus::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )
        .await?;
        // Subscribe before the first read so no change falls in between.
        let mut changes = proxy.receive_signal("SettingChanged").await?;
        // ReadAll (portal v1+) returns plain values and omits absent keys.
        let all: HashMap<String, HashMap<String, OwnedValue>> = proxy
            .call("ReadAll", &(&[APPEARANCE, GNOME_INTERFACE][..],))
            .await?;
        let mut state = PortalMotion::default();
        for (namespace, values) in &all {
            for (key, value) in values {
                state.record(namespace, key, value);
            }
        }
        let mut sent = state.reduced();
        if updates.send(sent).await.is_err() {
            return Ok(());
        }
        while let Some(message) = changes.next().await {
            let Ok((namespace, key, value)) =
                message.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if state.record(&namespace, &key, &value) && state.reduced() != sent {
                sent = state.reduced();
                if updates.send(sent).await.is_err() {
                    return Ok(());
                }
            }
        }
        tracing::debug!(
            category = "reduced_motion",
            "Desktop portal setting stream ended; keeping the last motion setting"
        );
        Ok(())
    }

    /// The two portal signals that can ask for reduced motion.
    #[derive(Debug, Default)]
    pub(super) struct PortalMotion {
        reduced_motion: Option<u32>,
        enable_animations: Option<bool>,
    }

    impl PortalMotion {
        /// Record one portal setting; true when it is one of ours. Values of an
        /// unexpected type clear that signal instead of guessing.
        pub(super) fn record(&mut self, namespace: &str, key: &str, value: &Value<'_>) -> bool {
            match (namespace, key) {
                (APPEARANCE, REDUCED_MOTION) => {
                    self.reduced_motion = value.downcast_ref::<u32>().ok();
                    true
                }
                (GNOME_INTERFACE, ENABLE_ANIMATIONS) => {
                    self.enable_animations = value.downcast_ref::<bool>().ok();
                    true
                }
                _ => false,
            }
        }

        /// Either signal asking for less motion wins. Unknown `reduced-motion`
        /// values mean "no preference", as the portal specifies.
        pub(super) fn reduced(&self) -> bool {
            self.reduced_motion == Some(1) || self.enable_animations == Some(false)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn absent_signals_are_not_reduced() {
            assert!(!PortalMotion::default().reduced());
        }

        #[test]
        fn appearance_reduced_motion_follows_the_portal_values() {
            let mut state = PortalMotion::default();
            assert!(state.record(APPEARANCE, REDUCED_MOTION, &Value::U32(1)));
            assert!(state.reduced());
            state.record(APPEARANCE, REDUCED_MOTION, &Value::U32(0));
            assert!(!state.reduced());
            // Unknown values are "no preference".
            state.record(APPEARANCE, REDUCED_MOTION, &Value::U32(7));
            assert!(!state.reduced());
        }

        #[test]
        fn gnome_disabled_animations_mean_reduced() {
            let mut state = PortalMotion::default();
            assert!(state.record(GNOME_INTERFACE, ENABLE_ANIMATIONS, &Value::Bool(false)));
            assert!(state.reduced());
            state.record(GNOME_INTERFACE, ENABLE_ANIMATIONS, &Value::Bool(true));
            assert!(!state.reduced());
        }

        #[test]
        fn either_signal_asking_for_reduction_wins() {
            let mut state = PortalMotion::default();
            state.record(APPEARANCE, REDUCED_MOTION, &Value::U32(0));
            state.record(GNOME_INTERFACE, ENABLE_ANIMATIONS, &Value::Bool(false));
            assert!(state.reduced());
            state.record(GNOME_INTERFACE, ENABLE_ANIMATIONS, &Value::Bool(true));
            state.record(APPEARANCE, REDUCED_MOTION, &Value::U32(1));
            assert!(state.reduced());
        }

        #[test]
        fn wrapped_values_are_unwrapped_and_wrong_types_are_ignored() {
            let mut state = PortalMotion::default();
            let wrapped = Value::Value(Box::new(Value::U32(1)));
            state.record(APPEARANCE, REDUCED_MOTION, &wrapped);
            assert!(state.reduced());
            state.record(APPEARANCE, REDUCED_MOTION, &Value::Bool(true));
            assert!(!state.reduced());
            state.record(GNOME_INTERFACE, ENABLE_ANIMATIONS, &Value::U32(0));
            assert!(!state.reduced());
        }

        /// Manual: needs a session bus with xdg-desktop-portal running.
        #[test]
        #[ignore = "needs a live desktop portal"]
        fn live_portal_sends_an_initial_reading() {
            let (sender, receiver) = smol::channel::bounded(1);
            let reading = smol::block_on(async {
                let _watch = smol::spawn(super::super::watch(sender));
                smol::future::or(async { receiver.recv().await.ok() }, async {
                    smol::Timer::after(std::time::Duration::from_secs(5)).await;
                    None
                })
                .await
            });
            assert!(reading.is_some(), "no portal reading within 5 s");
        }

        #[test]
        fn unrelated_settings_are_not_recorded() {
            let mut state = PortalMotion::default();
            assert!(!state.record(APPEARANCE, "color-scheme", &Value::U32(1)));
            assert!(!state.record("org.example", REDUCED_MOTION, &Value::U32(1)));
            assert!(!state.reduced());
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use smol::channel::Sender;

    pub(super) async fn watch(updates: Sender<bool>) {
        let read = windows::UI::ViewManagement::UISettings::new()
            .and_then(|settings| settings.AnimationsEnabled());
        match read {
            Ok(enabled) => {
                let _ = updates.send(!enabled).await;
            }
            Err(error) => tracing::debug!(
                category = "reduced_motion",
                %error,
                "Could not read the Windows animation setting; motion is not reduced"
            ),
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2_app_kit::NSWorkspace;
    use smol::channel::Sender;

    pub(super) async fn watch(updates: Sender<bool>) {
        // NSWorkspace is documented as usable from any thread.
        let reduced = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let _ = updates.send(reduced).await;
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod platform {
    use smol::channel::Sender;

    pub(super) async fn watch(_updates: Sender<bool>) {
        tracing::debug!(
            category = "reduced_motion",
            "No OS motion setting on this platform; motion is not reduced"
        );
    }
}
