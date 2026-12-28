//! Separate, lease-owned Cinema player. libmpv initialization and destruction
//! (including worker joins) never run on GPUI's foreground executor.
use crate::ui::motion::{AnimateExt, transition::POPUP_IN};
use crate::ui::theme::layout::player;
use crate::ui::theme::layout::player::{
    DOCK_BOTTOM_INSET, DOCK_ESTIMATE, DOCK_FADE, DOCK_SIDE_INSET, HELP_COLUMN, TOP_BAR_HEIGHT,
    TOP_FADE, VOLUME_PANEL_EXTRA, VOLUME_THUMB, VOLUME_TRACK,
};
use crate::ui::theme::motion::timing;
use crate::ui::theme::opacity;
use crate::ui::theme::transparent;
use std::{
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::controllers::playback_progress;
use crate::{
    desktop_integration::{
        Playback as DesktopPlayback, PlayerSnapshot, PlayerTarget, Transport, normalized_volume,
    },
    player::PlayerChoice,
};
use gpui::{prelude::*, *};
use kinema_core::media::PlaybackTitle;
#[cfg(feature = "ui-probe")]
use kinema_core::media::playback_title;
use kinema_core::sources::PlaybackTarget;
use kinema_mpv::{Config, PlaybackFailure, PlaybackState, Player, TrackKind};
use playback_progress::PlaybackIntent;
use playback_progress::{Phase as ProgressPhase, Progress, duration_mismatch};
pub(crate) use playback_progress::{PlaybackLaunch, PlayerCheckpoint};

mod chrome;
mod continuity;
mod controls;
mod diagnostics;
mod dock;
mod handoff;
mod help;
#[cfg(all(test, feature = "ui-probe-test"))]
mod input_tests;
mod overlays;
#[cfg(feature = "ui-probe")]
mod probe;
mod registry;
mod responsive;
mod search;
pub(crate) use search::set_hash_window_source;
mod search_model;
mod startup;
mod subtitles;
mod swap;
#[cfg(all(test, feature = "ui-probe-test"))]
mod swap_tests;
#[cfg(test)]
mod tests;
mod volume;
mod window;

use continuity::UpNext;
pub(crate) use continuity::{NeighbourDirection, NeighbourRequests, NeighbourState, Neighbours};
use diagnostics::*;
#[cfg(feature = "ui-probe")]
#[allow(unused_imports)]
use probe::*;
#[cfg(feature = "ui-probe")]
pub use probe::{LabDisplay, SubtitleScene, run_probe, run_probe_mode, run_subtitle_probe};
pub(crate) use registry::leave_active_fullscreen;
#[cfg(all(test, feature = "ui-probe-test"))]
pub(crate) use registry::open_fixture;
use registry::*;
pub(crate) use registry::{
    SessionContext, authorize_progress, checkpoint_all, close_session, desktop_snapshots,
    dispatch_transport, final_checkpoint, handoff_finished, invalidate_progress, neighbour_failed,
    neighbour_note, open, progress_notice, set_neighbours, show_player, take_focus_events,
};
use startup::*;
use subtitles::{SubtitleNotice, SubtitlePending, has_subtitle_name};
use swap::{PendingCarry, WindowSwap};
pub(crate) use swap::{SwapSubject, load_source, rekey_window, set_subject};

#[cfg(feature = "gpu-surface")]
use kinema_mpv::ResolutionPolicy;

use crate::controllers::coordinator::AppCoordinator;
use crate::{
    ui::primitives::button::{Button, ButtonVariant},
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::menu::{Menu, MenuItem},
    ui::theme::typography::{self, TextRole, TypeExt, Weight},
    ui::theme::{Palette, metrics, radius, size, space as s},
};
use controls::{
    PointerHide, PointerScene, Scrub, VOLUME_STEP, buffering_spinner_shown, chapter_index,
    chapter_label, chapter_ticks, displayed_position, displayed_volume, format_clock,
    format_remaining, pointer_hidden, ratio_in_span, scrub_settled, speed_label, step_volume,
    subtitle_position, track_labels, volume_at, volume_fraction, volume_rail_height,
    volume_settled,
};

#[cfg(feature = "gpu-surface")]
type VideoSurfaceFrame = GpuSurfaceFrame;

fn title_for_width(title: &PlaybackTitle, full_width: Pixels, available: Pixels) -> &str {
    if full_width <= available {
        &title.full
    } else {
        &title.compact
    }
}

fn embedded_help() -> &'static str {
    if cfg!(feature = "gpu-surface") {
        "Embedded GPU playback unavailable. No CPU fallback or device-loss recovery. Close and reopen the window, or restart Kinema; you can also choose another player in Settings → Playback. Required SDR GPU interop capabilities may be missing. HDR deferred; Windows/macOS runtime qualification pending."
    } else {
        "Embedded GPU backend not compiled. Rebuild with gpu-surface enabled, or choose external MPV, VLC, or a custom player in Settings → Playback."
    }
}

