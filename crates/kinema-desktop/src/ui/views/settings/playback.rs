//! Playback section: the player cards (Kinema, mpv, VLC, Other) and the
//! player shortcuts (`keyboard.rs`).
use super::rows::{self, OptionCard, SettingRow, Status};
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

/// Windows and macOS releases ship libmpv, so there a missing library means a
/// damaged install. Installing mpv is the fix only where the system provides it.
const LIBMPV_SHIPPED: bool = cfg!(any(target_os = "windows", target_os = "macos"));

const KINEMA_TIP: &str = "Plays inside Kinema.";
const KINEMA_HINT: &str = "Kinema's player adds Resume, subtitle search and Up next.";
const EXTERNAL_HINT: &str = "Opens in its own window, with its own settings. Subtitle search and Up next need Kinema's player.";

/// Why the chosen player cannot start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlayerMissing {
    /// This build has no embedded player.
    NotBuilt,
    Libmpv(kinema_mpv::PlaybackFailure),
    /// The chosen external player is not installed.
    NotFound,
}
impl PlayerMissing {
    /// What is missing and what to do about it.
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::NotBuilt => {
                "This build of Kinema has no player of its own. Choose another player."
            }
            Self::Libmpv(kinema_mpv::PlaybackFailure::LibmpvIncompatible) => {
                "Kinema's player needs a newer mpv library (libmpv) than the one installed. \
                 Update mpv and check again, or play in another app."
            }
            Self::Libmpv(_) if LIBMPV_SHIPPED => {
                "Kinema's player needs its libmpv file, which comes with Kinema, and it \
                 couldn't be loaded. Download Kinema again, or play in another app."
            }
            Self::Libmpv(_) => {
                "Kinema's player needs mpv's library (libmpv), and it couldn't be loaded. \
                 Install mpv and check again, or play in another app."
            }
            Self::NotFound => {
                "The player you chose isn't installed. Install it and check again, or choose \
                 another."
            }
        }
    }
}
const OTHER_TIP: &str = "Pick any player program. Kinema opens the stream with it.";

impl SettingsView {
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
                .child(rows::group_label("Player", None, false, &p))
                .child(div().mb(s::S2).child(look_again)),
        )
        .child(self.player_cards(compact, cx))
        .child(self.player_hint(p, cx))
        .child(rows::group_label("Keyboard", None, false, &p))
        .child(rows::list(
            "playback-keyboard",
            "Keyboard",
            [self.shortcuts_row(compact, &p, cx)],
            &p,
        ))
    }

    fn shortcuts_row(&self, compact: bool, p: &theme::Palette, cx: &Context<Self>) -> AnyElement {
        let open = self.shortcuts_open;
        let weak = cx.entity().downgrade();
        SettingRow::new("playback-shortcuts", "Player shortcuts")
            .help(keyboard::INTRO)
            .action(
                Button::new(
                    "playback-shortcuts-toggle",
                    if open { "Hide" } else { "View" },
                )
                .variant(ButtonVariant::Ghost)
                .size(crate::ui::primitives::button::ButtonSize::Md)
                .name(if open {
                    "Hide player shortcuts"
                } else {
                    "View player shortcuts"
                })
                .toggled(open)
                .on_click(move |_, _, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.shortcuts_open = !this.shortcuts_open;
                        cx.notify();
                    });
                }),
            )
            .when(open, |row| row.below(keyboard::shortcuts(compact, p)))
            .into_any_element()
    }

    /// The line under the cards: what the chosen player does, or what it
    /// still needs.
    fn player_hint(&self, p: theme::Palette, cx: &Context<Self>) -> Div {
        let (message, ink): (SharedString, _) = match (&self.settings.player, self.player_missing())
        {
            (PlayerChoice::Embedded, Some(PlayerMissing::Libmpv(failure))) => {
                (libmpv_label(Some(Err(failure))).into(), p.err)
            }
            (_, Some(missing)) => (missing.message().into(), p.err),
            (PlayerChoice::Embedded, None) => (KINEMA_HINT.into(), p.ink_3),
            (_, None) => (EXTERNAL_HINT.into(), p.ink_3),
        };
        div()
            .mt(s::S8)
            .text_at(TextRole::BodySm, &theme::metrics(cx))
            .text_color(ink)
            .child(message)
    }

    /// The chosen player in a few words (the phone list).
    pub(super) fn player_name(&self) -> SharedString {
        match &self.settings.player {
            PlayerChoice::Embedded => "Kinema player".into(),
            PlayerChoice::Custom(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Other player".into())
                .into(),
            choice if *choice == ExternalPlayer::Mpv.choice() => "mpv".into(),
            _ => "VLC".into(),
        }
    }

    /// Why the chosen player cannot start; `None` when it can, or while the
    /// checks still run.
    pub(super) fn player_missing(&self) -> Option<PlayerMissing> {
        let choice = &self.settings.player;
        if *choice == PlayerChoice::Embedded {
            if !cfg!(feature = "gpu-surface") {
                return Some(PlayerMissing::NotBuilt);
            }
            return match &self.environment.libmpv {
                Check::Done(Err(failure)) => Some(PlayerMissing::Libmpv(*failure)),
                _ => None,
            };
        }
        let external = ExternalPlayer::ALL
            .into_iter()
            .find(|external| external.choice() == *choice)?;
        (self.players.result.is_some() && self.players.found(external).is_none())
            .then_some(PlayerMissing::NotFound)
    }
    /// The chosen player was checked and can start.
    pub(super) fn player_ready(&self) -> bool {
        let checked = match &self.settings.player {
            PlayerChoice::Embedded => self.environment.libmpv != Check::Checking,
            PlayerChoice::Custom(_) => true,
            _ => self.players.result.is_some(),
        };
        checked && self.player_missing().is_none()
    }

    pub(super) fn player_cards(&self, compact: bool, cx: &Context<Self>) -> AnyElement {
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
        Some(Err(_)) if LIBMPV_SHIPPED => format!(
            "libmpv is missing: Kinema could not load {names}. It comes with Kinema, so \
             download Kinema again and keep its files together, or set MPV_LIBRARY_PATH to \
             another copy. External MPV or VLC do not need it."
        ),
        Some(Err(_)) => format!(
            "libmpv is missing: Kinema could not load {names}. Install libmpv (it ships with \
             mpv, or as the libmpv package), or set MPV_LIBRARY_PATH to the library file. \
             External MPV or VLC do not need it."
        ),
    }
}
