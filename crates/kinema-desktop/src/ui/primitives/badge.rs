//! Compact, non-interactive labels: technical metadata (quality, HDR, codec),
//! status and the rating chip.
//!
//! Lamp: badges are text first and never outlined. Labels are set in the
//! wide display face as capitals ([`TextRole::Overline`]) on a `surface_3`
//! chip; status tones are a 10 % wash of their colour with a filled glyph
//! ([`Badge::status`]). The rating chip is the UI face with the star glyph.
//!
//! One `Badge` with tones `Neutral | Primary | Success | Warning | Destructive |
//! OnArt`. `strong(true)` raises a neutral badge to `surface_4` with
//! foreground ink. Over artwork a badge keeps its tone's dark-palette ink on
//! the dark `art_chip` backing. Absent ratings produce no element.
//!
//! Rating chip variants: both are a filled star; IMDb is gold (`rating`) and
//! TMDB is blue (`rating_tmdb`). The score text is the same in both; the
//! accessible label names the source.
//!
//! Accessibility: badges are static text, not focusable and not interactive.
//! Their text is the accessible content; tone is never the only carrier of
//! meaning, so pair status tones with a meaningful label (or an icon).
use gpui::{prelude::*, *};
use kinema_core::catalog::{CardScore, ScoreSource};

