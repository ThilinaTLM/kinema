//! Playback section: the player cards (Kinema, mpv, VLC, Other) and the
//! subtitle language list (`subtitles.rs`).
use super::rows::{self, OptionCard, Status};
use super::*;
use crate::player::{Discovered, ExternalPlayer, PlayerDiscovery, PlayerError};
use std::path::Path;

/// Shown when a picked or typed player path is not a usable program.
pub(super) const UNUSABLE_PLAYER: &str =
    "That file can't be used as a player. Choose the player program itself.";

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

/// An external player card's status: found, not found, or still looking
/// (a rescan keeps the previous result until the new one lands).
pub(super) fn discovery_status(scan: &PlayerScan, player: ExternalPlayer) -> Status {
    match (scan.found(player), &scan.result) {
        (Some(_), _) => Status::new(Tone::Ok, "Found"),
        (None, Some(_)) => Status::new(Tone::Off, "Not found"),
        (None, None) if scan.scanning => Status::new(Tone::Busy, "Looking…"),
        (None, None) => Status::new(Tone::Off, "Not checked"),
    }
}

/// The Kinema (embedded) card's status and the line its tooltip adds.
pub(super) fn embedded_status(
    compiled: bool,
    libmpv: &Check<Result<(), kinema_mpv::PlaybackFailure>>,
) -> (Status, Option<String>) {
    if !compiled {
        return (
            Status::new(Tone::Off, "Unavailable"),
            Some("This build of Kinema has no built-in player.".into()),
        );
    }
    match libmpv {
        Check::Checking => (Status::new(Tone::Busy, "Checking"), None),
        Check::Done(Ok(())) => (Status::new(Tone::Ok, "Ready"), None),
        Check::Done(Err(failure)) => (
            Status::new(Tone::Error, "Needs libmpv"),
            Some(libmpv_label(Some(Err(*failure)))),
        ),
    }
}

/// A path from the "Other" file picker. On macOS the picker returns an app
/// bundle (`VLC.app`); the program inside it (`Contents/MacOS/VLC`) is what
/// gets launched. Pure: no filesystem access.
pub(super) fn picked_player(path: &Path, macos: bool) -> Result<PlayerChoice, PlayerError> {
    let bundle = macos
        && path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"));
    let path = match path.file_stem() {
        Some(stem) if bundle => path.join("Contents").join("MacOS").join(stem),
        _ => path.to_path_buf(),
    };
    let choice = PlayerChoice::Custom(path);
    crate::player::validate_choice(&choice)?;
    Ok(choice)
}

const KINEMA_TIP: &str = "Plays inside Kinema, with Resume, subtitle search and Up next.";
const OTHER_TIP: &str = "Pick any player program. Kinema opens the stream with it.";

impl SettingsWindow {
    /// Re-runs discovery off the UI thread. Called when Settings opens and from
    /// the look-again button; never from render. Dropping the task cancels a
    /// superseded scan.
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

