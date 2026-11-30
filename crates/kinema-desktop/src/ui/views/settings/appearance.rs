//! Appearance section.
use super::*;

impl SettingsWindow {
    pub(super) fn appearance(
        &self,
        mut body: Div,
        p: theme::Palette,
        weak: WeakEntity<Self>,
        cx: &App,
    ) -> Div {
        let poster = weak.clone();
        let motion = weak.clone();
        body = body
            .child(row(
                "Theme",
                Segmented::new(
                    "settings-theme",
                    [
                        (ThemeChoice::Dark, "Dark".into()),
                        (ThemeChoice::Light, "Light".into()),
                        (ThemeChoice::System, "System".into()),
                    ],
                    self.settings.theme,
                )
                .on_change(move |value, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.change("Theme", SettingChange::Theme(*value), cx)
                    });
                }),
            ))
            .child(row(
                "Poster size",
                Segmented::new(
                    "settings-poster",
                    [
                        (PosterSize::Small, "S".into()),
                        (PosterSize::Medium, "M".into()),
                        (PosterSize::Large, "L".into()),
                    ],
                    self.settings.poster_size,
                )
                .on_change(move |value, _, cx| {
                    let _ = poster.update(cx, |this, cx| {
                        this.change("Poster size", SettingChange::Poster(*value), cx)
                    });
                }),
            ))
            .child(row(
                "Motion",
                Switch::new(
                    "settings-motion",
                    "Reduce animations",
                    self.settings.reduce_motion == MotionChoice::Always,
                )
                .on_change(move |value, _, cx| {
                    let _ = motion.update(cx, |this, cx| {
                        this.change(
                            "Reduce motion",
                            SettingChange::Motion(if value {
                                MotionChoice::Always
                            } else {
                                MotionChoice::System
                            }),
                            cx,
                        )
                    });
                }),
            ))
            .child(text(
                motion_hint(theme::os_reduce_motion(cx)),
                p.subtle_foreground,
            ));
        body
    }
}

/// When the switch is off, motion follows the OS; say so, and say when the OS
/// currently asks for less (a failed reading counts as "not reduced").
fn motion_hint(os_reduced: bool) -> &'static str {
    if os_reduced {
        "When off, Kinema follows your system, which currently asks for reduced motion."
    } else {
        "When off, Kinema follows your system's reduced-motion setting."
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn motion_hint_reports_the_os_reading() {
        assert!(super::motion_hint(true).contains("currently asks for reduced motion"));
        assert!(!super::motion_hint(false).contains("currently"));
    }
}
