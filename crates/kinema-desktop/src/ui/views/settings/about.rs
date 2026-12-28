//! About section: the app mark, version and Copy; Setup guide › Run again;
//! Licenses; the TMDB attribution line.
use super::rows::{self, SettingRow};
use super::*;
use crate::ui::primitives::assets::LOGO_MARK;

/// The version line, also what Copy puts on the clipboard.
pub(super) fn version_line() -> String {
    format!(
        "Kinema {} · {}",
        env!("CARGO_PKG_VERSION"),
        os_name(std::env::consts::OS)
    )
}
fn os_name(os: &str) -> &str {
    match os {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        other => other,
    }
}

/// Bundled third-party licenses (fonts, icons, UI toolkit).
const LICENSES: [(&str, &str); 5] = [
    ("Mona Sans", "SIL Open Font License 1.1"),
    ("Archivo", "SIL Open Font License 1.1"),
    ("JetBrains Mono", "SIL Open Font License 1.1"),
    ("Phosphor Icons", "MIT License"),
    ("GPUI", "Apache License 2.0"),
];

impl SettingsWindow {
    pub(super) fn about(&self, body: Div, p: theme::Palette, cx: &Context<Self>) -> Div {
        let m = theme::metrics(cx);
        let version = version_line();
        let detail = version
            .strip_prefix("Kinema ")
            .unwrap_or(&version)
            .to_owned();
        let coordinator = self.coordinator.downgrade();
        let licenses = cx.entity().downgrade();
        let hero = div()
            .id("about-kinema")
            .role(Role::Group)
            .aria_label(SharedString::from(version.clone()))
            .flex()
            .items_center()
            .gap(s::S16)
            .p(s::S16)
            .mb(s::S12)
            .rounded(theme::radius::PANEL)
            .bg(p.surface_1)
            .shadow(theme::lighting::rim(&p))
            .child(
                div()
                    .flex_none()
                    .size(theme::layout::settings::ABOUT_MARK)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme::radius::PANEL)
                    .bg(p.accent)
                    .child(
                        svg()
                            .path(LOGO_MARK)
                            .size(theme::layout::settings::ABOUT_MARK_GLYPH)
                            .text_color(p.accent_ink),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_at(TextRole::Headline, &m)
                            .weight(Weight::Bold)
                            .child("Kinema"),
                    )
                    .child(div().text_color(p.ink_3).child(detail)),
            )
            .child(
                Button::new("about-copy", "Copy")
                    .variant(ButtonVariant::Ghost)
                    .size(crate::ui::primitives::button::ButtonSize::Md)
                    .name("Copy version")
                    .tooltip("Copy the version for a bug report")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(version.clone()))
                    }),
            );
        let setup = SettingRow::new("about-setup", "Setup guide")
            .tip("Walks through services, playback and storage again.")
            .action(
                Button::new("welcome-reopen", "Run again")
                    .size(crate::ui::primitives::button::ButtonSize::Md)
                    .on_click(move |_, _, cx| {
                        let _ = coordinator.update(cx, |c, cx| c.open_welcome(cx));
                    }),
            );
        let open = self.licenses_open;
        let licenses = SettingRow::new("about-licenses", "Licenses")
            .action(
                Button::new("about-licenses-toggle", if open { "Hide" } else { "View" })
                    .variant(ButtonVariant::Ghost)
                    .size(crate::ui::primitives::button::ButtonSize::Md)
                    .name(if open {
                        "Hide licenses"
                    } else {
                        "View licenses"
                    })
                    .toggled(open)
                    .on_click(move |_, _, cx| {
                        let _ = licenses.update(cx, |this, cx| {
                            this.licenses_open = !this.licenses_open;
                            cx.notify();
                        });
                    }),
            )
            .when(open, |row| {
                row.below(
                    div()
                        .px(s::S16)
                        .pb(s::S12)
                        .flex()
                        .flex_col()
                        .gap(s::S4)
                        .children(LICENSES.map(|(name, license)| {
                            div()
                                .flex()
                                .gap(s::S8)
                                .child(div().text_color(p.ink_1).child(name))
                                .child(div().text_color(p.ink_3).child(license))
                        })),
                )
            });
        body.child(hero)
            .child(rows::list(
                "about-list",
                "About",
                [setup.into_any_element(), licenses.into_any_element()],
                &p,
            ))
            .child(div().mt(s::S16).child(tmdb_line(&p)))
    }
}

/// The one-line TMDB notice required by TMDB's terms, with its logo.
fn tmdb_line(p: &theme::Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(s::S12)
        .child(
            img("kinema/tmdb-logo.svg")
                .flex_none()
                .w(theme::layout::settings::TMDB_LOGO_WIDTH)
                .h(theme::layout::settings::TMDB_LOGO_HEIGHT)
                .object_fit(ObjectFit::Contain),
        )
        .child(rows::Stepped(
            TextRole::BodySm,
            div()
                .text_color(p.ink_3)
                .child("Uses the TMDB API but is not endorsed or certified by TMDB."),
        ))
}

/// The TMDB logo and notice required by TMDB's terms (the welcome sheet).
pub(super) fn tmdb_attribution(p: theme::Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(s::S8)
        .child(
            img("kinema/tmdb-logo.svg")
                .w(s::S48 * 3.)
                .h(s::S32)
                .object_fit(ObjectFit::Contain),
        )
        .child(text(
            "This product uses the TMDB API but is not endorsed or certified by TMDB.",
            p.ink_2,
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_line_names_the_version_and_os() {
        let line = super::version_line();
        assert!(line.starts_with(concat!("Kinema ", env!("CARGO_PKG_VERSION"), " · ")));
        assert_eq!(super::os_name("macos"), "macOS");
        assert_eq!(super::os_name("plan9"), "plan9");
    }
}
