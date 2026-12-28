//! Appearance section: theme, poster size, input and animations.
use super::rows::{self, SettingRow};
use super::*;

/// When the switch is off, motion follows the OS; say so, and say what the
/// OS currently asks for (a failed reading counts as "not reduced").
pub(super) fn motion_hint(os_reduced: bool) -> &'static str {
    if os_reduced {
        "When off, Kinema follows your system's motion setting (currently reduced motion)."
    } else {
        "When off, Kinema follows your system's motion setting (currently full motion)."
    }
}

/// What the chosen input changes, in one line.
pub(super) fn input_hint(input: InputChoice) -> &'static str {
    match input {
        InputChoice::Mouse => "Compact controls for a mouse and keyboard.",
        InputChoice::Touch => "Larger buttons and rows for fingers.",
        InputChoice::Tv => "Larger text and buttons, and focus that is always visible.",
    }
}

impl SettingsView {
    pub(super) fn appearance(&self, body: Div, p: theme::Palette, cx: &Context<Self>) -> Div {
        let look = [
            SettingRow::new("settings-theme-row", "Theme")
                .help("System follows your computer or device.")
                .wrap(true)
                .control(self.choice(
                    "settings-theme",
                    "Theme",
                    [
                        (ThemeChoice::Dark, "Dark".into()),
                        (ThemeChoice::Light, "Light".into()),
                        (ThemeChoice::System, "System".into()),
                    ],
                    self.settings.theme,
                    SettingChange::Theme,
                    cx,
                ))
                .into_any_element(),
            SettingRow::new("settings-poster-row", "Poster size")
                .help("Larger posters show fewer titles at once.")
                .wrap(true)
                .control(self.choice(
                    "settings-poster",
                    "Poster size",
                    [
                        (PosterSize::Small, "Small".into()),
                        (PosterSize::Medium, "Medium".into()),
                        (PosterSize::Large, "Large".into()),
                    ],
                    self.settings.poster_size,
                    SettingChange::Poster,
                    cx,
                ))
                .into_any_element(),
        ];
        let motion = cx.entity().downgrade();
        let reduce = self.settings.reduce_motion == MotionChoice::Always;
        let controls = [
            SettingRow::new("settings-input-row", "Input")
                .help(input_hint(self.settings.input))
                .wrap(true)
                .control(self.choice(
                    "settings-input",
                    "Input",
                    [
                        (InputChoice::Mouse, "Mouse".into()),
                        (InputChoice::Touch, "Touch".into()),
                        (InputChoice::Tv, "TV".into()),
                    ],
                    self.settings.input,
                    SettingChange::Input,
                    cx,
                ))
                .into_any_element(),
            SettingRow::new("settings-motion-row", "Reduce animations")
                .help(motion_hint(theme::os_reduce_motion(cx)))
                .control(
                    Switch::new("settings-motion", "Reduce animations", reduce)
                        .label_hidden(true)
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
                )
                .into_any_element(),
        ];
        body.child(rows::group_label("Look", None, false, &p))
            .child(rows::list("appearance-look", "Look", look, &p))
            .child(rows::group_label("Controls", None, false, &p))
            .child(rows::list("appearance-controls", "Controls", controls, &p))
    }

    /// A segmented choice that saves through `change`.
    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        label: &'static str,
        options: [(T, SharedString); 3],
        current: T,
        change: fn(T) -> SettingChange,
        cx: &Context<Self>,
    ) -> Segmented<T> {
        let weak = cx.entity().downgrade();
        Segmented::new(id, options, current)
            .label(label)
            .on_change(move |value, _, cx| {
                let _ = weak.update(cx, |this, cx| this.change(label, change(*value), cx));
            })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn motion_hint_reports_the_os_reading() {
        assert!(super::motion_hint(true).contains("currently reduced motion"));
        assert!(super::motion_hint(false).contains("currently full motion"));
    }
}
