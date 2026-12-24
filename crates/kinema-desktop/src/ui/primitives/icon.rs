//! Lamp icons: Kinema's Phosphor-based glyph set (MIT), served by
//! [`super::assets::Assets`] as `icons/<glyph>.<style>.svg`.
//!
//! - **Weight** ([`IconWeight`]) follows the size and density unless set:
//!   pointer 16 Regular, touch 20 Regular, TV 24 Bold; tiny glyphs go Bold
//!   and 32 px ones Light (`IconWeight::for_size`).
//! - **Style** ([`IconStyle`]): `Outline` is the default; `Fill` marks an
//!   "on" state (saved, watched, the playing tab) and the transport glyphs;
//!   `Duotone` is for empty states only. For line glyphs (arrows, carets,
//!   check, close, plus, minus, more, menu, fullscreen) Phosphor's Fill is a
//!   boxed tile, so never use it as their "on" state.
//!
//! GPUI rasterizes each SVG into one alpha mask tinted with `text_color`.
//! Duotone is therefore two stacked masks: the back shape at
//! [`opacity::DUOTONE`] under the outline, both in the icon's color.

use gpui::{
    AnyElement, App, Hsla, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Styled,
    Transformation, Window, div, svg,
};

use crate::ui::theme::{self, opacity};
pub use crate::ui::theme::{IconSize, IconWeight};

/// How a glyph is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconStyle {
    /// Strokes at the icon's weight.
    #[default]
    Outline,
    /// The solid glyph: "on" states and transport controls.
    Fill,
    /// Two layers (a translucent body under the outline): empty states.
    Duotone,
}

macro_rules! icon_names {
    ($($variant:ident => $glyph:literal $(, $style:ident)?;)+) => {
        /// Every glyph of the Lamp set. Add a variant only together with its
        /// SVGs (`packaging/generate-lamp-icons.py`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IconName {
            $($variant,)+
        }

        impl IconName {
            pub const ALL: &'static [IconName] = &[$(IconName::$variant,)+];

            /// Glyph name in `assets/icons-lamp`.
            pub const fn glyph(self) -> &'static str {
                match self {
                    $(IconName::$variant => $glyph,)+
                }
            }

            /// The style used when the caller sets none.
            pub const fn default_style(self) -> IconStyle {
                match self {
                    $($(IconName::$variant => IconStyle::$style,)?)+
                    #[allow(unreachable_patterns)]
                    _ => IconStyle::Outline,
                }
            }
        }
    };
}

icon_names! {
    Appearance => "appearance";
    ArrowLeft => "arrow-left";
    ArrowUp => "arrow-up";
    Bell => "bell";
    Bookmark => "bookmark";
    ChevronDown => "caret-down";
    ChevronLeft => "caret-left";
    ChevronRight => "caret-right";
    ChevronUp => "caret-up";
    Check => "check";
    CircleCheck => "check-circle";
    Circle => "circle";
    CircleDot => "circle-dot";
    Close => "close";
    CloudDownload => "cloud-download";
    Compass => "compass";
    Copy => "copy";
    Database => "database";
    Download => "download";
    Error => "error";
    ExternalLink => "external-link";
    Eye => "eye";
    EyeOff => "eye-off";
    Film => "film";
    Filters => "filters";
    Folder => "folder";
    Fullscreen => "fullscreen";
    ExitFullscreen => "fullscreen-exit";
    Grid => "grid";
    Grip => "grip";
    Heart => "heart";
    History => "history";
    Info => "info";
    Key => "key";
    Keyboard => "keyboard";
    Layers => "layers";
    Library => "library";
    Menu => "menu";
    Minus => "minus";
    MonitorPlay => "monitor-play";
    MoreHorizontal => "more";
    Pause => "pause", Fill;
    Play => "play", Fill;
    Plugs => "plugs";
    Plus => "plus";
    Power => "power";
    Refresh => "refresh";
    Search => "search";
    SeekBack => "seek-back";
    SeekForward => "seek-forward";
    Settings => "settings";
    SkipBack => "skip-back", Fill;
    SkipForward => "skip-forward", Fill;
    Sort => "sort";
    Sparkle => "sparkle";
    Star => "star";
    Stop => "stop", Fill;
    Subtitles => "subtitles";
    Timer => "timer";
    Transfers => "transfers";
    Tv => "tv";
    User => "user";
    Volume => "volume";
    VolumeMuted => "volume-muted";
    Warning => "warning";
    WindowMaximize => "window-maximize";
    WindowRestore => "window-restore";
    Zap => "zap";
}

impl IconName {
    /// Asset path of this glyph drawn in `style` at `weight`. Duotone returns
    /// the outline layer; see [`IconName::duotone_back`].
    pub fn path(self, style: IconStyle, weight: IconWeight) -> SharedString {
        let variant = match style {
            IconStyle::Outline => weight.file(),
            IconStyle::Fill => "fill",
            IconStyle::Duotone => "duotone-fg",
        };
        format!("icons/{}.{variant}.svg", self.glyph()).into()
    }

