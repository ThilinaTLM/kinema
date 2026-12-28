//! Embedded assets: the Lamp fonts and icons, the TMDB logo and the service
//! logos (Settings › Streaming, Catalog, Subtitles).
//!
//! Install with `application().with_assets(Assets)` and call [`init`] at startup.
//! Sources, licenses and SHA-256 checksums are recorded in `assets/README.md`.

use std::{borrow::Cow, fmt, sync::Once};

use gpui::{App, AssetSource, SharedString};

/// Declares [`GLYPHS`] and embeds every glyph of `assets/icons-lamp` in all
/// six files: three weights, the fill, and the two duotone layers.
macro_rules! glyphs {
    ($($name:literal),+ $(,)?) => {
        /// The glyph names, as in `assets/icons-lamp/README.md`.
        #[cfg(test)]
        const GLYPHS: &[&str] = &[$($name),+];
        const ICONS: &[(&str, &[u8])] = &[$(
            glyph!($name, "regular"),
            glyph!($name, "light"),
            glyph!($name, "bold"),
            glyph!($name, "fill"),
            glyph!($name, "duotone-bg"),
            glyph!($name, "duotone-fg"),
        )+];
    };
}

macro_rules! glyph {
    ($name:literal, $style:literal) => {
        (
            concat!("icons/", $name, ".", $style, ".svg"),
            include_bytes!(concat!(
                "../../../assets/icons-lamp/",
                $name,
                ".",
                $style,
                ".svg"
            ))
            .as_slice(),
        )
    };
}

glyphs! {
    "appearance",
    "arrow-left",
    "arrow-up",
    "bell",
    "bookmark",
    "caret-down",
    "caret-left",
    "caret-right",
    "caret-up",
    "check",
    "check-circle",
    "circle",
    "circle-dot",
    "close",
    "cloud-download",
    "compass",
    "copy",
    "database",
    "download",
    "error",
    "external-link",
    "eye",
    "eye-off",
    "film",
    "filters",
    "folder",
    "fullscreen",
    "fullscreen-exit",
    "grid",
    "grip",
    "heart",
    "history",
    "info",
    "key",
    "keyboard",
    "layers",
    "library",
    "menu",
    "minus",
    "monitor-play",
    "more",
    "pause",
    "play",
    "plugs",
    "plus",
    "power",
    "refresh",
    "search",
    "seek-back",
    "seek-forward",
    "settings",
    "skip-back",
    "skip-forward",
    "sort",
    "sparkle",
    "star",
    "stop",
    "subtitles",
    "timer",
    "transfers",
    "tv",
    "user",
    "volume",
    "volume-muted",
    "warning",
    "window-maximize",
    "window-restore",
    "zap",
}

const LOGO: &[u8] = include_bytes!("../../../assets/tmdb-logo.svg");
/// Service logos for the Settings rows, full colour: draw them with `img(..)`,
/// which keeps their colours (`svg()` would tint them one colour).
pub const LOGO_CINEMETA: &str = "kinema/logos/cinemeta.svg";
pub const LOGO_TMDB: &str = "kinema/logos/tmdb-square.svg";
pub const LOGO_REAL_DEBRID: &str = "kinema/logos/rd.svg";
pub const LOGO_ALLDEBRID: &str = "kinema/logos/ad.svg";
pub const LOGO_OPENSUBTITLES: &str = "kinema/logos/os.svg";
const SERVICE_LOGOS: [(&str, &[u8]); 5] = [
    (
        LOGO_CINEMETA,
        include_bytes!("../../../assets/logos/cinemeta.svg"),
    ),
    (
        LOGO_TMDB,
        include_bytes!("../../../assets/logos/tmdb-square.svg"),
    ),
    (
        LOGO_REAL_DEBRID,
        include_bytes!("../../../assets/logos/rd.svg"),
    ),
    (
        LOGO_ALLDEBRID,
        include_bytes!("../../../assets/logos/ad.svg"),
    ),
    (
        LOGO_OPENSUBTITLES,
        include_bytes!("../../../assets/logos/os.svg"),
    ),
];
/// The spinner: a quarter arc (rotated as a sprite) over its track ring.
pub const SPINNER_ARC: &str = "kinema/spinner-arc.svg";
pub const SPINNER_TRACK: &str = "kinema/spinner-track.svg";
/// The Kinema mark (the k-play glyph, one colour), tinted by the caller.
pub const LOGO_MARK: &str = "kinema/logo-mark.svg";
const MOTION: [(&str, &[u8]); 3] = [
    (
        LOGO_MARK,
        include_bytes!("../../../assets/brand/dev.tlmtech.kinema-symbolic.svg"),
    ),
    (
        SPINNER_ARC,
        include_bytes!("../../../assets/motion/spinner-arc.svg"),
    ),
    (
        SPINNER_TRACK,
        include_bytes!("../../../assets/motion/spinner-track.svg"),
    ),
];
/// The Lamp faces: Mona Sans (UI), Archivo Condensed and Expanded (display)
/// and JetBrains Mono. Static instances, because GPUI ignores variable axes.
const FONTS: [&[u8]; 9] = [
    include_bytes!("../../../assets/fonts/MonaSans-Regular.ttf"),
    include_bytes!("../../../assets/fonts/MonaSans-Medium.ttf"),
    include_bytes!("../../../assets/fonts/MonaSans-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/MonaSans-Bold.ttf"),
    include_bytes!("../../../assets/fonts/ArchivoCondensed-ExtraBold.ttf"),
    include_bytes!("../../../assets/fonts/ArchivoCondensed-Heavy.ttf"),
    include_bytes!("../../../assets/fonts/ArchivoExpanded-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf"),
];

