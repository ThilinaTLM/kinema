//! Runtime-loaded libmpv playback with a latest-frame mailbox; no UI dependency.
//!
//! Create and drop [`Player`] outside the UI thread: initialization and worker
//! joins block. Native FFI is confined to this crate. See README.md for runtime
//! prerequisites and PROVENANCE.md for the Apache-2.0 experiment attribution.
mod error;
mod failure;
pub mod mpv;
mod state;

pub use error::{Error, Result};
pub use failure::PlaybackFailure;
pub use mpv::{
    Config, Frame, FrameWaker, LIBRARY_NAMES, MAX_SUBTITLE_FILES, MAX_SUBTITLE_LANG_BYTES,
    MAX_SUBTITLE_TITLE_BYTES, MAX_VOLUME, Player, SubtitleFile, probe_library,
};
pub use state::{
    BufferedRange, Chapter, HardwareDecoding, PlaybackState, RenderBackend, RenderDiagnostics,
    ResolutionPolicy, Track, TrackKind,
};

#[cfg(feature = "gpu-surface")]
pub use mpv::{GpuSurfaceContext, GpuSurfaceFrame};