    /// Whether the Fill style reads as this glyph's "on" state. Line glyphs
    /// (arrows, carets, check, close, plus, minus, more, menu, fullscreen)
    /// fill as a boxed tile instead, so they keep their outline when on.
    pub const fn fills_when_on(self) -> bool {
        !matches!(
            self,
            IconName::ArrowLeft
                | IconName::ArrowUp
                | IconName::ChevronDown
                | IconName::ChevronLeft
                | IconName::ChevronRight
                | IconName::ChevronUp
                | IconName::Check
                | IconName::Close
                | IconName::Plus
                | IconName::Minus
                | IconName::MoreHorizontal
                | IconName::Menu
                | IconName::Fullscreen
                | IconName::ExitFullscreen
        )
    }

    /// The translucent back layer of the duotone style.
    pub fn duotone_back(self) -> SharedString {
        format!("icons/{}.duotone-bg.svg", self.glyph()).into()
    }

    /// Every asset path of this glyph (all weights and styles).
    pub fn paths(self) -> Vec<SharedString> {
        let mut paths: Vec<SharedString> = IconWeight::ALL
            .into_iter()
            .map(|weight| self.path(IconStyle::Outline, weight))
            .collect();
        paths.push(self.path(IconStyle::Fill, IconWeight::Regular));
        paths.push(self.path(IconStyle::Duotone, IconWeight::Regular));
        paths.push(self.duotone_back());
        paths
    }
}

/// A tinted glyph.
#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    /// `None` is the density's `Metrics::icon`.
    size: Option<Pixels>,
    weight: Option<IconWeight>,
    style: Option<IconStyle>,
    color: Option<Hsla>,
    inherit: bool,
    scale: f32,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: None,
            weight: None,
            style: None,
            color: None,
            inherit: false,
            scale: 1.0,
        }
    }

    /// Square size: an [`IconSize`] bucket or a metric (`Metrics::icon_sm`).
    pub fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = Some(size.into());
        self
    }

    /// Override the weight picked for the size and density.
    pub fn weight(mut self, weight: IconWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    pub fn style(mut self, style: IconStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Filled when `on` (saved, watched, selected), else the glyph's default.
    pub fn filled(self, on: bool) -> Self {
        if on {
            self.style(IconStyle::Fill)
        } else {
            self
        }
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Take the surrounding text color (CSS `currentColor`), so the glyph
    /// follows a label whose ink animates (hover ink on ghost controls).
    pub fn inherit(mut self) -> Self {
        self.inherit = true;
        self
    }

    /// Scale the glyph about its center without changing its box (a check
    /// mark springing in). Sprite transform: no relayout.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = match (self.color, self.inherit) {
            (Some(color), _) => color,
            (None, true) => window.text_style().color,
            (None, false) => theme::palette(cx).ink_2,
        };
        let scale = self.scale;
        let metrics = theme::metrics(cx);
        let size = self.size.unwrap_or(metrics.icon);
        let weight = self
            .weight
            .unwrap_or_else(|| IconWeight::for_size(size, &metrics));
        let style = self.style.unwrap_or(self.name.default_style());
        let glyph = |path: SharedString| {
            let glyph = svg().path(path).size(size).flex_none().text_color(color);
            if scale == 1.0 {
                glyph
            } else {
                glyph.with_transformation(Transformation::scale(gpui::size(scale, scale)))
            }
        };
        let el: AnyElement = match style {
            IconStyle::Duotone => div()
                .relative()
                .size(size)
                .flex_none()
                .child(
                    glyph(self.name.duotone_back())
                        .absolute()
                        .text_color(color.opacity(opacity::DUOTONE)),
                )
                .child(glyph(self.name.path(style, weight)).absolute())
                .into_any_element(),
            _ => glyph(self.name.path(style, weight)).into_any_element(),
        };
        el
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_follow_the_asset_naming() {
        assert_eq!(
            IconName::Search.path(IconStyle::Outline, IconWeight::Regular),
            SharedString::from("icons/search.regular.svg")
        );
        assert_eq!(
            IconName::Bookmark.path(IconStyle::Fill, IconWeight::Bold),
            SharedString::from("icons/bookmark.fill.svg")
        );
        assert_eq!(
            IconName::Library.path(IconStyle::Duotone, IconWeight::Light),
            SharedString::from("icons/library.duotone-fg.svg")
        );
        assert_eq!(IconName::Play.default_style(), IconStyle::Fill);
        assert_eq!(IconName::Search.default_style(), IconStyle::Outline);
        assert_eq!(IconName::Bookmark.paths().len(), 6);
    }
}
