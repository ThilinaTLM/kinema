//! General section.
use super::*;

impl SettingsWindow {
    pub(super) fn general(&self, mut body: Div, p: theme::Palette) -> Div {
        body = body.child(text("Startup collection: Movies · provider order", p.foreground)).child(text("Search stays within the selected kind (Movies or Series). Provider collections are not configurable in this scaffold.", p.muted_foreground));
        let coordinator = self.coordinator.downgrade();
        body.child(
            div()
                .flex()
                .flex_col()
                .gap(s::S8)
                .border_t(size::HAIRLINE)
                .border_color(p.border)
                .pt(s::S16)
                .child(
                    div().child(
                        Button::new("welcome-reopen", "Run setup again").on_click(
                            move |_, _, cx| {
                                let _ = coordinator.update(cx, |c, cx| c.open_welcome(cx));
                            },
                        ),
                    ),
                )
                .child(text(
                    "Shows the welcome steps for metadata, debrid, playback and storage in the main window.",
                    p.subtle_foreground,
                )),
        )
    }
}
