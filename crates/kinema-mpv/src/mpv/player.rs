use super::{
    diagnostics::{Diagnostics, Evidence, FailureDetails, Lifecycle, NativeMessage},
    ffi::{EndFile, LogMessage, Property},
    library::{Client, Loaded},
    metadata,
    render::{self, Pipeline},
    software::Frame,
};
use crate::{
    Error, HardwareDecoding, PlaybackFailure, PlaybackState, RenderBackend, RenderDiagnostics,
    ResolutionPolicy, Result,
};
use std::{
    ffi::{CStr, CString, c_int},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

/// Upper bound for `volume`; mpv amplifies (softvol) above 100.
pub const MAX_VOLUME: f64 = 150.0;
/// Most external subtitle files accepted by one `Player::add_subtitles` call.
pub const MAX_SUBTITLE_FILES: usize = 8;
/// Longest accepted subtitle track title, in bytes.
pub const MAX_SUBTITLE_TITLE_BYTES: usize = 256;
/// Longest accepted subtitle language tag, in bytes.
pub const MAX_SUBTITLE_LANG_BYTES: usize = 16;

/// One external subtitle file for `Player::add_subtitles`. `title` and `lang`
/// become mpv's `sub-add` title and language arguments (mpv otherwise titles
/// the track with the file name and detects language from a trailing tag).
/// `lang` requires `title` because mpv takes them positionally.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubtitleFile<'a> {
    pub path: &'a str,
    pub title: Option<&'a str>,
    pub lang: Option<&'a str>,
}

impl<'a> SubtitleFile<'a> {
    /// A file labelled by mpv's defaults.
    pub fn local(path: &'a str) -> Self {
        Self {
            path,
            title: None,
            lang: None,
        }
    }

    fn validate(&self) -> Result<()> {
        if !std::path::Path::new(self.path).is_absolute() {
            return Err(Error::InvalidInput("subtitle path must be absolute"));
        }
        if let Some(title) = self.title
            && (title.is_empty()
                || title.len() > MAX_SUBTITLE_TITLE_BYTES
                || title.contains(['\0', '\n', '\r']))
        {
            return Err(Error::InvalidInput("subtitle title is invalid"));
        }
        if let Some(lang) = self.lang {
            if self.title.is_none() {
                return Err(Error::InvalidInput("subtitle language requires a title"));
            }
            if lang.is_empty()
                || lang.len() > MAX_SUBTITLE_LANG_BYTES
                || !lang.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(Error::InvalidInput("subtitle language is invalid"));
            }
        }
        Ok(())
    }
}

/// Host callback run by the render worker right after a frame enters the
/// latest-frame mailbox, outside every lock. It must be cheap and must not
/// block (e.g. a coalescing `try_send`); the host then takes the frame from its
/// own thread. A wake is a hint, not a frame: the frame may already be
/// replaced or invalidated when the host looks.
#[derive(Clone)]
pub struct FrameWaker(Arc<dyn Fn() + Send + Sync>);
impl FrameWaker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }
    pub(super) fn wake(&self) {
        (self.0)();
    }
}
impl std::fmt::Debug for FrameWaker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FrameWaker")
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    /// Presentation-device context for default GPU-resident SDR playback with
    /// no CPU/copy-back fallback. Requires Auto/Gpu rendering and Auto decoding.
    /// With `gpu-surface` enabled, default Auto fails before loading libmpv if
    /// this is absent. Explicit Cpu/Gpu without a context selects low-level
    /// readback instead; desktop presentation must always supply the context.
    #[cfg(feature = "gpu-surface")]
    pub gpu_surface: Option<super::gpu_surface::GpuSurfaceContext>,
    pub library_path: Option<PathBuf>,
    pub initial_volume: f64,
    pub max_render_size: Option<[u32; 2]>,
    pub render_backend: RenderBackend,
    pub hardware_decoding: HardwareDecoding,
    pub resolution: ResolutionPolicy,
    pub max_frame_bytes: usize,
    pub egl_library_path: Option<PathBuf>,
    pub gles_library_path: Option<PathBuf>,
    /// Wakes the host when a new frame is published, so it can present at
    /// the next display refresh instead of on a polling tick.
    pub frame_waker: Option<FrameWaker>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            #[cfg(feature = "gpu-surface")]
            gpu_surface: None,
            library_path: None,
            initial_volume: 100.0,
            max_render_size: None,
            render_backend: RenderBackend::Auto,
            hardware_decoding: HardwareDecoding::Auto,
            resolution: ResolutionPolicy::Source,
            max_frame_bytes: 64 * 1024 * 1024,
            egl_library_path: None,
            gles_library_path: None,
            frame_waker: None,
        }
    }
}

pub(super) struct Shared {
    pub diagnostics: Arc<Diagnostics>,
    pub stopped: AtomicBool,
    pub pipeline: Mutex<Pipeline>,
    pub state: Mutex<PlaybackState>,
}
impl Shared {
    /// Only nonfatal control/media errors may be replaced by later events.
    #[cfg(test)]
    pub fn set_error(&self, error: String) {
        if let Some(mut state) = self.control_state() {
            state.failure_reason = Some(PlaybackFailure::from_gpu_message(&error));
            state.error = Some(error);
        }
    }
    #[cfg(test)]
    pub fn set_error_typed(&self, error: Error) {
        if let Some(mut state) = self.control_state() {
            state.failure_reason = Some(error.playback_failure());
            self.diagnostics.failure_typed(&error, Some(&state));
            state.error = Some(error.to_string());
        }
    }
    /// Fatal render failures require Player recreation, never backend recovery.
    pub fn fail_render(&self, error: String) {
        let reason = PlaybackFailure::from_gpu_message(&error);
        self.fail_render_with_reason(error, reason);
    }
    pub fn fail_render_typed(&self, error: Error) {
        self.fail_render_ref(&error);
    }
    pub fn fail_render_ref(&self, error: &Error) {
        self.fail_render_details(
            error.to_string(),
            error.playback_failure(),
            FailureDetails::from_error(error),
        );
    }
    fn fail_render_with_reason(&self, error: String, reason: PlaybackFailure) {
        self.fail_render_details(error, reason, FailureDetails::default());
    }
    fn fail_render_details(&self, error: String, reason: PlaybackFailure, details: FailureDetails) {
        // Publish shutdown first. An event already holding state completes before
        // this final error is written; later events cannot obtain a mutation guard.
        self.stopped.store(true, Ordering::Release);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.publish_render_failure(&mut state, error, reason, details);
        #[cfg(feature = "gpu-surface")]
        self.pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancel_gpu();
    }
    fn publish_render_failure(
        &self,
        state: &mut PlaybackState,
        error: String,
        reason: PlaybackFailure,
        details: FailureDetails,
    ) {
        state.stopped = true;
        state.loading = false;
        state.paused_for_cache = false;
        if state.fatal_error.is_none() {
            self.diagnostics
                .failure_details(reason, Some(state), details);
            state.failure_reason = Some(reason);
            state.fatal_error = Some(error.clone());
            state.error = Some(error);
        }
    }
    /// Qualification belongs to a sampled source generation, unlike a native
    /// device failure. Reject stale errors atomically with source invalidation.
    #[cfg(feature = "gpu-surface")]
    pub fn fail_qualification_if_current(&self, generation: u64, error: Error) -> bool {
        // Same state -> pipeline order used by load/control metadata mutation.
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut pipeline = self.pipeline.lock().unwrap_or_else(|e| e.into_inner());
        if self.stopped.load(Ordering::Acquire) || pipeline.generation != generation {
            return false;
        }
        self.stopped.store(true, Ordering::Release);
        self.publish_render_failure(
            &mut state,
            error.to_string(),
            error.playback_failure(),
            FailureDetails::from_error(&error),
        );
        pipeline.cancel_gpu();
        true
    }
    fn control_state(&self) -> Option<std::sync::MutexGuard<'_, PlaybackState>> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.stopped.load(Ordering::Acquire) {
            None
        } else {
            Some(state)
        }
    }
}