    /// "Other": a native file picker; the chosen program becomes the custom player.
    pub(super) fn pick_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!("UI player file chooser requested");
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose player".into()),
        });
        self.player_prompt = Some(cx.spawn_in(window, async move |this, cx| {
            let answer = receiver.await;
            let _ = this.update(cx, |this, cx| {
                this.player_prompt = None;
                match answer {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.use_picked_player(&path, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        tracing::warn!(
                            category = "file_chooser",
                            "The player file chooser could not be opened"
                        );
                        this.show_error("Player", "The file chooser could not be opened.".into());
                        cx.notify();
                    }
                }
            });
        }));
    }

    pub(super) fn use_picked_player(&mut self, path: &Path, cx: &mut Context<Self>) {
        match picked_player(path, cfg!(target_os = "macos")) {
            Ok(choice) => self.apply_player(choice, cx),
            Err(_) => {
                self.show_error("Player", UNUSABLE_PLAYER.into());
                cx.notify();
            }
        }
    }

    pub(super) fn playback(
        &self,
        body: Div,
        p: theme::Palette,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let scanning = self.players.scanning() || self.environment.libmpv == Check::Checking;
        let weak = cx.entity().downgrade();
        let look_again = Button::icon_button(
            "settings-player-rescan",
            IconName::Refresh,
            "Look for players again",
        )
        .busy(scanning)
        .on_click(move |_, _, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.rescan_players(cx);
                this.check_environment(cx);
            });
        });
        body.child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .child(rows::group_label("Player", true, &p))
                .child(div().mb(s::S2).child(look_again)),
        )
        .child(self.player_cards(compact, cx))
        .child(rows::group_label("Subtitle languages", false, &p))
        .child(self.subtitle_languages_block(p, cx))
    }

    fn player_cards(&self, compact: bool, cx: &Context<Self>) -> AnyElement {
        let player = &self.settings.player;
        let (kinema, kinema_note) =
            embedded_status(cfg!(feature = "gpu-surface"), &self.environment.libmpv);
        let kinema_tip = match kinema_note {
            Some(note) => format!("{KINEMA_TIP}\n{note}"),
            None => KINEMA_TIP.into(),
        };
        let choose = |choice: PlayerChoice| {
            let weak = cx.entity().downgrade();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| this.apply_player(choice.clone(), cx));
            }
        };
        let mut cards = vec![
            OptionCard::new("settings-player-kinema", "Kinema")
                .selected(*player == PlayerChoice::Embedded)
                .disabled(!cfg!(feature = "gpu-surface") && *player != PlayerChoice::Embedded)
                .status(kinema)
                .tip(kinema_tip)
                .on_click(choose(PlayerChoice::Embedded))
                .into_any_element(),
        ];
        for external in ExternalPlayer::ALL {
            let (title, tip, missing_tip) = match external {
                ExternalPlayer::Mpv => (
                    "mpv",
                    "Opens in its own window with your mpv settings.",
                    "Install mpv, or pick its program with Other.",
                ),
                ExternalPlayer::Vlc => (
                    "VLC",
                    "Opens in its own window with your VLC settings.",
                    "Install VLC, or pick its program with Other.",
                ),
            };
            let status = discovery_status(&self.players, external);
            let found = self.players.found(external);
            let selected = *player == external.choice();
            let tip = match found {
                Some(found) => format!("{tip}\n{}", found.path.display()),
                None => missing_tip.into(),
            };
            cards.push(
                OptionCard::new(("settings-player", external as usize), title)
                    .selected(selected)
                    .disabled(status.text == "Not found" && !selected)
                    .status(status)
                    .tip(tip)
                    .on_click(choose(external.choice()))
                    .into_any_element(),
            );
        }
        let custom = match player {
            PlayerChoice::Custom(path) => Some(path),
            _ => None,
        };
        let weak = cx.entity().downgrade();
        cards.push(
            OptionCard::new("settings-player-other", "Other")
                .selected(custom.is_some())
                .status(match custom {
                    Some(path) => Status::new(
                        Tone::Ok,
                        path.file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "Chosen".into()),
                    ),
                    None => Status::new(Tone::Off, "Choose…"),
                })
                .tip(match custom {
                    Some(path) => format!("{OTHER_TIP}\n{}", path.display()),
                    None => OTHER_TIP.into(),
                })
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| this.pick_player(window, cx));
                })
                .into_any_element(),
        );
        div()
            .id("settings-players")
            .role(Role::RadioGroup)
            .aria_label("Player")
            .grid()
            .grid_cols(if compact { 2 } else { 4 })
            .gap(s::S8)
            .children(cards)
            .into_any_element()
    }

    // The welcome sheet's Playback step reuses these.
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
            Check::Checking => (libmpv_label(None), p.ink_2),
            Check::Done(Ok(())) => (libmpv_label(Some(Ok(()))), p.ok),
            Check::Done(Err(failure)) => (libmpv_label(Some(Err(*failure))), p.err),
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
