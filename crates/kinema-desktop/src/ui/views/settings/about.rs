//! About section.
use super::*;

impl SettingsWindow {
    pub(super) fn about(&self, mut body: Div, p: theme::Palette) -> Div {
        body = body.child(div().text(TextRole::Title).weight(Weight::Semibold).child(concat!("Kinema ", env!("CARGO_PKG_VERSION"))))
                    .child(text("Pre-1.0 scaffold — not the complete MVP. Provider, playback and OS support are not implied by this interface.", p.ink_2))
                    .child(text("Mona Sans — SIL Open Font License 1.1\nArchivo — SIL Open Font License 1.1\nJetBrains Mono — SIL Open Font License 1.1\nPhosphor Icons — MIT License\nGPUI — Apache License 2.0", p.ink_2))
                    .child(tmdb_attribution(p));
        body
    }
}

/// The TMDB logo and notice required by TMDB's terms (About and the welcome sheet).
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