/// Marks unexpected worker exits (including unwinding) as terminal failures.
pub(super) struct WorkerExit(pub Arc<Shared>);
impl Drop for WorkerExit {
    fn drop(&mut self) {
        if !self.0.stopped.load(Ordering::Acquire) {
            self.0
                .fail_render("playback worker exited unexpectedly; recreate Player".into());
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OperationKind {
    Control,
    Load,
}

struct Operation {
    kind: OperationKind,
    commands: Vec<Vec<CString>>,
    generation: Option<u64>,
}

impl Operation {
    fn reply_id(&self) -> u64 {
        self.generation.map_or(0, |generation| {
            generation.wrapping_add(1).wrapping_mul(2) | u64::from(self.kind == OperationKind::Load)
        })
    }
}

/// A bounded asynchronous control queue and a latest-frame mailbox.
/// Dropping joins both workers; rendering is freed before the libmpv client.
/// Runtime renderer errors permanently stop this Player; inspect state/diagnostics
/// and recreate the Player to recover. Media/command errors remain recoverable.
pub struct Player {
    shared: Arc<Shared>,
    commands: SyncSender<Operation>,
    command_generation: Arc<AtomicU64>,
    control: Option<JoinHandle<()>>,
    render: Option<JoinHandle<()>>,
}
impl Player {
    pub fn new(config: Config) -> Result<Self> {
        let diagnostics = Arc::new(Diagnostics::new(&config));
        let result = Self::initialize(config, diagnostics.clone());
        if let Err(error) = &result {
            diagnostics.event(Lifecycle::StartupFailed);
            diagnostics.failure_typed(error, None);
        }
        result
    }
    fn initialize(config: Config, diagnostics: Arc<Diagnostics>) -> Result<Self> {
        validate_volume(config.initial_volume)?;
        render::validate_config(&config)?;
        #[cfg(feature = "gpu-surface")]
        let config = {
            let mut config = config;
            if config.gpu_surface.is_some() {
                config.render_backend = RenderBackend::Gpu;
            }
            config
        };
        let effective_hwdec = {
            #[cfg(feature = "gpu-surface")]
            if config.gpu_surface.is_some() {
                super::gpu_surface::hwdec()
            } else {
                render::hwdec(config.hardware_decoding, config.render_backend)
            }
            #[cfg(not(feature = "gpu-surface"))]
            render::hwdec(config.hardware_decoding, config.render_backend)
        };
        diagnostics.effective_hwdec_request(effective_hwdec);
        let loaded = Loaded::load(config.library_path.as_deref())?;
        let handle = unsafe { (loaded.api.create)() };
        if handle.is_null() {
            return Err(Error::ClientCreation);
        }
        let client = Arc::new(Client { loaded, handle });
        let warning_capture = unsafe {
            super::ffi::enable_warning_capture(client.loaded.api.request_log_messages, handle)
        };
        diagnostics.warning_capability(warning_capture);
        for (name, value) in [
            ("config", "no".into()),
            ("vo", "libmpv".into()),
            ("idle", "yes".into()),
            ("terminal", "no".into()),
            ("input-default-bindings", "no".into()),
            ("osd-level", "0".into()),
            ("volume-max", MAX_VOLUME.to_string()),
            ("volume", config.initial_volume.to_string()),
            ("hwdec", effective_hwdec.into()),
        ] {
            let name = CString::new(name).map_err(|_| Error::InvalidInput("option name"))?;
            let value = CString::new(value).map_err(|_| Error::InvalidInput("option value"))?;
            client.loaded.check(
                unsafe { (client.loaded.api.option)(handle, name.as_ptr(), value.as_ptr()) },
                "configure libmpv",
            )?;
        }
        #[cfg(feature = "gpu-surface")]
        if config.gpu_surface.is_some() {
            client.loaded.check(
                unsafe {
                    (client.loaded.api.option)(
                        handle,
                        c"hwdec-software-fallback".as_ptr(),
                        c"no".as_ptr(),
                    )
                },
                "require direct hardware decode",
            )?;
        }
        // These options are compiled out when their scripting engines are absent.
        // Missing capability is safe; any other failure to disable it is an error.
        for name in [c"load-scripts", c"osc"] {
            let code = unsafe { (client.loaded.api.option)(handle, name.as_ptr(), c"no".as_ptr()) };
            check_scripting_option(&client.loaded, code)?;
        }
        let mut option_warnings = Vec::new();
        if config.render_backend != RenderBackend::Cpu {
            // Best-effort stock-mpv quality settings and explicit SDR output.
            // Configure on the creator/control side, never on the renderer worker.
            for (name, value) in [
                (c"scale", c"bicubic"),
                (c"dscale", c"bicubic"),
                (c"cscale", c"bilinear"),
                (c"target-prim", c"bt.709"),
                (c"target-trc", c"bt.1886"),
                (c"tone-mapping", c"bt.2390"),
            ] {
                let code =
                    unsafe { (client.loaded.api.option)(handle, name.as_ptr(), value.as_ptr()) };
                if let Err(e) = client
                    .loaded
                    .check(code, "configure optional GPU quality/SDR option")
                {
                    option_warnings.push(format!("{}: {e}", name.to_string_lossy()));
                }
            }
        }
        client.loaded.check(
            unsafe { (client.loaded.api.initialize)(handle) },
            "initialize libmpv",
        )?;
        for (id, name, format) in [
            (1, c"time-pos", 5),
            (2, c"duration", 5),
            (3, c"pause", 3),
            (4, c"volume", 5),
            (5, c"mute", 3),
            (6, c"video-out-params/w", 4),
            (7, c"video-out-params/h", 4),
            (8, c"video-out-params/dw", 4),
            (9, c"video-out-params/dh", 4),
            (10, c"video-out-params/rotate", 4),
            (11, c"hwdec-current", 1),
            (12, c"paused-for-cache", 3),
            (13, c"chapter-list", 6),
            (14, c"track-list", 6),
            (15, c"speed", 5),
            (16, c"demuxer-cache-state", 6),
            (22, c"seekable", 3),
            (23, c"seeking", 3),
            (24, c"sub-visibility", 3),
            (25, c"sub-delay", 5),
        ] {
            client.loaded.check(
                unsafe { (client.loaded.api.observe)(handle, id, name.as_ptr(), format) },
                "observe property",
            )?;
        }
        for (id, name) in [
            (17, c"video-dec-params/pixelformat"),
            (18, c"video-out-params/pixelformat"),
            (19, c"video-dec-params/hw-pixelformat"),
            (20, c"video-dec-params/gamma"),
            (21, c"video-params/gamma"),
        ] {
            let result = client.loaded.check(
                unsafe { (client.loaded.api.observe)(handle, id, name.as_ptr(), 1) },
                "observe direct decode evidence",
            );
            // Preserve the GPU surface requirement. Explicit readback treats
            // optional evidence observation as diagnostic-only.
            #[cfg(feature = "gpu-surface")]
            if config.gpu_surface.is_some() {
                result?;
                continue;
            }
            if result.is_err() {
                tracing::info!(
                    player_id = diagnostics.id,
                    available = false,
                    "mpv decode evidence observation"
                );
            }
        }
        tracing::info!(
            player_id = diagnostics.id,
            unsupported_optional_options = option_warnings.len(),
            "mpv optional renderer configuration"
        );
        let shared = Arc::new(Shared {
            diagnostics,
            stopped: AtomicBool::new(false),
            pipeline: Mutex::new(Pipeline::new(config.clone())),
            state: Mutex::new(PlaybackState {
                volume: config.initial_volume,
                requested_backend: config.render_backend,
                ..PlaybackState::default()
            }),
        });
        shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .option_warnings(option_warnings);
        let (commands, receiver) = mpsc::sync_channel(64);
        let (decoder_tx, decoder_rx) = mpsc::sync_channel(1);
        let command_generation = Arc::new(AtomicU64::new(0));
        let worker_generation = command_generation.clone();
        let control_shared = shared.clone();
        let control_client = client.clone();
        let control = thread::Builder::new()
            .name("mpv-control".into())
            .spawn(move || {
                control_worker(
                    control_client,
                    control_shared,
                    receiver,
                    decoder_rx,
                    worker_generation,
                )
            })?;
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let render_shared = shared.clone();
        let render = match thread::Builder::new()
            .name("mpv-render".into())
            .spawn(move || render::run(client, render_shared, config, decoder_tx, ready_sender))
        {
            Ok(worker) => worker,
            Err(e) => {
                shared.stopped.store(true, Ordering::Release);
                control.thread().unpark();
                let _ = control.join();
                return Err(e.into());
            }
        };
        if let Err(e) = ready_receiver.recv().unwrap_or(Err(Error::Disconnected)) {
            shared.stopped.store(true, Ordering::Release);
            control.thread().unpark();
            let _ = render.join();
            let _ = control.join();
            return Err(e);
        }
        Ok(Self {
            shared,
            commands,
            command_generation,
            control: Some(control),
            render: Some(render),
        })
    }
    fn command(&self, arguments: &[&str]) -> Result<()> {
        if self.shared.stopped.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        self.submit(&[arguments], None)?;
        Ok(())
    }
    fn submit(&self, commands: &[&[&str]], generation: Option<u64>) -> Result<()> {
        self.submit_operation(commands, generation, OperationKind::Control)
    }
    fn submit_operation(
        &self,
        commands: &[&[&str]],
        generation: Option<u64>,
        kind: OperationKind,
    ) -> Result<()> {
        if self.shared.stopped.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        let commands = commands
            .iter()
            .map(|arguments| {
                arguments
                    .iter()
                    .map(|s| {
                        CString::new(*s)
                            .map_err(|_| Error::InvalidInput("command contains a NUL byte"))
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        self.commands
            .try_send(Operation {
                kind,
                commands,
                generation,
            })
            .map_err(|e| match e {
                TrySendError::Full(_) => Error::QueueFull,
                TrySendError::Disconnected(_) => Error::Disconnected,
            })?;
        if let Some(worker) = &self.control {
            worker.thread().unpark();
        }
        Ok(())
    }
    pub fn load(&self, source: &str) -> Result<()> {
        if source.is_empty() {
            return Err(Error::InvalidInput("media path or URL cannot be empty"));
        }
        let mut state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut pipeline = self
            .shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let generation = self
            .command_generation
            .load(Ordering::Acquire)
            .wrapping_add(1);
        self.submit_operation(
            &[
                &["set", "sub-delay", "0"],
                &["set", "sub-visibility", "yes"],
                &["loadfile", source, "replace"],
            ],
            Some(generation),
            OperationKind::Load,
        )?;
        self.command_generation.store(generation, Ordering::Release);
        // Revoke old readiness immediately; START_FILE supplies the new observed
        // generation. A queued load must never expose the outgoing file as ready.
        state.file_loaded = false;
        state.position_observed = false;
        state.seekable = None;
        state.loading = true;
        self.shared.diagnostics.new_media();
        self.shared.diagnostics.event(Lifecycle::LoadRequested);
        pipeline.clear(&mut state);
        clear_media_metadata(&mut state);
        Ok(())
    }
    pub fn set_paused(&self, paused: bool) -> Result<()> {
        self.command(&["set", "pause", if paused { "yes" } else { "no" }])
    }
    pub fn toggle_pause(&self) -> Result<()> {
        self.command(&["cycle", "pause"])
    }
    pub fn stop(&self) -> Result<()> {
        self.command(&["stop"])
    }
    /// Seek by a finite relative number of seconds.
    pub fn seek(&self, seconds: f64) -> Result<()> {
        if !seconds.is_finite() {
            return Err(Error::InvalidInput("seek seconds must be finite"));
        }
        self.command(&["seek", &seconds.to_string(), "relative+exact"])
    }
    /// Seek to a finite, nonnegative media time in seconds.
    pub fn seek_absolute(&self, seconds: f64) -> Result<()> {
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(Error::InvalidInput(
                "absolute seek must be finite and nonnegative",
            ));
        }
        self.command(&["seek", &seconds.to_string(), "absolute+exact"])
    }
    /// Set playback rate in libmpv's supported range, 0.01..=100.
    pub fn set_speed(&self, speed: f64) -> Result<()> {
        if !speed.is_finite() || !(0.01..=100.0).contains(&speed) {
            return Err(Error::InvalidInput(
                "speed must be finite and between 0.01 and 100",
            ));
        }
        self.command(&["set", "speed", &speed.to_string()])
    }
    /// Select an observed audio track ID; None disables audio.
    pub fn select_audio(&self, id: Option<i64>) -> Result<()> {
        self.select_track("aid", id)
    }
    /// Select an observed subtitle track ID; None disables subtitles.
    pub fn select_subtitle(&self, id: Option<i64>) -> Result<()> {
        if id.is_some_and(|id| id < 0) {
            return Err(Error::InvalidInput("track ID must be nonnegative"));
        }
        let value = id.map_or_else(|| "no".to_owned(), |id| id.to_string());
        let _state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let generation = Some(self.command_generation.load(Ordering::Acquire));
        if id.is_some() {
            self.submit(
                &[&["set", "sid", &value], &["set", "sub-visibility", "yes"]],
                generation,
            )
        } else {
            self.submit(&[&["set", "sid", &value]], generation)
        }
    }
    /// Load external subtitle files (absolute local paths, read in place) into
    /// the current media and select the last one; the others stay available.
    /// Requires a loaded file. One generation-tagged operation: a racing
    /// `load` makes it stale, and mpv drops external tracks on the next load.
    /// Acceptance is not proof the file parsed; a new external track in the
    /// observed `tracks`, or an error in state, is the outcome.
    pub fn add_subtitles(&self, files: &[SubtitleFile<'_>]) -> Result<()> {
        if files.is_empty() || files.len() > MAX_SUBTITLE_FILES {
            return Err(Error::InvalidInput("subtitle file count out of range"));
        }
        for file in files {
            file.validate()?;
        }
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.shared.stopped.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        if !state.file_loaded || state.loading || state.media_stopped {
            return Err(Error::InvalidInput(
                "adding subtitles requires a loaded file",
            ));
        }
        let last = files.len() - 1;
        let mut commands: Vec<Vec<&str>> = files
            .iter()
            .enumerate()
            .map(|(i, file)| {
                // mpv: sub-add <url> [<flags> [<title> [<lang>]]]
                let mut args = vec![
                    "sub-add",
                    file.path,
                    if i == last { "select" } else { "auto" },
                ];
                args.extend(file.title);
                if file.title.is_some() {
                    args.extend(file.lang);
                }
                args
            })
            .collect();
        commands.push(vec!["set", "sub-visibility", "yes"]);
        let commands: Vec<&[&str]> = commands.iter().map(|c| c.as_slice()).collect();
        self.submit(
            &commands,
            Some(self.command_generation.load(Ordering::Acquire)),
        )
    }
    /// Pause and step one video frame as a single bounded worker operation.
    /// `false` steps forward; `true` steps backward and requires observed
    /// seekability. Reverse stepping is seek-based and can be slow/inaccurate.
    /// Acceptance is not proof that a frame advanced. Failures appear in state.
    pub fn step_frame(&self, backward: bool) -> Result<()> {
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.shared.stopped.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        validate_frame_step(&state, backward)?;
        self.submit(
            &[
                &["set", "pause", "yes"],
                &[if backward {
                    "frame-back-step"
                } else {
                    "frame-step"
                }],
            ],
            Some(self.command_generation.load(Ordering::Acquire)),
        )
    }
    /// Set visibility without changing the selected subtitle. Requires a selected
    /// subtitle in a loaded file; observations are not updated optimistically.
    pub fn set_subtitle_visibility(&self, visible: bool) -> Result<()> {
        self.subtitle_visibility_command(&[
            "set",
            "sub-visibility",
            if visible { "yes" } else { "no" },
        ])
    }
    pub fn toggle_subtitle_visibility(&self) -> Result<()> {
        self.subtitle_visibility_command(&["cycle", "sub-visibility"])
    }
    fn subtitle_visibility_command(&self, arguments: &[&str]) -> Result<()> {
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if self.shared.stopped.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        if !state.file_loaded
            || state.loading
            || state.media_stopped
            || !state.tracks_available
            || !state
                .tracks
                .iter()
                .any(|t| t.kind == crate::TrackKind::Subtitle && t.selected)
        {
            return Err(Error::InvalidInput(
                "subtitle visibility requires a loaded selected subtitle",
            ));
        }
        self.submit(
            &[arguments],
            Some(self.command_generation.load(Ordering::Acquire)),
        )
    }
    /// Subtitle offset in seconds: positive means later. Reset to zero on load.
    /// Finite values in -60..=60 are accepted, without optimistic state updates.
    pub fn set_subtitle_delay(&self, seconds: f64) -> Result<()> {
        if !seconds.is_finite() || !(-60.0..=60.0).contains(&seconds) {
            return Err(Error::InvalidInput(
                "subtitle delay must be finite and between -60 and 60",
            ));
        }
        let _state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        self.submit(
            &[&["set", "sub-delay", &seconds.to_string()]],
            Some(self.command_generation.load(Ordering::Acquire)),
        )
    }
    /// Position subtitles vertically: 0 is the top, 100 the default bottom.
    /// Accepts 0..=100 and persists across media loads on this Player.
    /// Presentation-only: acceptance does not update the observed playback state.
    /// Placement remains subject to subtitle format/styling and libmpv behavior.
    pub fn set_subtitle_position(&self, percent: u8) -> Result<()> {
        if percent > 100 {
            return Err(Error::InvalidInput(
                "subtitle position must be between 0 and 100",
            ));
        }
        self.command(&["set", "sub-pos", &percent.to_string()])
    }
    fn select_track(&self, property: &str, id: Option<i64>) -> Result<()> {
        if id.is_some_and(|id| id < 0) {
            return Err(Error::InvalidInput("track ID must be nonnegative"));
        }
        let value = id.map_or_else(|| "no".to_owned(), |id| id.to_string());
        self.command(&["set", property, &value])
    }
    /// Set a finite volume percentage in `0..=MAX_VOLUME`.
    pub fn set_volume(&self, volume: f64) -> Result<()> {
        validate_volume(volume)?;
        self.command(&["set", "volume", &volume.to_string()])
    }
    pub fn set_muted(&self, muted: bool) -> Result<()> {
        self.command(&["set", "mute", if muted { "yes" } else { "no" }])
    }
    pub fn toggle_mute(&self) -> Result<()> {
        self.command(&["cycle", "mute"])
    }
    /// Coalesced physical viewport resize. Zero dimensions suspend rendering.
    pub fn resize(&self, width: u32, height: u32) -> Result<()> {
        if self.shared.stopped.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        {
            let mut state = self.shared.control_state().ok_or(Error::Disconnected)?;
            let mut pipeline = self
                .shared
                .pipeline
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            pipeline.viewport = [width, height];
            pipeline.recompute(&mut state)?;
        }
        if let Some(worker) = &self.render {
            worker.thread().unpark();
        }
        Ok(())
    }
    #[cfg(feature = "gpu-surface")]
    pub fn take_gpu_frame(&self) -> Option<super::gpu_surface::GpuSurfaceFrame> {
        if self.shared.stopped.load(Ordering::Acquire) {
            return None;
        }
        self.shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take_gpu()
    }
    pub fn state(&self) -> PlaybackState {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        state.stopped |= self.shared.stopped.load(Ordering::Acquire);
        state
    }
    /// Whether workers have permanently stopped, not whether media reached EOF.
    pub fn is_stopped(&self) -> bool {
        self.shared.stopped.load(Ordering::Acquire)
    }
    pub fn diagnostics(&self) -> RenderDiagnostics {
        let state = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        self.shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot(&state)
    }
    pub fn take_frame(&self) -> Option<Frame> {
        self.shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.shared.diagnostics.event(Lifecycle::ShutdownRequested);
        self.shared.stopped.store(true, Ordering::Release);
        #[cfg(feature = "gpu-surface")]
        self.shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancel_gpu();
        if let Some(worker) = &self.control {
            worker.thread().unpark();
        }
        if let Some(worker) = self.render.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
        if let Some(worker) = self.control.take() {
            let _ = worker.join();
        }
        self.shared.diagnostics.event(Lifecycle::WorkersStopped);
    }
}
// SAFETY: property payload must be a live libmpv event; copied values alone escape.
unsafe fn observe_media_metadata(state: &mut PlaybackState, id: u64, property: &Property) {
    match id {
        13 => {
            let chapters = unsafe { metadata::chapters(property) };
            state.chapters_available = chapters.is_some();
            state.chapters = chapters.unwrap_or_default();
        }
        14 => {
            let tracks = unsafe { metadata::tracks(property) };
            state.tracks_available = tracks.is_some();
            state.tracks = tracks.unwrap_or_default();
        }
        16 => state.buffered_ranges = unsafe { metadata::buffered_ranges(property) },
        _ => {}
    }
}

fn subtitle_property(client: &Client, name: &CStr) -> Option<String> {
    let ptr = unsafe { (client.loaded.api.get_property_string)(client.handle, name.as_ptr()) };
    if ptr.is_null() {
        return None;
    }
    let value = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    unsafe { (client.loaded.api.free)(ptr.cast()) };
    Some(value)
}

fn apply_subtitle_state(state: &mut PlaybackState, visibility: Option<&str>, delay: Option<&str>) {
    state.subtitle_visibility = match visibility {
        Some("yes") => Some(true),
        Some("no") => Some(false),
        _ => None,
    };
    state.subtitle_delay = delay
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite());
}

fn refresh_subtitle_state(client: &Client, shared: &Shared, generation: &AtomicU64) {
    let current = generation.load(Ordering::Acquire);
    let visibility = subtitle_property(client, c"sub-visibility");
    let delay = subtitle_property(client, c"sub-delay");
    let Some(mut state) = shared.control_state() else {
        return;
    };
    if generation.load(Ordering::Acquire) == current
        && state.file_loaded
        && !state.loading
        && !state.media_stopped
    {
        apply_subtitle_state(&mut state, visibility.as_deref(), delay.as_deref());
    }
}

fn operation_error(shared: &Shared, operation: &Operation, generation: &AtomicU64, error: Error) {
    let Some(mut state) = shared.control_state() else {
        return;
    };
    if operation
        .generation
        .is_some_and(|g| g != generation.load(Ordering::Acquire))
    {
        return;
    }
    apply_operation_error(shared, &mut state, operation.kind, error);
}

fn apply_operation_error(
    shared: &Shared,
    state: &mut PlaybackState,
    kind: OperationKind,
    error: Error,
) {
    if kind == OperationKind::Load {
        // No START_FILE/END_FILE is guaranteed when a reset or load enqueue
        // fails. Revoke readiness and end the pending startup ourselves.
        state.loading = false;
        state.file_loaded = false;
        state.position_observed = false;
        state.seekable = None;
        state.seeking = false;
        state.paused_for_cache = false;
        state.media_stopped = true;
        clear_media_metadata(state);
        shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear(state);
    }
    state.failure_reason = Some(error.playback_failure());
    shared.diagnostics.failure_typed(&error, Some(state));
    state.error = Some(error.to_string());
}

fn command_reply_error(
    shared: &Shared,
    state: &mut PlaybackState,
    generation: &AtomicU64,
    reply_id: u64,
    error: Error,
) {
    if reply_id != 0 && reply_id / 2 != generation.load(Ordering::Acquire).wrapping_add(1) {
        return;
    }
    let kind = if reply_id & 1 == 1 {
        OperationKind::Load
    } else {
        OperationKind::Control
    };
    apply_operation_error(shared, state, kind, error);
}

fn execute_operation(
    operation: &Operation,
    current: u64,
    mut enqueue: impl FnMut(&[CString]) -> Result<()>,
) -> Result<()> {
    if operation
        .generation
        .is_some_and(|generation| generation != current)
    {
        return Ok(());
    }
    for arguments in &operation.commands {
        enqueue(arguments)?;
    }
    Ok(())
}

fn validate_frame_step(state: &PlaybackState, backward: bool) -> Result<()> {
    if !state.file_loaded
        || state.loading
        || state.media_stopped
        || !state.tracks_available
        || !state
            .tracks
            .iter()
            .any(|t| t.kind == crate::TrackKind::Video && t.selected)
    {
        return Err(Error::InvalidInput("frame stepping requires loaded video"));
    }
    if backward && state.seekable != Some(true) {
        return Err(Error::InvalidInput(
            "reverse frame stepping requires seekable video",
        ));
    }
    Ok(())
}

fn clear_media_metadata(state: &mut PlaybackState) {
    state.subtitle_visibility = None;
    state.subtitle_delay = None;
    state.chapters.clear();
    state.chapters_available = false;
    state.tracks.clear();
    state.tracks_available = false;
    state.buffered_ranges = None;
}

fn check_scripting_option(loaded: &Loaded, code: i32) -> Result<()> {
    if scripting_option_absent(code) {
        Ok(())
    } else {
        loaded.check(code, "disable scripting/OSC")
    }
}
fn scripting_option_absent(code: i32) -> bool {
    // MPV_ERROR_OPTION_NOT_FOUND: options/options.c conditionally registers
    // load-scripts for scripting builds and osc for Lua builds only.
    code == -5
}
fn validate_volume(volume: f64) -> Result<()> {
    if !volume.is_finite() || !(0.0..=MAX_VOLUME).contains(&volume) {
        Err(Error::InvalidInput(
            "volume must be finite and between 0 and 150",
        ))
    } else {
        Ok(())
    }
}
// SAFETY: non-null payloads must have libmpv's documented string-property layout.
unsafe fn copied_string(property: &Property) -> Option<String> {
    if property.format != 1 || property.data.is_null() {
        return None;
    }
    let ptr = unsafe { *property.data.cast::<*const std::ffi::c_char>() };
    if ptr.is_null() {
        None
    } else {
        Some(
            unsafe { CStr::from_ptr(ptr) }
                .to_string_lossy()
                .into_owned(),
        )
    }
}

/// Runs on the existing control worker before its client reference is dropped,
/// including on unwind. Never invoke from the GL/render thread: quarantined
/// clients must remain alive, but should not continue playback intentionally.
struct ControlPauseOnExit<'a> {
    client: &'a Client,
    shared: &'a Shared,
}
impl Drop for ControlPauseOnExit<'_> {
    fn drop(&mut self) {
        pause_on_control_exit(self.shared, |arguments| {
            let pointers = [
                arguments[0].as_ptr(),
                arguments[1].as_ptr(),
                arguments[2].as_ptr(),
                std::ptr::null(),
            ];
            // mpv_command_async copies its arguments; do not await a reply or
            // request stop/reload/GL cleanup while resources are quarantined.
            unsafe { (self.client.loaded.api.command)(self.client.handle, 0, pointers.as_ptr()) }
        });
    }
}

/// Cooperative best effort, not a guarantee that a hung core/driver will pause.
/// Bypasses Player::command's stopped check on purpose. Only a fixed diagnostic
/// category is recorded on enqueue failure; fatal/observed state is untouched.
fn pause_on_control_exit(shared: &Shared, enqueue: impl FnOnce(&[&CStr; 3]) -> c_int) {
    let code = enqueue(&[c"set", c"pause", c"yes"]);
    shared.diagnostics.pause_result(code);
    shared.diagnostics.event(Lifecycle::ControlStopped);
    if code < 0 {
        shared
            .pipeline
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record_shutdown_pause_failure();
    }
}

fn control_worker(
    client: Arc<Client>,
    shared: Arc<Shared>,
    receiver: Receiver<Operation>,
    decoder: Receiver<SyncSender<Result<()>>>,
    generation: Arc<AtomicU64>,
) {
    shared.diagnostics.event(Lifecycle::ControlStarted);
    let _exit = WorkerExit(shared.clone());
    let _pause_on_exit = ControlPauseOnExit {
        client: &client,
        shared: &shared,
    };
    while !shared.stopped.load(Ordering::Acquire) {
        for reply in decoder.try_iter() {
            if shared.stopped.load(Ordering::Acquire) {
                let _ = reply.send(Err(Error::Disconnected));
                break;
            }
            let result = client.loaded.check(
                unsafe {
                    (client.loaded.api.option)(
                        client.handle,
                        c"hwdec".as_ptr(),
                        c"auto-copy".as_ptr(),
                    )
                },
                "set fallback hardware decoding",
            );
            if result.is_ok() {
                shared.diagnostics.effective_hwdec_request("auto-copy");
            }
            let _ = reply.send(result);
        }
        // Bounded batches prevent command floods starving events or shutdown.
        for operation in receiver.try_iter().take(64) {
            // Synchronize with load's successful enqueue + generation publication.
            let (current, readiness) = {
                let state = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                let readiness = operation
                    .commands
                    .last()
                    .and_then(|args| args.first())
                    .map_or(Ok(()), |name| {
                        if name.as_c_str() == c"frame-step" || name.as_c_str() == c"frame-back-step"
                        {
                            validate_frame_step(&state, name.as_c_str() == c"frame-back-step")
                        } else {
                            Ok(())
                        }
                    });
                (generation.load(Ordering::Acquire), readiness)
            };
            if shared.stopped.load(Ordering::Acquire) {
                break;
            }
            if operation.generation.is_some_and(|g| g != current) {
                continue;
            }
            if let Err(e) = readiness {
                operation_error(&shared, &operation, &generation, e);
                continue;
            }
            if let Err(e) = execute_operation(&operation, current, |arguments| {
                let mut pointers: Vec<_> = arguments.iter().map(|s| s.as_ptr()).collect();
                pointers.push(std::ptr::null());
                let code = unsafe {
                    (client.loaded.api.command)(
                        client.handle,
                        operation.reply_id(),
                        pointers.as_ptr(),
                    )
                };
                client.loaded.check(code, "queue command")
            }) {
                operation_error(&shared, &operation, &generation, e);
            }
        }
        for _ in 0..256 {
            if shared.stopped.load(Ordering::Acquire) {
                break;
            }
            // Event payloads are consumed completely before the next wait_event call.
            let event = unsafe { &*(client.loaded.api.wait)(client.handle, 0.0) };
            let mut reconfigured = None;
            if event.id == 0 {
                break;
            }
            // Recheck under the mutation lock: an already-read START_FILE must
            // not erase a fatal renderer error after shutdown was published.
            let Some(mut state) = shared.control_state() else {
                break;
            };
            match event.id {
                2 if !event.data.is_null() => {
                    // Consume borrowed ABI strings now. Only the classified
                    // static tokens survive the next wait_event call.
                    let message = unsafe { &*event.data.cast::<LogMessage>() };
                    let copied = unsafe { classify_native_message(message) };
                    shared.diagnostics.native_message(copied);
                }
                1 => {
                    shared.stopped.store(true, Ordering::Release);
                    state.stopped = true;
                    state.loading = false;
                    state.paused_for_cache = false;
                    break;
                }
                5 if event.error < 0 => {
                    if let Err(error) = client.loaded.check(event.error, "command") {
                        command_reply_error(
                            &shared,
                            &mut state,
                            &generation,
                            event.userdata,
                            error,
                        );
                    }
                }
                6 => {
                    shared.diagnostics.new_media();
                    shared.diagnostics.event(Lifecycle::StartFile);
                    state.loading = true;
                    state.media_generation += 1;
                    state.file_loaded = false;
                    state.position_observed = false;
                    state.seekable = None;
                    state.seeking = false;
                    state.media_stopped = false;
                    state.paused_for_cache = false;
                    state.ended = false;
                    state.clear_media_failure();
                    state.position = 0.0;
                    state.duration = None;
                    clear_media_metadata(&mut state);
                    shared
                        .pipeline
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clear(&mut state);
                }
                7 => {
                    shared
                        .pipeline
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clear(&mut state);
                    state.loading = false;
                    state.media_stopped = true;
                    state.paused_for_cache = false;
                    clear_media_metadata(&mut state);
                    if !event.data.is_null() {
                        let end = unsafe { &*event.data.cast::<EndFile>() };
                        shared.diagnostics.end_file(end.reason, end.error);
                        state.ended = end.reason == 0;
                        if end.reason == 4 {
                            state.failure_reason = Some(PlaybackFailure::MediaLoadFailed);
                            shared.diagnostics.media_failure(end.error, &state);
                            state.error = client
                                .loaded
                                .check(end.error, "playback")
                                .err()
                                .map(|e| e.to_string())
                                .or(Some("playback failed".into()));
                        }
                    } else {
                        shared.diagnostics.end_file(-1, event.error);
                    }
                }
                21 => {
                    state.restart_revision += 1;
                }
                // MPV_EVENT_VIDEO_RECONFIG: read the output dimensions after the
                // locks are released (see refresh_video_params).
                17 if !state.media_stopped => {
                    reconfigured = Some(state.media_generation);
                }
                8 => {
                    state.file_loaded = true;
                    shared.diagnostics.event(Lifecycle::FileLoaded);
                    state.loading = false;
                }
                22 if !event.data.is_null() => {
                    let property = unsafe { &*event.data.cast::<Property>() };
                    match (event.userdata, property.format, property.data.is_null()) {
                        (13 | 14 | 16, _, _) if !state.media_stopped => unsafe {
                            observe_media_metadata(&mut state, event.userdata, property);
                        },
                        (15, 5, false) => {
                            let speed = unsafe { *property.data.cast::<f64>() };
                            if speed.is_finite() && speed > 0.0 {
                                state.speed = speed;
                            }
                        }
                        (1 | 2 | 4, 5, false) => {
                            let value = unsafe { *property.data.cast::<f64>() };
                            if value.is_finite() {
                                match event.userdata {
                                    1 => {
                                        state.position = value;
                                        state.position_revision += 1;
                                        state.position_observed = true;
                                    }
                                    2 => state.duration = Some(value.max(0.0)),
                                    4 => state.volume = value,
                                    _ => {}
                                }
                            }
                        }
                        (22 | 23, 3, false) => {
                            let value = unsafe { *property.data.cast::<c_int>() } != 0;
                            if event.userdata == 22 {
                                state.seekable = Some(value);
                            } else {
                                state.seeking = value;
                            }
                        }
                        (22, 0, _) => state.seekable = None,
                        (3 | 5 | 12, 3, false) => {
                            let value = unsafe { *property.data.cast::<c_int>() } != 0;
                            if event.userdata == 3 {
                                state.paused = value;
                            } else if event.userdata == 5 {
                                state.muted = value;
                            } else {
                                state.paused_for_cache = value;
                            }
                        }
                        (2, 0, _) => state.duration = None,
                        (6..=10, _, _) => {
                            let value = if property.format == 4 && !property.data.is_null() {
                                Some(unsafe { *property.data.cast::<i64>() })
                            } else {
                                None
                            };
                            let index = (event.userdata - 6) as usize;
                            apply_video_params(&shared, &mut state, |metadata| {
                                metadata[index] = value;
                            });
                        }
                        (11, _, _) => {
                            // The string and its pointer are borrowed only until wait_event.
                            state.hardware_decoder = unsafe { copied_string(property) };
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            let refresh_video = reconfigured.take();
            let refresh_subtitles = state.file_loaded
                && !state.loading
                && !state.media_stopped
                && (event.id == 8 || (event.id == 22 && matches!(event.userdata, 24 | 25)));
            let refresh_decode = !state.loading
                && !state.media_stopped
                && (event.id == 8
                    || (event.id == 22 && matches!(event.userdata, 6..=11 | 17..=21)));
            // Native property calls must never hold UI-visible locks. Recheck
            // generation/readiness before publishing sampled subtitle values.
            drop(state);
            if let Some(media_generation) = refresh_video {
                refresh_video_params(&client, &shared, media_generation);
            }
            if refresh_subtitles {
                refresh_subtitle_state(&client, &shared, &generation);
            }
            if refresh_decode {
                refresh_decode_evidence(&client, &shared);
            }
        }
        thread::park_timeout(Duration::from_millis(10));
    }
}

// SAFETY: message and each non-null string must belong to the current event.
// Classify before wait_event invalidates them; no borrowed/raw text escapes.
unsafe fn classify_native_message(message: &LogMessage) -> NativeMessage {
    unsafe fn text<'a>(ptr: *const std::ffi::c_char) -> &'a str {
        if ptr.is_null() {
            ""
        } else {
            unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
        }
    }
    NativeMessage::classify(
        unsafe { text(message.prefix) },
        unsafe { text(message.level) },
        unsafe { text(message.text) },
        message.log_level,
    )
}

/// Updates the video output dimensions (`video-out-params/{w,h,dw,dh,rotate}`)
/// and recomputes the render size. The caller holds `state`.
fn apply_video_params(
    shared: &Shared,
    state: &mut PlaybackState,
    update: impl FnOnce(&mut [Option<i64>; 5]),
) {
    let mut pipeline = shared.pipeline.lock().unwrap_or_else(|e| e.into_inner());
    update(&mut pipeline.metadata);
    pipeline.video_absent = pipeline.metadata[0].is_none_or(|w| w <= 0);
    if let Err(e) = pipeline.recompute(state) {
        state.failure_reason = Some(e.playback_failure());
        shared.diagnostics.failure_typed(&e, Some(state));
        state.error = Some(e.to_string());
    }
}

/// Reads the video output dimensions directly after a video reconfiguration.
///
/// A load clears the dimensions locally, but mpv sends a property change only
/// when a value differs from the last one it delivered. When a playing file is
/// replaced by one of the same size, mpv can skip the transient "no video"
/// value, so no change event follows and every frame would be dropped (audio
/// only). `media_generation` rejects a read that a newer file has overtaken.
fn refresh_video_params(client: &Client, shared: &Shared, media_generation: u64) {
    let values = [
        c"video-out-params/w",
        c"video-out-params/h",
        c"video-out-params/dw",
        c"video-out-params/dh",
        c"video-out-params/rotate",
    ]
    .map(|name| {
        let ptr = unsafe { (client.loaded.api.get_property_string)(client.handle, name.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let value = unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .ok()
            .and_then(|text| text.trim().parse::<i64>().ok());
        unsafe {
            (client.loaded.api.free)(ptr.cast());
        }
        value
    });
    let Some(mut state) = shared.control_state() else {
        return;
    };
    if state.media_generation != media_generation || state.media_stopped {
        return;
    }
    apply_video_params(shared, &mut state, |metadata| *metadata = values);
}

fn refresh_decode_evidence(client: &Client, shared: &Shared) {
    // Client property calls belong exclusively on the existing control worker.
    // Query all fields together after FILE_LOADED/property changes, rather than
    // accepting queued string values from a previous source. video-params is
    // effective filter INPUT (including inference/overrides), not rendered VO
    // output. Keep decoder gamma separately so explicit HDR cannot be hidden.
    let generation = {
        let pipeline = shared.pipeline.lock().unwrap_or_else(|e| e.into_inner());
        pipeline.generation
    };
    let evidence = [
        c"hwdec-current",
        c"video-dec-params/pixelformat",
        c"video-out-params/pixelformat",
        c"video-dec-params/hw-pixelformat",
        c"video-dec-params/gamma",
        c"current-tracks/video/codec",
        c"video-params/gamma",
    ]
    .map(|name| {
        let ptr = unsafe { (client.loaded.api.get_property_string)(client.handle, name.as_ptr()) };
        if ptr.is_null() {
            return None;
        }
        let value = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        unsafe {
            (client.loaded.api.free)(ptr.cast());
        }
        Some(value)
    });
    let Some(state) = shared.control_state() else {
        return;
    };
    let mut pipeline = shared.pipeline.lock().unwrap_or_else(|e| e.into_inner());
    if pipeline.generation != generation {
        return;
    }
    shared.diagnostics.evidence(
        Evidence::new(
            std::array::from_fn(|index| evidence[index].as_deref()),
            state.source_size.unwrap_or([0; 2]),
            state.render_size,
        )
        .with_effective_transfer(evidence[6].as_deref()),
    );
    #[cfg(feature = "gpu-surface")]
    if pipeline.gpu_surface_enabled() {
        pipeline.update_decode_evidence(
            generation,
            std::array::from_fn(|i| {
                evidence[if i == 5 { 6 } else { i }]
                    .clone()
                    .unwrap_or_default()
            }),
        );
    }
    #[cfg(not(feature = "gpu-surface"))]
    let _ = &mut pipeline;
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mock_player() -> (Player, Receiver<Operation>) {
        let (commands, receiver) = mpsc::sync_channel(1);
        (
            Player {
                shared: Arc::new(Shared {
                    diagnostics: Arc::new(Diagnostics::new(&Config::default())),
                    stopped: AtomicBool::new(false),
                    pipeline: Mutex::new(Pipeline::new(Config::default())),
                    state: Mutex::new(PlaybackState::default()),
                }),
                commands,
                command_generation: Arc::new(AtomicU64::new(0)),
                control: None,
                render: None,
            },
            receiver,
        )
    }
    fn ready_video_and_subtitle(player: &Player) {
        let mut state = player.shared.state.lock().unwrap();
        state.file_loaded = true;
        state.media_stopped = false;
        state.tracks_available = true;
        state.seekable = Some(true);
        state.tracks = [crate::TrackKind::Video, crate::TrackKind::Subtitle]
            .into_iter()
            .enumerate()
            .map(|(id, kind)| crate::Track {
                id: id as i64 + 7,
                kind,
                selected: true,
                title: None,
                lang: None,
                external: false,
                forced: false,
                hearing_impaired: false,
                codec: None,
                channels: None,
            })
            .collect();
    }
    fn arguments(operation: &Operation) -> Vec<Vec<&str>> {
        operation
            .commands
            .iter()
            .map(|args| args.iter().map(|s| s.to_str().unwrap()).collect())
            .collect()
    }
    #[test]
    fn add_subtitles_is_one_generation_tagged_operation_selecting_the_last_file() {
        let (player, receiver) = mock_player();
        let dir = std::env::temp_dir();
        let first = dir.join("first.srt");
        let second = dir.join("second.ass");
        let (first, second) = (first.to_str().unwrap(), second.to_str().unwrap());
        assert!(matches!(
            player.add_subtitles(&[SubtitleFile::local(first)]),
            Err(Error::InvalidInput(_))
        ));
        ready_video_and_subtitle(&player);
        for invalid in [
            &[][..],
            &[SubtitleFile::local("relative.srt")][..],
            &[SubtitleFile::local(first); MAX_SUBTITLE_FILES + 1][..],
            &[SubtitleFile::local("")][..],
            &[SubtitleFile {
                path: first,
                title: Some("a\0b"),
                lang: None,
            }][..],
            &[SubtitleFile {
                path: first,
                title: Some(""),
                lang: None,
            }][..],
            &[SubtitleFile {
                path: first,
                title: Some("t"),
                lang: Some("en us"),
            }][..],
            &[SubtitleFile {
                path: first,
                title: Some("t"),
                lang: Some(""),
            }][..],
            &[SubtitleFile {
                path: first,
                title: None,
                lang: Some("en"),
            }][..],
        ] {
            assert!(matches!(
                player.add_subtitles(invalid),
                Err(Error::InvalidInput(_))
            ));
        }
        assert!(receiver.try_recv().is_err());
        let before = player.state();
        player
            .add_subtitles(&[
                SubtitleFile::local(first),
                SubtitleFile {
                    path: second,
                    title: Some("1080p WEB-DL"),
                    lang: Some("pt-BR"),
                },
            ])
            .unwrap();
        let operation = receiver.try_recv().unwrap();
        assert_eq!(
            arguments(&operation),
            [
                vec!["sub-add", first, "auto"],
                vec!["sub-add", second, "select", "1080p WEB-DL", "pt-BR"],
                vec!["set", "sub-visibility", "yes"],
            ]
        );
        assert_eq!(operation.kind, OperationKind::Control);
        assert_eq!(operation.generation, Some(0));
        assert_eq!(player.state(), before, "no optimistic track");
        player.shared.state.lock().unwrap().loading = true;
        assert!(player.add_subtitles(&[SubtitleFile::local(first)]).is_err());
    }
    #[test]
    fn frame_step_is_one_ordered_operation_without_optimistic_state() {
        let (player, receiver) = mock_player();
        assert!(matches!(
            player.step_frame(false),
            Err(Error::InvalidInput(_))
        ));
        ready_video_and_subtitle(&player);
        let before = player.state();
        for (backward, command) in [(false, "frame-step"), (true, "frame-back-step")] {
            player.step_frame(backward).unwrap();
            assert!(matches!(player.step_frame(backward), Err(Error::QueueFull)));
            let operation = receiver.try_recv().unwrap();
            assert_eq!(
                arguments(&operation),
                [vec!["set", "pause", "yes"], vec![command]]
            );
            assert_eq!(operation.generation, Some(0));
            let mut calls = Vec::new();
            execute_operation(&operation, 0, |args| {
                calls.push(args[0].to_str().unwrap().to_owned());
                Ok(())
            })
            .unwrap();
            assert_eq!(calls, ["set", command]);
            assert_eq!(player.state(), before);
        }
        player.shared.state.lock().unwrap().seekable = None;
        assert!(matches!(
            player.step_frame(true),
            Err(Error::InvalidInput(_))
        ));
        player.step_frame(false).unwrap();
        receiver.try_recv().unwrap();
        player.shared.state.lock().unwrap().seekable = Some(false);
        assert!(player.step_frame(true).is_err());
        player
            .shared
            .state
            .lock()
            .unwrap()
            .tracks
            .retain(|t| t.kind != crate::TrackKind::Video);
        assert!(player.step_frame(false).is_err());
        ready_video_and_subtitle(&player);
        player.shared.state.lock().unwrap().loading = true;
        assert!(player.step_frame(false).is_err());
        assert!(receiver.try_recv().is_err());
        player.shared.stopped.store(true, Ordering::Release);
        assert!(matches!(player.step_frame(false), Err(Error::Disconnected)));
    }
    #[test]
    fn subtitle_commands_validate_arguments_and_selected_track_without_optimism() {
        let (player, receiver) = mock_player();
        assert!(matches!(
            player.toggle_subtitle_visibility(),
            Err(Error::InvalidInput(_))
        ));
        ready_video_and_subtitle(&player);
        let before = player.state();
        for visible in [true, false] {
            player.set_subtitle_visibility(visible).unwrap();
            assert!(matches!(
                player.toggle_subtitle_visibility(),
                Err(Error::QueueFull)
            ));
            let operation = receiver.try_recv().unwrap();
            assert_eq!(
                arguments(&operation),
                [vec![
                    "set",
                    "sub-visibility",
                    if visible { "yes" } else { "no" }
                ]]
            );
        }
        player.toggle_subtitle_visibility().unwrap();
        assert_eq!(
            arguments(&receiver.try_recv().unwrap()),
            [vec!["cycle", "sub-visibility"]]
        );
        for delay in [-60.0, -0.1, 0.0, 0.1, 60.0] {
            player.set_subtitle_delay(delay).unwrap();
            assert_eq!(
                arguments(&receiver.try_recv().unwrap()),
                [vec!["set", "sub-delay", &delay.to_string()]]
            );
        }
        for delay in [-60.1, 60.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                player.set_subtitle_delay(delay),
                Err(Error::InvalidInput(_))
            ));
        }
        player.select_subtitle(Some(42)).unwrap();
        assert_eq!(
            arguments(&receiver.try_recv().unwrap()),
            [
                vec!["set", "sid", "42"],
                vec!["set", "sub-visibility", "yes"]
            ]
        );
        assert_eq!(player.state(), before);
        player
            .shared
            .state
            .lock()
            .unwrap()
            .tracks
            .iter_mut()
            .for_each(|t| t.selected = false);
        assert!(player.set_subtitle_visibility(false).is_err());
        player.set_subtitle_delay(0.1).unwrap();
        assert!(matches!(
            player.set_subtitle_delay(0.2),
            Err(Error::QueueFull)
        ));
        receiver.try_recv().unwrap();
        drop(receiver);
        assert!(matches!(
            player.set_subtitle_delay(0.0),
            Err(Error::Disconnected)
        ));
        ready_video_and_subtitle(&player);
        assert!(matches!(
            player.set_subtitle_visibility(true),
            Err(Error::Disconnected)
        ));
        assert!(matches!(player.step_frame(false), Err(Error::Disconnected)));
    }
    #[test]
    fn replacement_is_ordered_resets_observations_and_rejects_stale_operations() {
        let (player, receiver) = mock_player();
        ready_video_and_subtitle(&player);
        player.set_subtitle_delay(2.0).unwrap();
        let old = receiver.try_recv().unwrap();
        {
            let mut state = player.shared.state.lock().unwrap();
            apply_subtitle_state(&mut state, Some("no"), Some("2"));
            state.speed = 1.5;
        }
        player.load("replacement.mkv").unwrap();
        let load = receiver.try_recv().unwrap();
        assert_eq!(
            arguments(&load),
            [
                vec!["set", "sub-delay", "0"],
                vec!["set", "sub-visibility", "yes"],
                vec!["loadfile", "replacement.mkv", "replace"]
            ]
        );
        let generation = player.command_generation.load(Ordering::Acquire);
        assert_eq!(generation, 1);
        execute_operation(&old, generation, |_| panic!("obsolete work executed")).unwrap();
        operation_error(
            &player.shared,
            &old,
            &player.command_generation,
            Error::Disconnected,
        );
        assert_eq!(player.state().error, None);
        let mut names = Vec::new();
        execute_operation(&load, generation, |args| {
            names.push(args[1].to_str().unwrap().to_owned());
            Ok(())
        })
        .unwrap();
        assert_eq!(names, ["sub-delay", "sub-visibility", "replacement.mkv"]);
        let state = player.state();
        assert_eq!(state.subtitle_visibility, None);
        assert_eq!(state.subtitle_delay, None);
        assert_eq!(state.speed, 1.5);
        assert!(!state.file_loaded);
        player.stop().unwrap();
        assert!(matches!(player.load("full.mkv"), Err(Error::QueueFull)));
        assert_eq!(
            player.command_generation.load(Ordering::Acquire),
            generation
        );
    }
    #[test]
    fn load_enqueue_failure_at_each_command_ends_startup_but_not_replacement() {
        for fail_at in 1..=3 {
            let (player, receiver) = mock_player();
            player.load("first.mkv").unwrap();
            let operation = receiver.try_recv().unwrap();
            assert_eq!(operation.kind, OperationKind::Load);
            let mut calls = 0;
            let error = execute_operation(&operation, 1, |_| {
                calls += 1;
                if calls == fail_at {
                    Err(Error::Disconnected)
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
            assert_eq!(calls, fail_at);
            operation_error(
                &player.shared,
                &operation,
                &player.command_generation,
                error,
            );
            let failed = player.state();
            assert!(!failed.loading && !failed.file_loaded && !failed.position_observed);
            assert!(failed.media_stopped);
            assert_eq!(failed.seekable, None);
            assert!(failed.error.is_some());
            player.load("replacement.mkv").unwrap();
            let replacement = receiver.try_recv().unwrap();
            let before = player.state();
            assert!(before.loading);
            operation_error(
                &player.shared,
                &operation,
                &player.command_generation,
                Error::Disconnected,
            );
            assert_eq!(
                player.state(),
                before,
                "old enqueue failure clobbered replacement at {fail_at}"
            );
            execute_operation(&replacement, 2, |_| Ok(())).unwrap();
        }
    }
    #[test]
    fn async_load_errors_clear_readiness_and_stale_replies_leave_replacement_untouched() {
        let (player, receiver) = mock_player();
        player.load("first.mkv").unwrap();
        let operation = receiver.try_recv().unwrap();
        // Every command in this load operation uses its load-tagged reply ID,
        // including either reset, so any native command failure ends startup.
        for _ in &operation.commands {
            let mut state = player.shared.state.lock().unwrap();
            state.loading = true;
            state.file_loaded = true;
            state.position_observed = true;
            state.seekable = Some(true);
            command_reply_error(
                &player.shared,
                &mut state,
                &player.command_generation,
                operation.reply_id(),
                Error::Disconnected,
            );
            assert!(!state.loading && !state.file_loaded && !state.position_observed);
            assert!(state.media_stopped);
            assert_eq!(state.seekable, None);
            assert!(state.error.is_some());
        }
        player.load("replacement.mkv").unwrap();
        receiver.try_recv().unwrap();
        let before = player.state();
        {
            let mut state = player.shared.state.lock().unwrap();
            command_reply_error(
                &player.shared,
                &mut state,
                &player.command_generation,
                operation.reply_id(),
                Error::Disconnected,
            );
        }
        assert_eq!(player.state(), before);
        player.set_subtitle_delay(0.5).unwrap();
        let control = receiver.try_recv().unwrap();
        let mut state = player.shared.state.lock().unwrap();
        command_reply_error(
            &player.shared,
            &mut state,
            &player.command_generation,
            control.reply_id(),
            Error::Disconnected,
        );
        assert!(
            state.loading,
            "a control failure is not a failed replacement load"
        );
    }
    #[test]
    fn operation_enqueue_failure_aborts_remaining_commands() {
        let (player, receiver) = mock_player();
        ready_video_and_subtitle(&player);
        player.step_frame(false).unwrap();
        let operation = receiver.try_recv().unwrap();
        let mut calls = 0;
        assert!(matches!(
            execute_operation(&operation, 0, |_| {
                calls += 1;
                Err(Error::Disconnected)
            }),
            Err(Error::Disconnected)
        ));
        assert_eq!(calls, 1, "never enqueue step after pause enqueue failure");
        player.load("file.mkv").unwrap();
        let operation = receiver.try_recv().unwrap();
        let mut calls = 0;
        assert!(
            execute_operation(&operation, 1, |_| {
                calls += 1;
                Err(Error::QueueFull)
            })
            .is_err()
        );
        assert_eq!(calls, 1, "never load after reset enqueue failure");
    }
    #[test]
    fn subtitle_observations_distinguish_unavailable_invalid_and_lifecycle_reset() {
        let mut state = PlaybackState::default();
        assert_eq!(state.subtitle_visibility, None);
        assert_eq!(state.subtitle_delay, None);
        apply_subtitle_state(&mut state, Some("yes"), Some("0.1"));
        assert_eq!(state.subtitle_visibility, Some(true));
        assert_eq!(state.subtitle_delay, Some(0.1));
        apply_subtitle_state(&mut state, Some("no"), Some("-2.5"));
        assert_eq!(state.subtitle_visibility, Some(false));
        assert_eq!(state.subtitle_delay, Some(-2.5));
        for bad in [None, Some("garbage"), Some("NaN"), Some("inf")] {
            apply_subtitle_state(&mut state, bad, bad);
            assert_eq!(state.subtitle_visibility, None);
            assert_eq!(state.subtitle_delay, None);
        }
        apply_subtitle_state(&mut state, Some("yes"), Some("0"));
        clear_media_metadata(&mut state);
        assert_eq!(state.subtitle_visibility, None);
        assert_eq!(state.subtitle_delay, None);
    }
    #[test]
    fn borrowed_native_warning_strings_are_consumed_before_event_lifetime_ends() {
        let copied = {
            let module = CString::new("stream/curl").unwrap();
            let level = CString::new("warn").unwrap();
            let text = CString::new("Failed to connect https://user:PASSWORD_MARKER@example.invalid/private?signature=SIGNED_SECRET 日本語").unwrap();
            unsafe {
                classify_native_message(&LogMessage {
                    prefix: module.as_ptr(),
                    level: level.as_ptr(),
                    text: text.as_ptr(),
                    log_level: 30,
                })
            }
        };
        // The source CStrings are gone; the record owns only static reviewed tokens.
        let output = format!("{copied:?}");
        assert!(output.contains("NetworkFailed"));
        for forbidden in [
            "PASSWORD_MARKER",
            "SIGNED_SECRET",
            "https://",
            "日本語",
            "private",
        ] {
            assert!(!output.contains(forbidden));
        }
        let empty = unsafe {
            classify_native_message(&LogMessage {
                prefix: std::ptr::null(),
                level: std::ptr::null(),
                text: std::ptr::null(),
                log_level: 30,
            })
        };
        assert!(format!("{empty:?}").contains("Unclassified"));
    }
    #[test]
    fn control_exit_enqueues_one_async_pause_even_after_fatal_stop() {
        let (player, _) = mock_player();
        player
            .shared
            .fail_render("fatal GPU completion uncertainty".into());
        let before = player.state();
        let mut calls = 0;
        pause_on_control_exit(&player.shared, |arguments| {
            calls += 1;
            assert_eq!(arguments, &[c"set", c"pause", c"yes"]);
            0
        });
        assert_eq!(calls, 1);
        assert_eq!(player.state(), before);
        assert!(!player.diagnostics().shutdown_pause_enqueue_failed);
    }
    #[test]
    fn control_exit_pause_enqueue_failure_preserves_fatal_state_and_records_category() {
        let (player, _) = mock_player();
        player.shared.fail_render("original fatal failure".into());
        let before = player.state();
        let mut calls = 0;
        pause_on_control_exit(&player.shared, |_| {
            calls += 1;
            -1
        });
        assert_eq!(calls, 1);
        assert_eq!(player.state(), before);
        assert!(player.diagnostics().shutdown_pause_enqueue_failed);
    }
    #[test]
    fn dock_commands_enqueue_exact_arguments_without_optimistic_state() {
        let (player, receiver) = mock_player();
        let initial = player.state();
        type CommandCase<'a> = (&'a dyn Fn() -> Result<()>, &'a [&'a str]);
        let cases: &[CommandCase<'_>] = &[
            (
                &|| player.seek_absolute(12.5),
                &["seek", "12.5", "absolute+exact"],
            ),
            (&|| player.set_speed(1.5), &["set", "speed", "1.5"]),
            (&|| player.select_audio(Some(7)), &["set", "aid", "7"]),
            (&|| player.select_audio(None), &["set", "aid", "no"]),
            (&|| player.select_subtitle(Some(4)), &["set", "sid", "4"]),
            (&|| player.select_subtitle(None), &["set", "sid", "no"]),
        ];
        for (command, expected) in cases {
            command().unwrap();
            let arguments = receiver.try_recv().unwrap();
            let actual: Vec<_> = arguments.commands[0]
                .iter()
                .map(|a| a.to_str().unwrap())
                .collect();
            assert_eq!(actual, *expected);
            assert_eq!(player.state(), initial);
        }
    }
    #[test]
    fn subtitle_position_validation_enqueue_and_lifecycle() {
        let (player, receiver) = mock_player();
        let initial = player.state();
        for percent in [101, 150, u8::MAX] {
            assert!(matches!(
                player.set_subtitle_position(percent),
                Err(Error::InvalidInput(_))
            ));
        }
        assert!(receiver.try_recv().is_err());
        for (percent, expected) in [(0, "0"), (85, "85"), (100, "100")] {
            player.set_subtitle_position(percent).unwrap();
            let arguments = receiver.try_recv().unwrap();
            let actual: Vec<_> = arguments.commands[0]
                .iter()
                .map(|a| a.to_str().unwrap())
                .collect();
            assert_eq!(actual, ["set", "sub-pos", expected]);
            assert_eq!(player.state(), initial);
        }
        player.set_subtitle_position(85).unwrap();
        assert!(matches!(
            player.set_subtitle_position(100),
            Err(Error::QueueFull)
        ));
        receiver.try_recv().unwrap();
        player.shared.stopped.store(true, Ordering::Release);
        assert!(matches!(
            player.set_subtitle_position(100),
            Err(Error::Disconnected)
        ));
        assert!(receiver.try_recv().is_err());
    }
    #[test]
    fn dock_commands_reject_invalid_values_and_respect_queue_lifecycle() {
        let (player, receiver) = mock_player();
        for seconds in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                player.seek_absolute(seconds),
                Err(Error::InvalidInput(_))
            ));
        }
        for speed in [0.0, -1.0, 0.009, 101.0, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                player.set_speed(speed),
                Err(Error::InvalidInput(_))
            ));
        }
        assert!(matches!(
            player.select_audio(Some(-1)),
            Err(Error::InvalidInput(_))
        ));
        assert!(matches!(
            player.select_subtitle(Some(-1)),
            Err(Error::InvalidInput(_))
        ));
        assert!(receiver.try_recv().is_err());
        for speed in [0.01, 100.0] {
            player.set_speed(speed).unwrap();
            receiver.try_recv().unwrap();
        }
        player.seek_absolute(0.0).unwrap();
        assert!(matches!(
            player.select_subtitle(None),
            Err(Error::QueueFull)
        ));
        receiver.try_recv().unwrap();
        player.shared.stopped.store(true, Ordering::Release);
        assert!(matches!(
            player.seek_absolute(0.0),
            Err(Error::Disconnected)
        ));
        assert!(matches!(player.set_speed(1.0), Err(Error::Disconnected)));
        assert!(matches!(
            player.select_audio(None),
            Err(Error::Disconnected)
        ));
        assert!(matches!(
            player.select_subtitle(None),
            Err(Error::Disconnected)
        ));
        assert!(receiver.try_recv().is_err());
    }
    #[test]
    fn metadata_availability_distinguishes_empty_unavailable_invalid_and_reset() {
        use super::super::ffi::{Node, NodeList, NodeValue};
        let mut state = PlaybackState::default();
        assert!(!state.chapters_available && !state.tracks_available);
        let list = NodeList {
            num: 0,
            values: std::ptr::null(),
            keys: std::ptr::null(),
        };
        let mut node = Node {
            format: 7,
            value: NodeValue { list: &list },
        };
        let empty = Property {
            name: std::ptr::null(),
            format: 6,
            data: (&mut node as *mut Node).cast(),
        };
        let unavailable = Property {
            name: std::ptr::null(),
            format: 0,
            data: std::ptr::null_mut(),
        };
        let mut invalid_node = Node {
            format: 5,
            value: NodeValue { double: 1.0 },
        };
        let invalid = Property {
            name: std::ptr::null(),
            format: 6,
            data: (&mut invalid_node as *mut Node).cast(),
        };
        for failure in [&unavailable, &invalid] {
            for id in [13, 14] {
                unsafe { observe_media_metadata(&mut state, id, &empty) };
            }
            assert!(state.chapters_available && state.tracks_available);
            assert!(state.chapters.is_empty() && state.tracks.is_empty());
            for id in [13, 14] {
                unsafe { observe_media_metadata(&mut state, id, failure) };
            }
            assert!(!state.chapters_available && !state.tracks_available);
            assert!(state.chapters.is_empty() && state.tracks.is_empty());
        }
        for id in [13, 14] {
            unsafe { observe_media_metadata(&mut state, id, &empty) };
        }
        clear_media_metadata(&mut state);
        assert!(!state.chapters_available && !state.tracks_available);
        assert!(state.chapters.is_empty() && state.tracks.is_empty());
        // Accepted load also resets availability immediately, before worker events.
        let (player, _receiver) = mock_player();
        {
            let mut observed = player.shared.state.lock().unwrap();
            observed.chapters_available = true;
            observed.tracks_available = true;
        }
        player.load("new.mkv").unwrap();
        let observed = player.state();
        assert!(!observed.chapters_available && !observed.tracks_available);
    }
    #[test]
    fn clearing_media_metadata_does_not_reset_session_speed() {
        let mut state = PlaybackState {
            speed: 1.5,
            chapters: vec![crate::Chapter {
                time: 1.0,
                title: None,
            }],
            tracks: vec![crate::Track {
                id: 1,
                kind: crate::TrackKind::Audio,
                title: None,
                lang: None,
                selected: true,
                external: false,
                forced: false,
                hearing_impaired: false,
                codec: None,
                channels: None,
            }],
            buffered_ranges: Some(vec![crate::BufferedRange {
                start: 0.0,
                end: 2.0,
            }]),
            ..PlaybackState::default()
        };
        let unavailable = Property {
            name: std::ptr::null(),
            format: 0,
            data: std::ptr::null_mut(),
        };
        for id in [13, 14, 16] {
            unsafe { observe_media_metadata(&mut state, id, &unavailable) };
        }
        assert!(state.chapters.is_empty());
        assert!(state.tracks.is_empty());
        assert!(state.buffered_ranges.is_none());
        clear_media_metadata(&mut state);
        assert!(state.chapters.is_empty());
        assert!(state.tracks.is_empty());
        assert_eq!(state.buffered_ranges, None);
        assert_eq!(state.speed, 1.5);
    }
    #[test]
    fn safe_failure_reasons_survive_fatal_events_and_clear_only_for_new_media() {
        let (player, _receiver) = mock_player();
        assert_eq!(player.state().failure_reason, None);
        player.shared.set_error_typed(Error::Mpv {
            operation: "playback",
            code: -13,
            message: "SECRET https://user:password@example.invalid/private".into(),
        });
        assert_eq!(
            player.state().failure_reason,
            Some(PlaybackFailure::MediaLoadFailed)
        );
        player.shared.control_state().unwrap().clear_media_failure();
        assert_eq!(player.state().failure_reason, None);
        player.shared.fail_render_typed(Error::Gpu(
            "completion GL wait incomplete: SECRET /private/path".into(),
        ));
        assert_eq!(
            player.state().failure_reason,
            Some(PlaybackFailure::GpuCompletionFailed)
        );
        player.shared.set_error_typed(Error::Allocation);
        player.shared.fail_render_typed(Error::Library {
            attempts: "SECRET".into(),
        });
        player.shared.state.lock().unwrap().clear_media_failure();
        assert_eq!(
            player.state().failure_reason,
            Some(PlaybackFailure::GpuCompletionFailed)
        );
        assert!(
            !player
                .state()
                .failure_reason
                .unwrap()
                .message()
                .contains("SECRET")
        );
    }
    #[cfg(feature = "gpu-surface")]
    #[test]
    fn obsolete_hdr_qualification_cannot_terminal_fail_a_replaced_source() {
        let (player, _commands) = mock_player();
        let generation = player.shared.pipeline.lock().unwrap().generation;
        player.load("synthetic-replacement").unwrap();
        let hdr = || Error::Gpu("GPU surface SDR only; HDR transfer detected".into());
        assert!(
            !player
                .shared
                .fail_qualification_if_current(generation, hdr())
        );
        assert!(!player.shared.stopped.load(Ordering::Acquire));
        assert!(player.state().fatal_error.is_none());
        assert!(player.state().failure_reason.is_none());
        let current = player.shared.pipeline.lock().unwrap().generation;
        assert!(player.shared.fail_qualification_if_current(current, hdr()));
        assert!(player.shared.stopped.load(Ordering::Acquire));
        assert_eq!(
            player.state().failure_reason,
            Some(PlaybackFailure::HdrUnsupported)
        );
        assert!(player.state().fatal_error.is_some());
    }
    #[test]
    fn fatal_render_failure_rejects_control_and_preserves_last_diagnostics() {
        let (player, receiver) = mock_player();
        player.shared.state.lock().unwrap().render_size = [640, 480];
        player
            .shared
            .fail_render("lost GPU context; recreate Player".into());
        assert!(player.shared.stopped.load(Ordering::Acquire));
        assert!(player.is_stopped());
        assert!(player.state().stopped);
        assert_eq!(
            player.state().fatal_error.as_deref(),
            Some("lost GPU context; recreate Player")
        );
        assert!(matches!(player.load("later.mkv"), Err(Error::Disconnected)));
        assert!(matches!(player.stop(), Err(Error::Disconnected)));
        assert!(matches!(player.resize(320, 240), Err(Error::Disconnected)));
        assert!(receiver.try_recv().is_err());
        // Simulate a START_FILE already read by the control worker: every event
        // must acquire this exact guard before clearing/mutating observed state.
        assert!(player.shared.control_state().is_none());
        player
            .shared
            .set_error("late nonfatal command error".into());
        assert_eq!(
            player.state().error.as_deref(),
            Some("lost GPU context; recreate Player")
        );
        assert_eq!(player.diagnostics().render_size, [640, 480]);
    }
    #[test]
    fn in_flight_event_mutation_cannot_outlive_fatal_error_recording() {
        let (player, _receiver) = mock_player();
        let mut already_read_event = player.shared.control_state().unwrap();
        let shared = player.shared.clone();
        let failing_renderer =
            thread::spawn(move || shared.fail_render("fatal renderer failure".into()));
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !player.shared.stopped.load(Ordering::Acquire) {
            assert!(std::time::Instant::now() < deadline);
            thread::yield_now();
        }
        // An event which acquired the guard before failure may finish, but the
        // fatal writer waits for this guard and has the final state mutation.
        already_read_event.error = None;
        drop(already_read_event);
        failing_renderer.join().unwrap();
        assert_eq!(
            player.state().error.as_deref(),
            Some("fatal renderer failure")
        );
        assert!(player.shared.control_state().is_none());
    }
    #[test]
    fn nonfatal_media_error_keeps_control_events_recoverable() {
        let (player, receiver) = mock_player();
        player.shared.set_error("invalid media".into());
        assert!(!player.shared.stopped.load(Ordering::Acquire));
        let mut state = player
            .shared
            .control_state()
            .expect("nonfatal error permits START_FILE");
        state.error = None;
        drop(state);
        player.load("valid.mkv").unwrap();
        assert!(receiver.try_recv().is_ok());
        assert!(player.state().error.is_none());
    }
    #[test]
    fn classified_startup_failure_is_not_replaced_by_unexpected_exit() {
        let (player, _) = mock_player();
        let error = Error::Gpu("this proof currently supports Intel Mesa only".into());
        let reason = error.playback_failure();
        player
            .shared
            .fail_render_with_reason(error.to_string(), reason);
        drop(WorkerExit(player.shared.clone()));
        assert_eq!(
            player.state().failure_reason,
            Some(PlaybackFailure::GpuDeviceUnsupported)
        );
        assert!(player.state().stopped);
    }
    #[test]
    fn unexpected_worker_exit_is_terminal_and_keeps_original_failure() {
        let (player, _receiver) = mock_player();
        drop(WorkerExit(player.shared.clone()));
        let state = player.state();
        assert!(state.stopped);
        assert!(state.fatal_error.is_some());
        assert_eq!(state.error, state.fatal_error);
        player.shared.set_error("late error".into());
        player.shared.fail_render("second worker failure".into());
        assert_eq!(player.state().fatal_error, state.fatal_error);
        assert_eq!(player.state().error, state.error);
    }
    #[test]
    fn dropping_player_joins_both_workers() {
        let (mut player, _receiver) = mock_player();
        let completed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for render in [true, false] {
            let shared = player.shared.clone();
            let completed = completed.clone();
            let worker = thread::spawn(move || {
                while !shared.stopped.load(Ordering::Acquire) {
                    thread::park_timeout(Duration::from_millis(10));
                }
                completed.fetch_add(1, Ordering::AcqRel);
            });
            if render {
                player.render = Some(worker);
            } else {
                player.control = Some(worker);
            }
        }
        drop(player);
        assert_eq!(completed.load(Ordering::Acquire), 2);
    }
    #[test]
    fn string_properties_are_copied_and_tolerate_missing_values() {
        let text = CString::new(vec![b'a', 0xff]).unwrap();
        let mut ptr = text.as_ptr();
        let mut property = Property {
            name: std::ptr::null(),
            format: 1,
            data: (&mut ptr as *mut *const std::ffi::c_char).cast(),
        };
        assert_eq!(unsafe { copied_string(&property) }.unwrap(), "a�");
        property.format = 0;
        assert!(unsafe { copied_string(&property) }.is_none());
        property.format = 1;
        property.data = std::ptr::null_mut();
        assert!(unsafe { copied_string(&property) }.is_none());
        let mut ptr: *const std::ffi::c_char = std::ptr::null();
        property.data = (&mut ptr as *mut *const std::ffi::c_char).cast();
        assert!(unsafe { copied_string(&property) }.is_none());
    }
    #[test]
    #[ignore = "requires installed libmpv and ffmpeg; native 4K CPU rendering"]
    fn real_source_native_4k() {
        let path = std::env::temp_dir().join(format!("mpv-gpui-4k-{}.mkv", std::process::id()));
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=red:s=3840x2160:r=1",
                    "-t",
                    "2",
                    "-c:v",
                    "mpeg4"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            hardware_decoding: HardwareDecoding::Disabled,
            ..Config::default()
        })
        .unwrap();
        player.resize(640, 360).unwrap();
        player.load(path.to_str().unwrap()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(frame) = player.take_frame()
                && [frame.width, frame.height] == [3840, 2160]
            {
                assert_eq!(frame.pixels.len(), 3840 * 2160 * 4);
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no native 4K frame: {:?}",
                player.state()
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(player.state().source_size, Some([3840, 2160]));
        drop(player);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn input_errors_do_not_enqueue() {
        let (player, receiver) = mock_player();
        assert!(player.load("").is_err());
        assert!(player.load("invalid\0path").is_err());
        assert!(player.seek(f64::NAN).is_err());
        assert!(player.set_volume(f64::INFINITY).is_err());
        assert!(receiver.try_recv().is_err());
        player.load("a file with spaces.mp4").unwrap();
        let command = receiver.try_recv().unwrap();
        assert_eq!(
            command.commands[2][1].to_str().unwrap(),
            "a file with spaces.mp4"
        );
    }
    #[test]
    fn command_backpressure_and_disconnect() {
        let (player, receiver) = mock_player();
        player.stop().unwrap();
        assert!(matches!(player.stop(), Err(Error::QueueFull)));
        drop(receiver);
        assert!(matches!(player.stop(), Err(Error::Disconnected)));
    }
    #[test]
    fn shutdown_rejects_commands_and_resize() {
        let (player, _receiver) = mock_player();
        player.shared.stopped.store(true, Ordering::Release);
        assert!(matches!(player.stop(), Err(Error::Disconnected)));
        assert!(matches!(player.resize(10, 10), Err(Error::Disconnected)));
    }
    #[test]
    fn absent_scripting_options_are_optional_but_other_errors_are_not() {
        assert!(scripting_option_absent(-5));
        for code in [-3, -4, -6, -7, -12, 0] {
            assert!(!scripting_option_absent(code));
        }
    }
    #[test]
    fn volume_validation() {
        for invalid in [f64::NAN, f64::INFINITY, -1.0, MAX_VOLUME + 1.0] {
            assert!(validate_volume(invalid).is_err());
        }
        assert!(validate_volume(0.0).is_ok());
        assert!(validate_volume(100.0).is_ok());
        assert!(validate_volume(MAX_VOLUME).is_ok());
    }
    #[test]
    fn mailbox_replaces_and_takes() {
        let frame = Mutex::new(None);
        for width in [1, 2, 3] {
            *frame.lock().unwrap() = Some(Frame {
                width,
                height: 1,
                pixels: vec![],
            });
        }
        assert_eq!(frame.lock().unwrap().take().unwrap().width, 3);
        assert!(frame.lock().unwrap().take().is_none());
    }
    #[test]
    fn missing_library_is_actionable() {
        let result = Player::new(Config {
            library_path: Some("/definitely/not/a/libmpv-library".into()),
            render_backend: RenderBackend::Cpu,
            ..Config::default()
        });
        assert!(matches!(result, Err(Error::Library { .. })));
    }
    fn install_fixture_capture() {
        struct Capture;
        impl tracing::Subscriber for Capture {
            fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
                metadata.target() == "kinema_mpv::mpv::diagnostics"
            }
            fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
                tracing::span::Id::from_u64(1)
            }
            fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
            fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
            fn enter(&self, _: &tracing::span::Id) {}
            fn exit(&self, _: &tracing::span::Id) {}
            fn event(&self, event: &tracing::Event<'_>) {
                struct Fields(String);
                impl tracing::field::Visit for Fields {
                    fn record_debug(
                        &mut self,
                        field: &tracing::field::Field,
                        value: &dyn std::fmt::Debug,
                    ) {
                        use std::fmt::Write;
                        let _ = write!(&mut self.0, " {}={value:?}", field.name());
                    }
                }
                let mut fields = Fields(String::new());
                event.record(&mut fields);
                eprintln!(
                    "fixture_backend level={}{}",
                    event.metadata().level(),
                    fields.0
                );
            }
        }
        tracing::subscriber::set_global_default(Capture).expect("exclusive test subscriber");
    }

    #[test]
    #[ignore = "requires exclusive native slot and libmpv; malformed synthetic startup"]
    fn real_synthetic_startup_failure_diagnostics() {
        install_fixture_capture();
        let media = TemporaryMedia::new();
        let path = media.0.join("malformed.mkv");
        // EBML signature followed by an invalid header; no user media involved.
        let mut bytes = vec![0x1a, 0x45, 0xdf, 0xa3];
        bytes.extend_from_slice(&[0xff; 4096]);
        std::fs::write(&path, bytes).expect("synthetic malformed fixture written");
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            ..Config::default()
        })
        .expect("synthetic CPU player initialized");
        player.resize(320, 180).unwrap();
        player
            .load(path.to_str().expect("synthetic fixture path is UTF-8"))
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        while std::time::Instant::now() < deadline {
            if player.state().error.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let state = player.state();
        eprintln!(
            "fixture startup_media_error={} player_terminal={} first_frame={}",
            state.error.is_some(),
            state.fatal_error.is_some(),
            player.take_frame().is_some()
        );
        assert_eq!(state.failure_reason, Some(PlaybackFailure::MediaLoadFailed));
        assert!(
            state.fatal_error.is_none(),
            "malformed source became Player-terminal"
        );
        assert!(
            player.take_frame().is_none(),
            "malformed source published an image"
        );
        drop(player);
    }

    /// Isolated synthetic transport failure, never a provider/lease test. Run
    /// exclusively: installs a process-wide subscriber for worker diagnostics.
    #[test]
    #[ignore = "requires exclusive native slot, libmpv and ffmpeg; loopback synthetic truncation"]
    fn real_synthetic_stream_interrupted_before_drop() {
        use std::io::{Read, Write};
        install_fixture_capture();
        let media = TemporaryMedia::new();
        let path = media.clip("synthetic.mkv", "testsrc2=s=320x180:r=30", false);
        let bytes = std::fs::read(path).expect("synthetic fixture readable");
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .expect("isolated loopback listener");
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let stopped = Arc::new(AtomicBool::new(false));
        let worker_stopped = stopped.clone();
        let (interrupt, release) = mpsc::sync_channel::<()>(1);
        let server = thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(15);
            let mut first = true;
            while !worker_stopped.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                let mut request = [0; 4096];
                let _ = stream.read(&mut request); // Never log request bytes.
                if first {
                    first = false;
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(&bytes[..bytes.len() / 2]);
                    let _ = stream.flush();
                    let _ = release.recv_timeout(Duration::from_secs(8));
                    eprintln!("fixture transport_closed=true backend_drop_started=false");
                    // Deliberately truncate the declared body, before Player drop.
                } else {
                    let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            }
        });
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            ..Config::default()
        })
        .expect("synthetic CPU player initialized");
        player.resize(320, 180).unwrap();
        player.load(&format!("http://{address}/synthetic")).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        let mut first_frame = false;
        while std::time::Instant::now() < deadline {
            if player.take_frame().is_some() {
                first_frame = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        eprintln!("fixture first_frame={first_frame} interruption_requested=true");
        let _ = interrupt.send(());
        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        while std::time::Instant::now() < deadline {
            let state = player.state();
            if state.ended || state.error.is_some() || state.media_stopped {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let state = player.state();
        eprintln!(
            "fixture ended={} media_error={} fatal={} backend_drop_started=true",
            state.ended,
            state.error.is_some(),
            state.fatal_error.is_some()
        );
        let native_codes = player.shared.diagnostics.native_diagnostic_codes();
        drop(player);
        stopped.store(true, Ordering::Release);
        server.join().expect("synthetic server completed");
        assert!(
            first_frame,
            "synthetic stream never published a frame before interruption"
        );
        assert!(
            native_codes.contains(&"truncated-stream"),
            "synthetic truncation diagnostic missing"
        );
        // Truncation can be demuxer EOF or media error. Neither is evidence of
        // a renderer-terminal failure or expected user cancellation.
        assert!(
            state.fatal_error.is_none(),
            "transport failure became renderer-terminal"
        );
    }

    #[test]
    #[ignore = "requires installed libmpv and ffmpeg; exercises real software rendering"]
    fn real_mpv_render_and_teardown() {
        // Keep the fixture owned until AFTER Player's worker joins. Windows
        // cannot unlink an open media file; RAII also cleans up assertion failures.
        let media = TemporaryMedia::new();
        let path = media.0.join("red clip 日本語.mkv");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=64x48:r=10",
                "-t",
                "2",
                "-c:v",
                "mpeg4",
            ])
            .arg(&path)
            .status()
            .expect("ffmpeg is required");
        assert!(status.success());
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            resolution: ResolutionPolicy::Viewport,
            ..Config::default()
        })
        .unwrap();
        player.resize(64, 48).unwrap();
        player.load(path.to_str().unwrap()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut saw_red = false;
        while std::time::Instant::now() < deadline {
            if let Some(frame) = player.take_frame()
                && frame
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] > 200 && p[1] < 40 && p[2] < 40 && p[3] == 255)
            {
                saw_red = true;
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(saw_red, "no red RGBA frame; state: {:?}", player.state());
        assert!(player.seek(f64::NAN).is_err());
        assert!(player.load("bad\0path").is_err());
        player.set_paused(true).unwrap();
        wait_for(&player, |s| s.paused && s.duration.is_some());
        player.seek(0.2).unwrap();
        wait_for(&player, |s| s.position >= 0.15);
        player.resize(32, 24).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(frame) = player.take_frame()
                && frame.width == 32
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "paused resize did not redraw"
            );
            thread::sleep(Duration::from_millis(10));
        }
        player.set_paused(false).unwrap();
        wait_for(&player, |s| s.ended);
        let missing = media.0.join("missing video.mkv");
        player.load(missing.to_str().unwrap()).unwrap();
        wait_for(&player, |s| s.error.is_some() && !s.loading);
        player.stop().unwrap();
        drop(player);
        // Exercise context initialization and destruction repeatedly without media.
        for _ in 0..3 {
            drop(
                Player::new(Config {
                    render_backend: RenderBackend::Cpu,
                    resolution: ResolutionPolicy::Viewport,
                    ..Config::default()
                })
                .unwrap(),
            );
        }
    }
    #[test]
    #[ignore = "requires installed libmpv and ffmpeg; exercises real software rendering"]
    fn real_mpv_mid_playback_replacement_with_same_size_keeps_rendering() {
        // mpv only reports an observed property when its value differs from the
        // last one delivered. Replacing a playing file with one of the same
        // dimensions can skip the transient "no video" value, so the new file
        // must not depend on a dimension event to render.
        let media = TemporaryMedia::new();
        let red = media.clip("red.mkv", "color=c=red:s=64x48:r=25", false);
        let blue = media.clip("blue.mkv", "color=c=blue:s=64x48:r=25", false);
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            resolution: ResolutionPolicy::Viewport,
            ..Config::default()
        })
        .unwrap();
        player.resize(64, 48).unwrap();
        let colour = |frame: &Frame, red: bool| {
            frame.pixels.as_chunks::<4>().0.iter().any(|p| {
                let (hi, lo) = if red { (p[0], p[2]) } else { (p[2], p[0]) };
                hi > 200 && lo < 40 && p[1] < 40
            })
        };
        let wait_colour = |red: bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                if player.take_frame().is_some_and(|frame| colour(&frame, red)) {
                    return true;
                }
                thread::sleep(Duration::from_millis(5));
            }
            false
        };
        for round in 0..8 {
            player.load(red.to_str().unwrap()).unwrap();
            assert!(wait_colour(true), "round {round}: no red frame");
            player.load(blue.to_str().unwrap()).unwrap();
            assert!(
                wait_colour(false),
                "round {round}: no blue frame after replacement; state: {:?}",
                player.state()
            );
        }
        player.stop().unwrap();
    }
    struct TemporaryMedia(std::path::PathBuf);
    impl TemporaryMedia {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "mpv-gpui-lifecycle-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn clip(&self, name: &str, filter: &str, audio: bool) -> std::path::PathBuf {
            let path = self.0.join(name);
            let mut command = std::process::Command::new("ffmpeg");
            command.args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                filter,
                "-t",
                if audio { "2" } else { "4" },
            ]);
            command.args(if audio {
                ["-c:a", "pcm_s16le"]
            } else {
                ["-c:v", "mpeg4"]
            });
            assert!(
                command
                    .arg(&path)
                    .status()
                    .expect("ffmpeg required for opt-in lifecycle tests")
                    .success()
            );
            path
        }
    }
    impl Drop for TemporaryMedia {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn wait_frame(player: &Player, size: [u32; 2], color: [u8; 3]) -> Frame {
        let deadline = std::time::Instant::now() + Duration::from_secs(8);
        loop {
            if let Some(frame) = player.take_frame()
                && [frame.width, frame.height] == size
                && frame.pixels.as_chunks::<4>().0.iter().any(|p| {
                    p[3] == 255
                        && p[..3]
                            .iter()
                            .zip(color)
                            .all(|(&actual, expected)| actual.abs_diff(expected) < 40)
                })
            {
                return frame;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no expected {size:?}/{color:?} frame; state={:?}, diagnostics={:?}",
                player.state(),
                player.diagnostics()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
    fn player_media_lifecycle(backend: RenderBackend) {
        let media = TemporaryMedia::new();
        let red = media.clip("red.mkv", "color=c=red:s=64x48:r=10", false);
        let blue = media.clip("blue.mkv", "color=c=blue:s=96x64:r=10", false);
        let audio = media.clip("audio.wav", "sine=frequency=440:sample_rate=8000", true);
        let config = Config {
            render_backend: backend,
            hardware_decoding: HardwareDecoding::Auto,
            ..Config::default()
        };
        let player = Player::new(config.clone())
            .unwrap_or_else(|e| panic!("requested {backend:?} capability unavailable: {e}"));
        player.resize(160, 120).unwrap();
        player.load(red.to_str().unwrap()).unwrap();
        wait_frame(&player, [64, 48], [255, 0, 0]);
        assert_eq!(player.state().active_backend, backend);
        player.set_paused(true).unwrap();
        wait_for(&player, |s| s.paused);
        player.seek(0.5).unwrap();
        wait_for(&player, |s| s.position >= 0.4);
        // Source is native, not a disguised viewport cap, even while paused.
        player.resize(32, 24).unwrap();
        assert_eq!(player.state().render_size, [64, 48]);
        assert_eq!(player.state().source_display_size, Some([64, 48]));
        player.load(blue.to_str().unwrap()).unwrap();
        wait_frame(&player, [96, 64], [0, 0, 255]);
        assert_eq!(player.state().source_size, Some([96, 64]));
        assert!(
            player.state().paused,
            "source replacement unexpectedly unpaused"
        );
        player.resize(320, 240).unwrap();
        assert_eq!(player.state().render_size, [96, 64]);
        // Existing/late GPU readbacks must not leak across a no-video load.
        player.load(audio.to_str().unwrap()).unwrap();
        wait_for(&player, |s| {
            !s.loading && s.duration.is_some_and(|d| d > 1.8 && d < 2.2)
        });
        let deadline = std::time::Instant::now() + Duration::from_millis(250);
        while std::time::Instant::now() < deadline {
            assert!(
                player.take_frame().is_none(),
                "audio-only media delivered a stale video frame"
            );
            let state = player.state();
            assert_eq!(state.source_size, None);
            assert_eq!(state.source_display_size, None);
            assert_eq!(state.render_size, [0, 0]);
            thread::sleep(Duration::from_millis(5));
        }
        player
            .load(media.0.join("missing.mkv").to_str().unwrap())
            .unwrap();
        wait_for(&player, |s| s.error.is_some() && !s.loading);
        assert!(player.take_frame().is_none());
        player.load(red.to_str().unwrap()).unwrap();
        wait_frame(&player, [64, 48], [255, 0, 0]);
        player.set_paused(false).unwrap();
        player.seek(3.7).unwrap();
        wait_for(&player, |s| s.ended);
        assert!(player.take_frame().is_none());
        let diagnostics = player.diagnostics();
        assert!(diagnostics.delivered_frames > 0);
        if backend == RenderBackend::Gpu {
            assert!(diagnostics.readback_bytes > 0);
        }
        // Decoder reporting is observed; hardware activation is driver/codec dependent.
        eprintln!("Player lifecycle {backend:?}: {diagnostics:?}");
        drop(player);
        let viewport = Player::new(Config {
            resolution: ResolutionPolicy::Viewport,
            ..config.clone()
        })
        .unwrap();
        viewport.resize(80, 60).unwrap();
        viewport.set_paused(true).unwrap();
        viewport.load(red.to_str().unwrap()).unwrap();
        wait_frame(&viewport, [80, 60], [255, 0, 0]);
        wait_for(&viewport, |s| s.paused);
        viewport.resize(32, 24).unwrap();
        wait_frame(&viewport, [32, 24], [255, 0, 0]);
        assert_eq!(viewport.state().source_size, Some([64, 48]));
        drop(viewport);
        for _ in 0..3 {
            drop(Player::new(config.clone()).unwrap());
        }
    }
    #[test]
    #[ignore = "requires libmpv and ffmpeg; synthetic CPU subtitle/frame shortcut probe"]
    fn real_player_shortcuts_subtitles_and_frames() {
        let media = TemporaryMedia::new();
        let subtitles = media.0.join("shortcuts.srt");
        let path = media.0.join("shortcuts.mkv");
        std::fs::write(
            &subtitles,
            "1\n00:00:00,000 --> 00:00:04,000\nSynthetic shortcuts probe\n",
        )
        .unwrap();
        // Local, fixed-rate, all-intra video makes the position assertions
        // meaningful without assuming reverse-step accuracy for arbitrary media.
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=s=160x120:r=10",
                    "-i"
                ])
                .arg(&subtitles)
                .args([
                    "-map", "0:v", "-map", "1:s", "-c:v", "mpeg4", "-g", "1", "-c:s", "srt", "-t",
                    "4"
                ])
                .arg(&path)
                .status()
                .expect("ffmpeg required for opt-in shortcut probe")
                .success()
        );
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            hardware_decoding: HardwareDecoding::Disabled,
            ..Config::default()
        })
        .unwrap();
        player.resize(160, 120).unwrap();
        player.select_audio(None).unwrap();
        player.set_paused(true).unwrap();
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| {
            s.file_loaded
                && !s.loading
                && s.paused
                && s.tracks_available
                && s.seekable == Some(true)
        });
        let subtitle = player
            .state()
            .tracks
            .iter()
            .find(|t| t.kind == crate::TrackKind::Subtitle)
            .unwrap()
            .id;
        player.select_subtitle(Some(subtitle)).unwrap();
        wait_for(&player, |s| {
            s.tracks
                .iter()
                .any(|t| t.id == subtitle && t.kind == crate::TrackKind::Subtitle && t.selected)
                && s.subtitle_visibility == Some(true)
        });
        player.set_subtitle_visibility(false).unwrap();
        wait_for(&player, |s| s.subtitle_visibility == Some(false));
        assert!(
            player
                .state()
                .tracks
                .iter()
                .any(|t| t.id == subtitle && t.kind == crate::TrackKind::Subtitle && t.selected),
            "hiding subtitles must not discard selection"
        );
        player.toggle_subtitle_visibility().unwrap();
        wait_for(&player, |s| s.subtitle_visibility == Some(true));
        for delay in [0.3, -0.2] {
            player.set_subtitle_delay(delay).unwrap();
            wait_for(&player, |s| {
                s.subtitle_delay
                    .is_some_and(|v| (v - delay).abs() < 0.000_001)
            });
        }
        player.seek_absolute(1.0).unwrap();
        wait_for(&player, |s| {
            s.paused && !s.seeking && s.position_observed && (s.position - 1.0).abs() < 0.025
        });
        let before = player.state();
        player.step_frame(false).unwrap();
        wait_for(&player, |s| {
            s.paused
                && s.position_revision > before.position_revision
                && s.position > before.position + 0.025
        });
        let forward = player.state();
        // This fixture is 10 fps: tolerate timestamp rounding, not multiple
        // forward frames. Position evidence is not a pixel/frame-identity proof.
        let forward_delta = forward.position - before.position;
        assert!(
            (0.075..=0.125).contains(&forward_delta),
            "unexpected forward delta {forward_delta}"
        );
        player.step_frame(true).unwrap();
        wait_for(&player, |s| {
            s.paused
                && !s.seeking
                && s.position_revision > forward.position_revision
                && s.position < forward.position - 0.025
        });
        let backward = player.state();
        let backward_delta = forward.position - backward.position;
        // Reverse is seek-based: allow up to two fixture frames, but require
        // actual backward movement and a return close to the starting position.
        assert!(
            (0.05..=0.2).contains(&backward_delta),
            "unexpected backward delta {backward_delta}"
        );
        assert!((backward.position - before.position).abs() <= 0.11);
        eprintln!(
            "synthetic CPU shortcut positions: before={}, forward={}, backward={}; deltas=+{forward_delta}/-{backward_delta}",
            before.position, forward.position, backward.position
        );
        // Also exercise the combined pause/step operation from playing state;
        // no exact delta is asserted while playback itself can advance.
        player.set_paused(false).unwrap();
        wait_for(&player, |s| !s.paused);
        player.step_frame(false).unwrap();
        wait_for(&player, |s| s.paused);
        player.set_subtitle_visibility(false).unwrap();
        player.set_subtitle_delay(0.7).unwrap();
        wait_for(&player, |s| {
            s.subtitle_visibility == Some(false)
                && s.subtitle_delay
                    .is_some_and(|v| (v - 0.7).abs() < 0.000_001)
        });
        let generation = player.state().media_generation;
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| {
            s.media_generation > generation
                && s.file_loaded
                && !s.loading
                && s.paused
                && s.subtitle_visibility == Some(true)
                && s.subtitle_delay.is_some_and(|v| v.abs() < 0.000_001)
        });
        let state = player.state();
        assert_eq!(state.error, None, "native shortcut probe failed");
        assert_eq!(state.fatal_error, None);
        // Player must be destroyed before TemporaryMedia removes its files.
        drop(player);
    }
    #[test]
    #[ignore = "requires libmpv and ffmpeg; real Cinema Dock metadata and commands"]
    fn real_cinema_dock_metadata() {
        let media = TemporaryMedia::new();
        let metadata = media.0.join("chapters.txt");
        let subtitles = media.0.join("captions.srt");
        let path = media.0.join("cinema.mkv");
        std::fs::write(&metadata, ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=2000\ntitle=Opening\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=2000\nEND=4000\ntitle=Closing\n").unwrap();
        std::fs::write(
            &subtitles,
            "1\n00:00:00,000 --> 00:00:04,000\nCinema metadata test\n",
        )
        .unwrap();
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=red:s=640x360:r=10",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:sample_rate=8000",
                    "-i"
                ])
                .arg(&subtitles)
                .args(["-i"])
                .arg(&metadata)
                .args([
                    "-map",
                    "0:v",
                    "-map",
                    "1:a",
                    "-map",
                    "2:s",
                    "-map_metadata",
                    "3",
                    "-map_chapters",
                    "3",
                    "-metadata:s:a:0",
                    "language=eng",
                    "-metadata:s:s:0",
                    "language=eng",
                    "-c:v",
                    "mpeg4",
                    "-c:a",
                    "pcm_s16le",
                    "-c:s",
                    "srt",
                    "-t",
                    "4"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            ..Config::default()
        })
        .unwrap();
        player.set_paused(true).unwrap();
        player.resize(640, 360).unwrap();
        // Avoid requiring a real audio device in this headless native test.
        player.select_audio(None).unwrap();
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| {
            s.paused && s.chapters.len() == 2 && s.tracks.len() == 3
        });
        let state = player.state();
        assert!(state.chapters_available && state.tracks_available);
        assert_eq!(state.chapters[0].title.as_deref(), Some("Opening"));
        assert_eq!(state.chapters[1].time, 2.0);
        assert!(
            state
                .tracks
                .iter()
                .any(|t| t.kind == crate::TrackKind::Audio && t.lang.as_deref() == Some("eng"))
        );
        let subtitle = state
            .tracks
            .iter()
            .find(|t| t.kind == crate::TrackKind::Subtitle)
            .unwrap()
            .id;
        player.select_subtitle(Some(subtitle)).unwrap();
        wait_for(&player, |s| {
            s.tracks
                .iter()
                .any(|t| t.id == subtitle && t.kind == crate::TrackKind::Subtitle && t.selected)
        });
        // Verify the real sub-pos effect in rendered pixels, not just acceptance.
        fn wait_subtitle_band(player: &Player, raised: bool) {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(frame) = player.take_frame() {
                    let top = frame
                        .pixels
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .position(|p| p[0] > 180 && p[1] > 180 && p[2] > 180)
                        .map(|i| i / frame.width as usize);
                    if top.is_some_and(|y| {
                        if raised {
                            y < frame.height as usize * 3 / 5
                        } else {
                            y > frame.height as usize * 3 / 4
                        }
                    }) {
                        return;
                    }
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "subtitle band not rendered; raised={raised}, state={:?}",
                    player.state()
                );
                thread::sleep(Duration::from_millis(10));
            }
        }
        player.seek_absolute(1.0).unwrap();
        wait_subtitle_band(&player, false);
        player.set_subtitle_position(50).unwrap();
        wait_subtitle_band(&player, true);
        // The UI deduplicates updates: a new load must retain the position.
        player.stop().unwrap();
        wait_for(&player, |s| s.media_stopped);
        // Allow the unavailable video-out-params observations to drain before
        // reloading identical media (whose dimensions otherwise never change).
        thread::sleep(Duration::from_millis(100));
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| s.chapters.len() == 2 && !s.loading);
        player.select_subtitle(Some(subtitle)).unwrap();
        player.seek_absolute(1.0).unwrap();
        wait_subtitle_band(&player, true);
        player.set_subtitle_position(100).unwrap();
        wait_subtitle_band(&player, false);
        player.select_subtitle(None).unwrap();
        wait_for(&player, |s| {
            s.tracks
                .iter()
                .all(|t| t.kind != crate::TrackKind::Subtitle || !t.selected)
        });
        player.set_speed(1.5).unwrap();
        wait_for(&player, |s| s.speed == 1.5);
        player.seek_absolute(2.5).unwrap();
        wait_for(&player, |s| (s.position - 2.5).abs() < 0.2);
        player.stop().unwrap();
        wait_for(&player, |s| s.media_stopped);
        let state = player.state();
        assert!(state.chapters.is_empty());
        assert!(state.tracks.is_empty());
        assert!(state.buffered_ranges.is_none());
        assert!(!state.chapters_available && !state.tracks_available);
        player.load("/definitely/not/a/cinema-file").unwrap();
        wait_for(&player, |s| s.error.is_some() && !s.loading);
        assert!(player.state().chapters.is_empty());
        assert!(player.state().tracks.is_empty());
    }
    #[test]
    #[ignore = "requires libmpv and ffmpeg; real track codec/channels/disposition metadata"]
    fn real_track_metadata_for_labels() {
        let media = TemporaryMedia::new();
        let captions = media.0.join("captions.srt");
        let path = media.0.join("labels.mkv");
        std::fs::write(&captions, "1\n00:00:00,000 --> 00:00:02,000\nHi\n").unwrap();
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=160x90:r=10",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:sample_rate=8000",
                    "-i"
                ])
                .arg(&captions)
                .args([
                    "-map",
                    "0:v",
                    "-map",
                    "1:a",
                    "-map",
                    "2:s",
                    "-ac",
                    "2",
                    "-metadata:s:s:0",
                    "language=eng",
                    "-metadata:s:s:0",
                    "title=www.example.site",
                    "-disposition:s:0",
                    "forced+hearing_impaired",
                    "-c:v",
                    "mpeg4",
                    "-c:a",
                    "aac",
                    "-c:s",
                    "srt",
                    "-t",
                    "2"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            hardware_decoding: HardwareDecoding::Disabled,
            ..Config::default()
        })
        .unwrap();
        player.set_paused(true).unwrap();
        player.select_audio(None).unwrap();
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| s.tracks.len() == 3);
        let state = player.state();
        let audio = state
            .tracks
            .iter()
            .find(|t| t.kind == crate::TrackKind::Audio)
            .unwrap();
        assert_eq!(audio.codec.as_deref(), Some("aac"));
        assert_eq!(audio.channels, Some(2));
        let sub = state
            .tracks
            .iter()
            .find(|t| t.kind == crate::TrackKind::Subtitle)
            .unwrap();
        assert_eq!(sub.codec.as_deref(), Some("subrip"));
        assert_eq!(sub.lang.as_deref(), Some("eng"));
        assert_eq!(sub.title.as_deref(), Some("www.example.site"));
        assert!(
            sub.forced && sub.hearing_impaired && !sub.external,
            "{sub:?}"
        );
        drop(player);
    }
    #[test]
    #[ignore = "requires libmpv and ffmpeg; real external subtitle add/select/reload"]
    fn real_external_subtitles() {
        let media = TemporaryMedia::new();
        let path = media.0.join("bare.mkv");
        let first = media.0.join("first.srt");
        let second = media.0.join("second.ass");
        let broken = media.0.join("broken.srt");
        std::fs::write(&first, "1\n00:00:00,000 --> 00:00:04,000\nFirst\n").unwrap();
        std::fs::write(
            &second,
            "[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour\nStyle: Default,Sans,40,&H00FFFFFF\n\n[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:00.00,0:00:04.00,Default,Second\n",
        )
        .unwrap();
        std::fs::write(&broken, [0xff_u8, 0x00, 0xfe, 0x01]).unwrap();
        assert!(
            std::process::Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=320x180:r=10",
                    "-c:v",
                    "mpeg4",
                    "-t",
                    "4"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let player = Player::new(Config {
            render_backend: RenderBackend::Cpu,
            hardware_decoding: HardwareDecoding::Disabled,
            ..Config::default()
        })
        .unwrap();
        player.set_paused(true).unwrap();
        player.resize(320, 180).unwrap();
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| {
            s.file_loaded && !s.loading && s.tracks_available
        });
        assert!(
            player
                .state()
                .tracks
                .iter()
                .all(|t| t.kind != crate::TrackKind::Subtitle)
        );
        player
            .add_subtitles(&[
                SubtitleFile::local(first.to_str().unwrap()),
                SubtitleFile {
                    path: second.to_str().unwrap(),
                    title: Some("Release Name"),
                    lang: Some("fr"),
                },
            ])
            .unwrap();
        wait_for(&player, |s| {
            s.tracks
                .iter()
                .filter(|t| t.kind == crate::TrackKind::Subtitle && t.external)
                .count()
                == 2
        });
        let state = player.state();
        let subs: Vec<_> = state
            .tracks
            .iter()
            .filter(|t| t.kind == crate::TrackKind::Subtitle)
            .collect();
        // mpv may load async sub-add commands concurrently, so track IDs need
        // not follow request order; selection must still follow the last file.
        let selected: Vec<_> = subs.iter().filter(|t| t.selected).collect();
        assert_eq!(selected.len(), 1, "{subs:?}");
        assert_eq!(selected[0].title.as_deref(), Some("Release Name"));
        assert_eq!(selected[0].lang.as_deref(), Some("fr"));
        assert_eq!(state.subtitle_visibility, Some(true));
        assert_eq!(state.error, None);
        // A file mpv cannot parse surfaces as an error, never as a new track.
        player
            .add_subtitles(&[SubtitleFile::local(broken.to_str().unwrap())])
            .unwrap();
        wait_for(&player, |s| s.error.is_some());
        assert_eq!(
            player.state().tracks.iter().filter(|t| t.external).count(),
            2
        );
        // External tracks belong to one load; a reload drops them.
        let generation = player.state().media_generation;
        player.load(path.to_str().unwrap()).unwrap();
        wait_for(&player, |s| {
            s.media_generation > generation && s.file_loaded && !s.loading && s.tracks_available
        });
        assert!(player.state().tracks.iter().all(|t| !t.external));
        drop(player);
    }
    #[test]
    #[ignore = "requires libmpv and ffmpeg; real source/viewport/audio-only control lifecycle"]
    fn real_cpu_player_media_lifecycle() {
        player_media_lifecycle(RenderBackend::Cpu);
    }
    #[cfg(feature = "gpu-render")]
    #[test]
    #[ignore = "requires native hardware GL, libmpv and ffmpeg; full Player control/readback lifecycle"]
    fn real_gpu_player_media_lifecycle() {
        player_media_lifecycle(RenderBackend::Gpu);
    }
    fn wait_for(player: &Player, predicate: impl Fn(&PlaybackState) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !predicate(&player.state()) {
            assert!(
                std::time::Instant::now() < deadline,
                "state timed out: {:?}",
                player.state()
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}
