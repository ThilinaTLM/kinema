//! Playback section.
use super::*;
use crate::player::{Discovered, ExternalPlayer, PlayerDiscovery, PlayerError};
use std::path::PathBuf;

/// The latest external player discovery for this window. Scans run on the
/// background executor; a result is applied only if its generation is current.
#[derive(Debug, Default)]
pub(super) struct PlayerScan {
    generation: u64,
    scanning: bool,
    result: Option<PlayerDiscovery>,
}
impl PlayerScan {
    /// Starts a scan and returns its generation; older scans become stale.
    pub(super) fn begin(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.scanning = true;
        self.generation
    }
    /// Applies a result if it belongs to the latest scan.
    pub(super) fn finish(&mut self, generation: u64, result: PlayerDiscovery) -> bool {
        if generation != self.generation {
            return false;
        }
        self.scanning = false;
        self.result = Some(result);
        true
    }
    pub(super) fn scanning(&self) -> bool {
        self.scanning
    }
    fn found(&self, player: ExternalPlayer) -> Option<&Discovered> {
        self.result.as_ref().and_then(|result| result.get(player))
    }
}

/// What Settings shows for one player: the absolute path or why there is none.
pub(super) fn discovery_line(scan: &PlayerScan, player: ExternalPlayer) -> String {
    match (scan.found(player), &scan.result, scan.scanning) {
        (Some(found), _, _) => found.path.to_string_lossy().into_owned(),
        (None, None, true) => "Searching…".into(),
        (None, None, false) => "Not scanned".into(),
        (None, Some(_), _) => "Not found".into(),
    }
}

/// How the current choice uses a found executable, if at all.
pub(super) fn discovery_note(
    choice: &PlayerChoice,
    player: ExternalPlayer,
    found: Option<&Discovered>,
) -> Option<String> {
    let found = found?;
    let source = found.source.label();
    Some(match choice {
        PlayerChoice::Custom(path) if *path == found.path => {
            format!("Found in {source} · pinned as the custom player")
        }
        choice if *choice == player.choice() => {
            format!("Found in {source} · used by External {}", player.label())
        }
        _ => format!("Found in {source}"),
    })
}