use crate::{
    ui::primitives::Icon,
    ui::primitives::{IconName, IconStyle},
    ui::theme::typography::{TextRole, TypeExt, Weight, caps},
    ui::theme::{Palette, layout::controls::BADGE_GLYPH, metrics, opacity, palette, radius, space},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeTone {
    #[default]
    Neutral,
    Primary,
    Success,
    Warning,
    Destructive,
    /// Neutral ink on the dark artwork chip, whatever the theme.
    OnArt,
}

/// Invalid or unknown scores are absent, but a known zero is displayed.
pub fn format_rating(score: Option<f32>) -> Option<String> {
    score
        .filter(|s| s.is_finite())
        .map(|s| format!("{:.1}", s.clamp(0.0, 10.0)))
}

/// `(fill, ink)` over artwork: the tone's dark-palette ink on the dark chip.
fn over_art_colors(tone: BadgeTone, strong: bool) -> (Hsla, Hsla) {
    let dark = Palette::dark();
    (dark.art_chip, colors(tone, strong, &dark).1)
}

/// `(fill, ink)` for a tone. Fills are translucent so they sit on any surface.
fn colors(tone: BadgeTone, strong: bool, p: &Palette) -> (Hsla, Hsla) {
    match tone {
        BadgeTone::Neutral | BadgeTone::OnArt if strong => (p.surface_4, p.ink_1),
        BadgeTone::Neutral | BadgeTone::OnArt => (p.surface_3, p.ink_2),
        BadgeTone::Primary => (p.accent_wash, p.accent_text),
        BadgeTone::Success => (p.ok.opacity(opacity::STATUS_WASH), p.ok),
        BadgeTone::Warning => (p.warn.opacity(opacity::STATUS_WASH), p.warn),
        BadgeTone::Destructive => (p.err.opacity(opacity::STATUS_WASH), p.err),
    }
}

/// The filled glyph a status tone carries, so colour is never the only cue.
pub fn status_icon(tone: BadgeTone) -> Option<IconName> {
    match tone {
        BadgeTone::Success => Some(IconName::CircleCheck),
        BadgeTone::Warning => Some(IconName::Warning),
        BadgeTone::Destructive => Some(IconName::Error),
        BadgeTone::Primary => Some(IconName::Zap),
        BadgeTone::Neutral | BadgeTone::OnArt => None,
    }
}

/// The filled star per source: gold for IMDb, blue for TMDB.
pub fn rating_star(source: ScoreSource, over_art: bool, p: &Palette) -> Icon {
    let star = Icon::new(IconName::Star);
    match (source, over_art) {
        (ScoreSource::Imdb, false) => star.style(IconStyle::Fill).color(p.rating),
        (ScoreSource::Imdb, true) => star.style(IconStyle::Fill).color(p.rating_on_art),
        (ScoreSource::Tmdb, false) => star.style(IconStyle::Fill).color(p.rating_tmdb),
        (ScoreSource::Tmdb, true) => star.style(IconStyle::Fill).color(p.rating_tmdb_on_art),
    }
}

#[derive(Clone, Debug)]
enum Content {
    Text,
    /// A glyph alone; the host names it for screen readers.
    Glyph(IconName),
    /// `None` renders nothing.
    Rating(Option<(String, ScoreSource)>),
}

#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    tone: BadgeTone,
    icon: Option<IconName>,
    over_art: bool,
    strong: bool,
    content: Content,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: BadgeTone::Neutral,
            icon: None,
            over_art: false,
            strong: false,
            content: Content::Text,
        }
    }
    /// Star and score; absent for an invalid or unknown score. IMDb gets the
    /// filled gold star, TMDB the filled blue star.
    pub fn rating(score: Option<f32>, source: ScoreSource) -> Self {
        let mut badge = Self::new("");
        badge.content = Content::Rating(format_rating(score).map(|s| (s, source)));
        badge
    }
    /// The rating chip for a card score; absent without one.
    pub fn score(score: Option<CardScore>) -> Self {
        match score {
            Some(s) => Self::rating(Some(s.value), s.source),
            None => Self::rating(None, ScoreSource::Imdb),
        }
    }
    /// The series marker: the TV glyph of the kind control.
    pub fn series() -> Self {
        let mut badge = Self::new("");
        badge.content = Content::Glyph(IconName::Tv);
        badge
    }
    /// A quality label such as `1080P`.
    pub fn quality(text: impl Into<SharedString>) -> Self {
        Self::new(text)
    }
    /// A status: the tone's wash, its filled glyph and the label.
    pub fn status(label: impl Into<SharedString>, tone: BadgeTone) -> Self {
        let mut badge = Self::new(label).tone(tone);
        badge.icon = status_icon(tone);
        badge
    }
    pub fn tone(mut self, tone: BadgeTone) -> Self {
        self.tone = tone;
        self.over_art |= tone == BadgeTone::OnArt;
        self
    }
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Raised neutral look: hover fill with foreground ink.
    pub fn strong(mut self, strong: bool) -> Self {
        self.strong = strong;
        self
    }
    /// Dark backing chip and dark-palette ink regardless of theme, for badges
    /// drawn over artwork.
    pub fn over_art(mut self, over_art: bool) -> Self {
        self.over_art = over_art;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let art = Palette::dark();
        let (fill, mut ink) = if self.over_art {
            over_art_colors(self.tone, self.strong)
        } else {
            colors(self.tone, self.strong, &p)
        };
        let mut source = ScoreSource::Imdb;
        let (label, rating): (SharedString, bool) = match self.content {
            Content::Text => (caps(&self.label), false),
            Content::Glyph(icon) => {
                return div()
                    .h(metrics(cx).chip)
                    .flex_none()
                    .flex()
                    .items_center()
                    .px(space::S6)
                    .rounded(radius::CHIP)
                    .bg(fill)
                    .child(Icon::new(icon).size(BADGE_GLYPH).color(ink))
                    .into_any_element();
            }
            Content::Rating(None) => return Empty.into_any_element(),
            Content::Rating(Some((score, src))) => {
                source = src;
                ink = if self.over_art { art.ink_1 } else { p.ink_1 };
                (score.into(), true)
            }
        };
        div()
            .h(metrics(cx).chip)
            .flex_none()
            .flex()
            .items_center()
            .gap(space::S4)
            .px(space::S6)
            .rounded(radius::CHIP)
            .bg(fill)
            .text_color(ink)
            .map(|el| {
                if rating {
                    el.text(TextRole::Label).weight(Weight::Semibold).tabular()
                } else {
                    el.text(TextRole::Overline)
                }
            })
            .when(rating, |el| {
                el.child(rating_star(source, self.over_art, &p).size(BADGE_GLYPH))
            })
            .when_some(self.icon, |el, icon| {
                el.child(
                    Icon::new(icon)
                        .style(IconStyle::Fill)
                        .size(BADGE_GLYPH)
                        .color(ink),
                )
            })
            .child(label)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{BadgeTone, Hsla, Palette, Rgba, colors, format_rating, over_art_colors};
    use ::core::prelude::v1::test;

    const TONES: [BadgeTone; 6] = [
        BadgeTone::Neutral,
        BadgeTone::Primary,
        BadgeTone::Success,
        BadgeTone::Warning,
        BadgeTone::Destructive,
        BadgeTone::OnArt,
    ];

    fn luminance(c: Hsla) -> f32 {
        let c: Rgba = c.into();
        let lin = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_tone_is_legible_on_surfaces_in_both_themes() {
        for p in [Palette::dark(), Palette::light()] {
            for surface in [p.canvas, p.surface_1, p.surface_2] {
                for tone in TONES {
                    for strong in [false, true] {
                        let (fill, ink) = colors(tone, strong, &p);
                        let ratio = contrast(surface.blend(fill), ink);
                        assert!(ratio >= 4.5, "{tone:?} strong={strong} {ratio:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn over_art_badges_are_legible_on_dark_art_in_any_theme() {
        let canvas = Palette::dark().canvas;
        for tone in TONES {
            for strong in [false, true] {
                let (fill, ink) = over_art_colors(tone, strong);
                assert!(contrast(canvas.blend(fill), ink) >= 4.5, "{tone:?}");
            }
        }
    }

    #[test]
    fn tmdb_star_is_distinct_and_legible_in_both_themes() {
        use super::{ScoreSource, rating_star};
        for p in [Palette::dark(), Palette::light()] {
            assert_ne!(p.rating_tmdb, p.rating);
            for surface in [p.canvas, p.surface_1, p.surface_2] {
                assert!(contrast(surface, p.rating_tmdb) >= 3.0, "{surface:?}");
            }
            assert!(contrast(Palette::dark().art_chip, p.rating_tmdb_on_art) >= 3.0);
        }
        let p = Palette::dark();
        let _ = (
            rating_star(ScoreSource::Imdb, false, &p),
            rating_star(ScoreSource::Tmdb, true, &p),
        );
    }

    #[test]
    fn rating_distinguishes_zero_from_unknown() {
        assert_eq!(format_rating(None), None);
        assert_eq!(format_rating(Some(0.0)).as_deref(), Some("0.0"));
        assert_eq!(format_rating(Some(8.14)).as_deref(), Some("8.1"));
        assert_eq!(format_rating(Some(f32::NAN)), None);
        assert_eq!(format_rating(Some(99.0)).as_deref(), Some("10.0"));
    }

    #[test]
    fn on_art_tone_implies_the_dark_chip() {
        assert!(super::Badge::new("x").tone(BadgeTone::OnArt).over_art);
        assert!(!super::Badge::new("x").tone(BadgeTone::Primary).over_art);
    }
}