use crate::player_shortcuts::{self as shortcuts, ShortcutId as Sid, *};

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(shortcuts::key_bindings());
}

// Focus/tab order follows the visual order of the dock.
const CLOSE: usize = 0;
const TIMELINE: usize = 1;
const PLAY: usize = 2;
const PREVIOUS_EPISODE: usize = 3;
const BACK: usize = 4;
const FORWARD: usize = 5;
const NEXT_EPISODE: usize = 6;
const CHAPTERS: usize = 7;
const SUBTITLES: usize = 8;
const AUDIO: usize = 9;
const SPEED: usize = 10;
const FULLSCREEN: usize = 11;
/// The dock's overflow menu; drawn only when something folds into it.
const MORE: usize = 12;
const MUTE: usize = 13;
const VOLUME: usize = 14;
const HELP: usize = 15;
// The Up next card follows the dock; it has no dock slot.
const UP_NEXT_PLAY: usize = 16;
const UP_NEXT_CANCEL: usize = 17;
const CONTROL_COUNT: usize = 18;
const VOLUME_LEVELS: [f64; 7] = [0., 25., 50., 75., 100., 125., 150.];
const SPEEDS: [f64; 7] = [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuKind {
    Chapters,
    Subtitles,
    Audio,
    Speed,
    /// What did not fit in the dock row.
    More,
}
type MenuRun = Rc<dyn Fn(&mut PlayerWindow, &mut Context<PlayerWindow>)>;
struct OpenMenu {
    kind: MenuKind,
    menu: Entity<Menu>,
    _dismissed: Subscription,
}

pub struct PlayerWindow {
    title: PlaybackTitle,
    progress: Option<Progress>,
    progress_owner: Option<Entity<AppCoordinator>>,
    /// Catalog identity of this session for online subtitle search; memory only.
    /// `None` for local files, never inferred from file names.
    subtitle_target: Option<PlaybackTarget>,
    lease: Option<(String, u64)>,
    /// Where "play the next/previous episode" goes; the coordinator in production.
    neighbour_requests: Option<Rc<dyn NeighbourRequests>>,
    /// What the dock offers per direction, as the coordinator last said.
    neighbours: Neighbours,
    /// Dock notice for a neighbour request that failed; `None` direction means
    /// a swap that did not complete.
    neighbour_notice: Option<(Option<NeighbourDirection>, Instant)>,
    /// A reason or transition shown in the dock status instead of the generic
    /// failure wording ("Same pack", "No streams found for this episode"); the
    /// flag is whether it is a warning. Expires with `neighbour_notice`.
    neighbour_note: Option<(String, bool)>,
    /// The **Up next** countdown, owned by this window.
    up_next: Option<UpNext>,
    /// Set once the user cancelled or the countdown ran; reset when the file is
    /// no longer at its end.
    up_next_dismissed: bool,
    /// The file was at its end on the last observation; leaving it re-arms the card.
    up_next_saw_end: bool,
    /// Media in flight after a source swap, until it is ready or has failed.
    swap: Option<WindowSwap>,
    /// Audio and subtitle choices to restore on the new file.
    carry: Option<PendingCarry>,
    /// A failed swap's media lifecycle: its error must not close the window
    /// while the coordinator rolls back.
    rollback_after: Option<u64>,
    #[cfg(all(test, feature = "ui-probe-test"))]
    fixture_backend: Option<swap::FixtureBackend>,
    #[cfg(any(feature = "gpu-surface", feature = "ui-probe"))]
    frames_presented: u64,
    diagnostics: Option<PlayerPerformance>,
    cadence: Option<CadenceMeter>,
    cadence_text: Option<String>,
    /// Wakes the sample loop as soon as the backend publishes a frame (see
    /// `window::sample_due`); capacity one, so a burst coalesces into one sample.
    frame_wake: smol::channel::Sender<()>,
    player: Option<BackgroundPlayer>,
    state: PlaybackState,
    error: Option<String>,
    failure_reason: Option<PlaybackFailure>,
    failure_phase: Option<FailurePhase>,
    failure_reported: bool,
    /// **Open in external player** after an HDR failure; while offered, the
    /// failed window keeps its lease so the external player can share it.
    handoff: kinema_core::external_handoff::Handoff,
    control_notice: bool,
    source_url: Option<String>,
    mode: PlayerChoice,
    // Static offline artwork only, never populated from a backend frame.
    #[cfg(feature = "ui-probe")]
    fixture_image: Option<Arc<RenderImage>>,
    /// Lab only: hold the subtitle notice and drop hint for capture.
    #[cfg(feature = "ui-probe")]
    fixture_subtitles: bool,
    /// Lab only: draw the controls as if a backend were attached, so the
    /// enabled dock can be captured. Commands still report "unavailable".
    #[cfg(feature = "ui-probe")]
    fixture_controls: bool,
    #[cfg(feature = "gpu-surface")]
    gpu_frame: Option<Arc<VideoSurfaceFrame>>,
    last_activity: Instant,
    dock_hover: bool,
    chrome_was_visible: bool,
    redraw: RedrawPacer,
    /// Edge trigger for hiding the pointer over idle video.
    pointer_hide: PointerHide,
    surface_focus: FocusHandle,
    controls: Vec<FocusHandle>,
    scrub: Option<Scrub>,
    hover_ratio: Option<f32>,
    timeline_bounds: Bounds<Pixels>,
    volume_bounds: Bounds<Pixels>,
    volume_dragging: bool,
    volume_requested: Option<(f64, Instant)>,
    menu: Option<OpenMenu>,
    help_focus: Option<FocusHandle>,
    help_dismiss_focus: FocusHandle,
    help_previous: Option<FocusHandle>,
    shortcut_held: bool,
    _shortcut_keystrokes: Subscription,
    seek_requested: Option<(f64, Instant)>,
    speed_requested: Option<(f64, Instant)>,
    delay_requested: Option<(f64, Instant)>,
    dock_height: Pixels,
    /// In-memory download observations of the leased remote session.
    transfer: TransferRate,
    last_transfer_poll: Option<Instant>,
    /// Last `sub-pos` sent for this load; None = unknown, resend on next sync.
    subtitle_position: Option<u8>,
    /// Files dragged over the window: Some(true) when any looks like a subtitle.
    drop_hover: Option<bool>,
    subtitle_chooser: Option<Task<()>>,
    /// When the current cache stall began; the spinner shows only after
    /// [`timing::BUFFERING_SPINNER_DELAY`], so short stalls stay quiet.
    buffering_since: Option<Instant>,
    /// Redraws once the spinner delay has passed; dropped when the stall ends.
    buffering_reveal: Option<Task<()>>,
    subtitle_admission: Task<()>,
    subtitle_pending: Option<SubtitlePending>,
    subtitle_notice: Option<(SubtitleNotice, Instant)>,
    /// Online subtitle state that outlives the sheet (session, allowance, tracks).
    online: search::OnlineSubtitles,
    /// The search sheet over the video, while open.
    search: Option<search::SearchSheet>,
    startup_cancel: Arc<std::sync::atomic::AtomicBool>,
    _initialize: Task<()>,
    _updates: Task<()>,
}
impl Drop for PlayerWindow {
    fn drop(&mut self) {
        self.startup_cancel
            .store(true, std::sync::atomic::Ordering::Release);
        #[cfg(feature = "gpu-surface")]
        {
            self.gpu_frame.take();
        }
        self.player.take();
    }
}

#[cfg(test)]
fn progress(position: f64, duration: Option<f64>) -> Option<f64> {
    duration.filter(|d| d.is_finite() && *d > 0.).map(|d| {
        if position.is_finite() {
            (position / d).clamp(0., 1.)
        } else {
            0.
        }
    })
}
/// Decides when a sample redraws the window. Playback state (position, cache)
/// changes on nearly every tick; redrawing for it between video frames made
/// the window present about twice per frame, and on Wayland such an extra
/// present can hold the next video frame's draw back by a refresh or more
/// (visible judder). While frames flow, state changes therefore ride on the
/// next frame's redraw, at most one frame later. Once frames stop (pause, end,
/// stall), a pending change redraws after `timing::STATE_REDRAW_DEFER`, so the
/// view never stays stale. Chrome visibility changes redraw at once.
#[derive(Default)]
struct RedrawPacer {
    last_frame: Option<Instant>,
    pending: bool,
}
impl RedrawPacer {
    fn observe(
        &mut self,
        now: Instant,
        state_changed: bool,
        frame_received: bool,
        chrome_toggled: bool,
    ) -> bool {
        if frame_received {
            self.last_frame = Some(now);
        }
        self.pending |= state_changed;
        let flowing = self
            .last_frame
            .is_some_and(|at| now.saturating_duration_since(at) < timing::STATE_REDRAW_DEFER);
        let redraw = frame_received || chrome_toggled || (self.pending && !flowing);
        if redraw {
            self.pending = false;
        }
        redraw
    }
}
#[derive(Clone, Copy)]
struct Availability {
    previous_episode: NeighbourState,
    next_episode: NeighbourState,
    /// The **Up next** card is showing, so its buttons join the focus order.
    up_next: bool,
    backend: bool,
    seekable: bool,
    chapters: bool,
    subtitles: bool,
    audio: bool,
    /// Metadata was parsed successfully (an empty list is then a known empty).
    chapters_known: bool,
    tracks_known: bool,
}
fn control_enabled(index: usize, a: Availability) -> bool {
    match index {
        CLOSE | FULLSCREEN | HELP | MORE => true,
        TIMELINE | BACK | FORWARD => a.backend && a.seekable,
        // Hidden controls are not drawn at all; a disabled one is drawn, explained
        // and skipped by Tab; a busy one stays enabled but blocks input itself.
        PREVIOUS_EPISODE => a.backend && neighbour_active(a.previous_episode),
        NEXT_EPISODE => a.backend && neighbour_active(a.next_episode),
        UP_NEXT_PLAY | UP_NEXT_CANCEL => a.up_next,
        CHAPTERS => a.backend && a.seekable && a.chapters,
        // Open with no tracks too: the menu also adds external files.
        SUBTITLES => a.backend && (a.subtitles || a.tracks_known),
        AUDIO => a.backend && a.audio,
        _ => a.backend,
    }
}
/// Why a control is unavailable, so a disabled button is never unexplained.
fn disabled_reason(index: usize, a: Availability) -> Option<&'static str> {
    if control_enabled(index, a) {
        return None;
    }
    Some(match index {
        _ if !a.backend => "Player is not ready",
        TIMELINE | BACK | FORWARD => "Seeking unavailable for this media",
        PREVIOUS_EPISODE => "No previous episode",
        NEXT_EPISODE => "No next episode",
        CHAPTERS if !a.seekable => "Seeking unavailable for this media",
        CHAPTERS if !a.chapters_known => "Chapter information unavailable",
        CHAPTERS => "No chapters in this media",
        SUBTITLES => "Subtitle tracks unavailable",
        AUDIO if !a.tracks_known => "Audio tracks unavailable",
        AUDIO => "No audio tracks in this media",
        _ => "Unavailable",
    })
}
/// Drawn unless hidden. A disabled one still explains itself.
fn neighbour_visible(state: NeighbourState) -> bool {
    state != NeighbourState::Hidden
}
/// Enabled or busy: in the focus order.
fn neighbour_active(state: NeighbourState) -> bool {
    matches!(state, NeighbourState::Enabled | NeighbourState::Busy)
}
fn terminal_failure(startup_error: bool, state: &PlaybackState) -> bool {
    startup_error
        || state.stopped
        || state.fatal_error.is_some()
        || (state.media_stopped && state.error.is_some())
}
fn replay_needed(state: &PlaybackState) -> bool {
    state.ended && !terminal_failure(false, state)
}
fn controls_visible(
    paused: bool,
    loading: bool,
    error: bool,
    interacting: bool,
    idle: Duration,
) -> bool {
    paused || loading || error || interacting || idle < timing::CHROME_IDLE
}