/// The complete asset source for v3 windows; unknown paths are not delegated.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let bytes = if path == "kinema/tmdb-logo.svg" {
            Some(LOGO)
        } else if let Some((_, bytes)) = MOTION
            .iter()
            .chain(SERVICE_LOGOS.iter())
            .find(|(name, _)| *name == path)
        {
            Some(*bytes)
        } else {
            ICONS
                .iter()
                .find(|(name, _)| *name == path)
                .map(|(_, bytes)| *bytes)
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(match path {
            "icons" | "icons/" => ICONS.iter().map(|(name, _)| (*name).into()).collect(),
            _ => Vec::new(),
        })
    }
}

/// A bundled-font registration failure. UI startup may continue with platform fallback.
#[derive(Debug)]
pub struct FontRegistrationError(String);

impl fmt::Display for FontRegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FontRegistrationError {}

/// Register the bundled faces. Failures are logged once per process.
///
/// Registration is intentionally not process-cached: each App owns its text system.
pub fn register_fonts(cx: &mut App) -> Result<(), FontRegistrationError> {
    static LOG_FAILURE: Once = Once::new();
    cx.text_system()
        .add_fonts(FONTS.into_iter().map(Cow::Borrowed).collect())
        .map_err(|error| {
            LOG_FAILURE.call_once(|| {
                tracing::warn!(%error, "Bundled font registration failed; using platform fallback");
            });
            FontRegistrationError(error.to_string())
        })
}

/// Initialize the bundled fonts and theme tokens; font failures do not prevent startup.
pub fn init(cx: &mut App) {
    let _ = register_fonts(cx);
    crate::ui::theme::init(cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::primitives::icon::IconName;

    #[test]
    fn every_icon_in_every_style_loads_and_is_listed() -> gpui::Result<()> {
        let listing = Assets.list("icons/")?;
        assert_eq!(listing.len(), GLYPHS.len() * 6);
        assert_eq!(IconName::ALL.len(), GLYPHS.len(), "one IconName per glyph");
        for icon in IconName::ALL {
            assert!(GLYPHS.contains(&icon.glyph()), "{icon:?}");
            for path in icon.paths() {
                assert!(
                    matches!(Assets.load(&path)?, Some(bytes) if bytes.starts_with(b"<svg")),
                    "{path}"
                );
                assert!(listing.contains(&path), "{path}");
            }
        }
        assert_eq!(Assets.list("icons")?, listing);
        Ok(())
    }

    #[test]
    fn logo_loads_and_unknown_paths_are_empty() -> gpui::Result<()> {
        for path in [
            "kinema/tmdb-logo.svg",
            SPINNER_ARC,
            SPINNER_TRACK,
            LOGO_MARK,
            LOGO_CINEMETA,
            LOGO_TMDB,
            LOGO_REAL_DEBRID,
            LOGO_ALLDEBRID,
            LOGO_OPENSUBTITLES,
        ] {
            assert!(
                matches!(Assets.load(path)?, Some(bytes) if bytes.windows(4).any(|w| w == b"<svg")),
                "{path}"
            );
        }
        for path in [
            "kinema/missing.svg",
            "icons/missing.svg",
            "fonts/MonaSans-Regular.ttf",
            "icons/search.svg",
            "",
        ] {
            assert!(Assets.load(path)?.is_none(), "{path}");
            assert!(Assets.list(path)?.is_empty(), "{path}");
        }
        Ok(())
    }

    #[test]
    fn fonts_are_nonempty_truetype_faces() {
        for bytes in FONTS {
            assert!(bytes.len() > 12);
            assert_eq!(&bytes[..4], b"\x00\x01\x00\x00");
        }
    }
}
