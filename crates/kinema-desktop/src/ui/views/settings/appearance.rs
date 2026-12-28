//! Appearance section: theme cards with previews, poster size with a live
//! preview strip, and Reduce animations.
use super::rows::{self, OptionCard, SettingRow};
use super::*;

/// A tiny window in `palette`: a sidebar strip and a grid of tiles, the
/// first one lit. `half` covers its right half with the light palette
/// (the System card).
fn theme_preview(palette: theme::Palette, half: Option<theme::Palette>) -> Div {
    let layout = theme::layout::settings::THEME_PREVIEW_TILE_GAP;
    let window = |palette: theme::Palette| {
        let tile = |lit: bool| {
            div()
                .flex_1()
                .h_full()
                .rounded(theme::radius::CHIP)
                .bg(if lit {
                    palette.accent
                } else {
                    palette.surface_4
                })
        };
        let line = |first: bool| {
            div()
                .flex_1()
                .flex()
                .gap(layout)
                .child(tile(first))
                .children((0..3).map(|_| tile(false)))
        };
        div()
            .size_full()
            .flex()
            .bg(palette.canvas)
            .child(
                div()
                    .w(theme::layout::settings::THEME_PREVIEW_SIDEBAR)
                    .h_full()
                    .bg(palette.surface_1),
            )
            .child(
                div()
                    .flex_1()
                    .p(s::S8)
                    .flex()
                    .flex_col()
                    .gap(layout)
                    .child(line(true))
                    .child(line(false)),
            )
    };
    div()
        .relative()
        .w_full()
        .h(theme::layout::settings::THEME_PREVIEW_HEIGHT)
        .rounded(theme::radius::CONTROL)
        .overflow_hidden()
        .child(window(palette))
        .children(half.map(|light| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(relative(0.5))
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(relative(2.))
                        .child(window(light)),
                )
        }))
}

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

impl SettingsWindow {
    pub(super) fn appearance(
        &self,
        body: Div,
        p: theme::Palette,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let themes = [
            (
                ThemeChoice::Dark,
                "Dark",
                theme_preview(theme::Palette::dark(), None),
            ),
            (
                ThemeChoice::Light,
                "Light",
                theme_preview(theme::Palette::light(), None),
            ),
            (
                ThemeChoice::System,
                "System",
                theme_preview(theme::Palette::dark(), Some(theme::Palette::light())),
            ),
        ];
        let cards = themes.into_iter().map(|(choice, title, preview)| {
            let weak = cx.entity().downgrade();
            OptionCard::new(("settings-theme", choice as usize), title)
                .selected(self.settings.theme == choice)
                .preview(preview)
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.change("Theme", SettingChange::Theme(choice), cx)
                    });
                })
        });
        let poster = cx.entity().downgrade();
        let motion = cx.entity().downgrade();
        let poster_width = px(self.settings.poster_size.preferred_width())
            * theme::layout::settings::POSTER_PREVIEW_SCALE;
        let strip = div()
            .id("settings-poster-preview")
            .role(Role::Image)
            .aria_label("Poster size preview")
            .mt(s::S12)
            .h(theme::layout::settings::POSTER_STRIP_HEIGHT)
            .p(s::S12)
            .flex()
            .items_end()
            .gap(s::S8)
            .overflow_hidden()
            .rounded(theme::radius::POSTER)
            .bg(p.surface_2)
            .children((0..theme::layout::settings::POSTER_PREVIEW_COUNT).map(|_| {
                div()
                    .flex_none()
                    .w(poster_width)
                    .h(poster_width * theme::layout::poster::POSTER_ASPECT)
                    .rounded(theme::radius::CHIP)
                    .bg(linear_gradient(
                        160.,
                        linear_color_stop(p.surface_5, 0.),
                        linear_color_stop(p.surface_3, 0.8),
                    ))
            }));
        let input = cx.entity().downgrade();
        let reduce = self.settings.reduce_motion == MotionChoice::Always;
        body.child(rows::group_label("Theme", true, &p))
            .child(
                div()
                    .id("settings-themes")
                    .role(Role::RadioGroup)
                    .aria_label("Theme")
                    .grid()
                    .grid_cols(if compact { 1 } else { 3 })
                    .gap(s::S8)
                    .children(cards),
            )
            .child(rows::group_label("Posters", false, &p))
            .child(
                div().flex().child(
                    Segmented::new(
                        "settings-poster",
                        [
                            (PosterSize::Small, "Small".into()),
                            (PosterSize::Medium, "Medium".into()),
                            (PosterSize::Large, "Large".into()),
                        ],
                        self.settings.poster_size,
                    )
                    .label("Poster size")
                    .on_change(move |value, _, cx| {
                        let _ = poster.update(cx, |this, cx| {
                            this.change("Poster size", SettingChange::Poster(*value), cx)
                        });
                    }),
                ),
            )
            .child(strip)
            .child(rows::group_label("Input", false, &p))
            .child(
                div().flex().child(
                    Segmented::new(
                        "settings-input",
                        [
                            (InputChoice::Mouse, "Mouse".into()),
                            (InputChoice::Touch, "Touch".into()),
                            (InputChoice::Tv, "TV".into()),
                        ],
                        self.settings.input,
                    )
                    .label("Input")
                    .on_change(move |value, _, cx| {
                        let _ = input.update(cx, |this, cx| {
                            this.change("Input", SettingChange::Input(*value), cx)
                        });
                    }),
                ),
            )
            .child(
                div()
                    .mt(s::S8)
                    .text_at(TextRole::BodySm, &theme::metrics(cx))
                    .text_color(p.ink_3)
                    .child(input_hint(self.settings.input)),
            )
            .child(
                div().mt(grid_gap()).child(rows::list(
                    "appearance-motion",
                    "Motion",
                    [SettingRow::new("settings-motion-row", "Reduce animations")
                        .info(motion_hint(theme::os_reduce_motion(cx)))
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
                        .into_any_element()],
                    &p,
                )),
            )
    }
}

/// Space between the poster preview and the motion list (a group's top gap).
fn grid_gap() -> Pixels {
    theme::layout::settings::GROUP_TOP
}

#[cfg(test)]
mod tests {
    #[test]
    fn motion_hint_reports_the_os_reading() {
        assert!(super::motion_hint(true).contains("currently reduced motion"));
        assert!(super::motion_hint(false).contains("currently full motion"));
    }
}