/// A typed custom path; validation follows the custom-player rules.
pub(super) fn custom_choice(text: &str) -> Result<PlayerChoice, PlayerError> {
    let trimmed = text.trim();
    let choice = PlayerChoice::Custom(PathBuf::from(trimmed));
    if trimmed.is_empty() {
        return Err(PlayerError::InvalidExecutable);
    }
    crate::player::validate_choice(&choice)?;
    Ok(choice)
}
impl SettingsWindow {
    /// Re-runs discovery off the UI thread. Called when Settings opens and from
    /// Rescan; never from render. Dropping the task cancels a superseded scan.
    pub(super) fn rescan_players(&mut self, cx: &mut Context<Self>) {
        if self.fixture {
            return;
        }
        let generation = self.players.begin();
        self.player_scan_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async { crate::player::discover_all() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.players.finish(generation, result) {
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn apply_custom_player(&mut self, cx: &mut Context<Self>) {
        match custom_choice(self.custom_player.read(cx).text()) {
            Ok(choice) => self.apply_player(choice, cx),
            Err(error) => {
                self.show_error("Player", error.to_string());
                cx.notify();
            }
        }
    }

    fn use_found_player(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let text = path.to_string_lossy().into_owned();
        self.custom_player
            .update(cx, |input, cx| input.set_text(text, cx));
        self.apply_player(PlayerChoice::Custom(path), cx);
    }

    pub(super) fn playback(
        &self,
        mut body: Div,
        p: theme::Palette,
        weak: WeakEntity<Self>,
        cx: &Context<Self>,
    ) -> Div {
        body = body.child(self.player_row(weak.clone())).child(text(
            "Player changes apply to new sessions; replay keeps its original player.",
            p.subtle_foreground,
        ));
        if matches!(self.settings.player, PlayerChoice::Custom(_)) {
            body = body.child(text(
                "Using the custom player path below. Select a player above to replace it.",
                p.muted_foreground,
            ));
        }
        body = body.child(text(
            player_preview(&self.settings.player),
            p.muted_foreground,
        ));
        if self.settings.player == PlayerChoice::Embedded {
            body = body.child(self.libmpv_status(p, weak.clone()));
        }
        body.child(self.external_players(p, weak))
            .child(self.subtitle_languages_block(p, cx))
    }

    fn external_players(&self, p: theme::Palette, weak: WeakEntity<Self>) -> AnyElement {
        let scanning = self.players.scanning();
        let rescan = weak.clone();
        let mut block = div().flex().flex_col().gap(s::S12).child(
            div()
                .flex()
                .items_center()
                .gap(s::S16)
                .child(
                    div()
                        .flex_1()
                        .weight(Weight::Semibold)
                        .child("External players"),
                )
                .child(
                    Button::new("settings-player-rescan", "Rescan")
                        .busy(scanning)
                        .disabled(scanning)
                        .on_click(move |_, _, cx| {
                            let _ = rescan.update(cx, |this, cx| this.rescan_players(cx));
                        }),
                ),
        );
        for player in ExternalPlayer::ALL {
            let found = self.players.found(player).cloned();
            let pinned = matches!(
                (&self.settings.player, &found),
                (PlayerChoice::Custom(path), Some(found)) if *path == found.path
            );
            let mut detail = div().flex().flex_col().gap(s::S2).child(
                div()
                    .text(TextSize::Sm)
                    .text_color(if found.is_some() {
                        p.foreground
                    } else {
                        p.muted_foreground
                    })
                    .child(discovery_line(&self.players, player)),
            );
            if let Some(note) = discovery_note(&self.settings.player, player, found.as_ref()) {
                detail = detail.child(
                    div()
                        .text(TextSize::Sm)
                        .text_color(p.subtle_foreground)
                        .child(note),
                );
            }
            let weak = weak.clone();
            let path = found.as_ref().map(|found| found.path.clone());
            block = block.child(
                div()
                    .flex()
                    .items_center()
                    .gap(s::S16)
                    .child(row(player.label(), detail))
                    .child(
                        Button::new(("settings-player-use", player as usize), "Use this path")
                            .disabled(path.is_none() || pinned)
                            .on_click(move |_, _, cx| {
                                if let Some(path) = path.clone() {
                                    let _ =
                                        weak.update(cx, |this, cx| this.use_found_player(path, cx));
                                }
                            }),
                    ),
            );
        }
        block
            .child(row("Custom path", self.custom_player.clone()))
            .child(text(
                "External MPV and VLC look up their executable again at each launch (PATH, then \
                 the Windows App Paths registry, then standard install locations). Use this \
                 path pins the found executable as the custom player. Custom paths must be \
                 absolute; nothing is run until playback starts.",
                p.subtle_foreground,
            ))
            .into_any_element()
    }
    pub(super) fn player_row(&self, weak: WeakEntity<Self>) -> AnyElement {
        row(
            "Player",
            Segmented::new(
                "settings-player",
                [
                    (PlayerChoice::Embedded, "Embedded MPV".into()),
                    (PlayerChoice::Mpv, "External MPV".into()),
                    (PlayerChoice::Vlc, "External VLC".into()),
                ],
                self.settings.player.clone(),
            )
            .on_change(move |value, _, cx| {
                let _ = weak.update(cx, |this, cx| this.apply_player(value.clone(), cx));
            }),
        )
    }
    /// Whether libmpv loads, and what is missing when it does not, with **Check again**.
    pub(super) fn libmpv_status(&self, p: theme::Palette, weak: WeakEntity<Self>) -> AnyElement {
        let (message, ink) = match &self.environment.libmpv {
            Check::Checking => (libmpv_label(None), p.muted_foreground),
            Check::Done(Ok(())) => (libmpv_label(Some(Ok(()))), p.success),
            Check::Done(Err(failure)) => (libmpv_label(Some(Err(*failure))), p.destructive),
        };
        div()
            .flex()
            .items_start()
            .gap(s::S12)
            .child(div().flex_1().min_w_0().child(text(message, ink)))
            .child(
                Button::new("libmpv-recheck", "Check again")
                    .disabled(self.environment.libmpv == Check::Checking)
                    .on_click(move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| this.check_environment(cx));
                    }),
            )
            .into_any_element()
    }
}

/// Plain-language libmpv result; `None` while the check runs.
pub(super) fn libmpv_label(result: Option<Result<(), kinema_mpv::PlaybackFailure>>) -> String {
    let names = kinema_mpv::LIBRARY_NAMES.join(" or ");
    match result {
        None => "Checking for libmpv…".into(),
        Some(Ok(())) => "libmpv found. Embedded playback can start.".into(),
        Some(Err(kinema_mpv::PlaybackFailure::LibmpvIncompatible)) => format!(
            "libmpv was found but is too old or incomplete: Kinema needs libmpv client API 2 \
             ({names}). Install a current mpv/libmpv, or choose External MPV or VLC."
        ),
        Some(Err(_)) => format!(
            "libmpv is missing: Kinema could not load {names}. Install libmpv (it ships with \
             mpv, or as the libmpv package), or set MPV_LIBRARY_PATH to the library file. \
             External MPV or VLC do not need it."
        ),
    }
}

pub(super) fn player_preview(player: &PlayerChoice) -> String {
    let executable = match player {
        PlayerChoice::Embedded => return if cfg!(feature = "gpu-surface") { "GPU playback in a managed Kinema window. Requires SDR GPU interop; no CPU fallback. Windows/macOS runtime qualification pending." } else { "Embedded GPU backend not compiled. Enable gpu-surface, or choose external MPV, VLC, or a custom player." }.into(),
        PlayerChoice::Mpv => "mpv".into(),
        PlayerChoice::Vlc => "vlc".into(),
        PlayerChoice::Custom(path) => path.to_string_lossy(),
    };
    format!("[{executable:?}, \"--\", \"http://127.0.0.1:<port>/<local-media>\"]")
}
