//! Lamp typography: families, the [`TextRole`] ramp, [`Weight`] and [`TypeExt`].
//!
//! - **Mona Sans** for everything you read (static 400/500/600/700).
//! - **Archivo Condensed** (800, Heavy 850) for titles over artwork: `Hero`
//!   and `Display`.
//! - **Archivo Expanded** (650) for overlines and quality badges. GPUI has no
//!   letter-spacing, so the expanded width stands in for tracking.
//! - **JetBrains Mono** (400/500) for paths, codes and keycaps.
//!
//! GPUI has no text-transform either: `Hero` and `Overline` are set in
//! capitals, so pass their text through [`caps`].
//!
//! Order matters when chaining: `.text(role)` sets family, size, line height
//! and the role's weight, so apply `.weight(..)` / `.mono()` / `.tabular()`
//! afterwards. Every bundled face supports `tnum`.

use std::sync::Arc;

use gpui::{FontFeatures, FontWeight, Pixels, SharedString, Styled, px};

use super::Metrics;

pub const UI_FAMILY: &str = "Mona Sans";
pub const DISPLAY_FAMILY: &str = "Archivo Condensed";
pub const WIDE_FAMILY: &str = "Archivo Expanded";
pub const MONO_FAMILY: &str = "JetBrains Mono";

/// One step of the type ramp. Colors are not part of a role; the board's
/// defaults are noted per variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Display 850, 64/60, capitals: the title over a hero backdrop.
    Hero,
    /// Display 800, 40/42: page and detail titles.
    Display,
    /// UI 700, 22/28: section headlines, sheet and dialog titles.
    Headline,
    /// UI 600, 15/20: card, row and group titles.
    Title,
    /// UI 400, 15/23: synopsis and long prose (ink 2).
    BodyLg,
    /// UI 400, 13/19: the default reading size (ink 2).
    Body,
    /// UI 400, 12/16: dense meta lines and field hints.
    BodySm,
    /// UI 500, 12/16: buttons, field labels, chips.
    Label,
    /// UI 500, 11/14: captions and facts (ink 3).
    Caption,
    /// Wide 650, 10.5/13, capitals: overlines and quality badges (ink 3).
    Overline,
    /// Mono 400, 12/16: paths, file names and codes.
    Mono,
}

/// Resolved type: what `.text(..)` applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeSpec {
    pub family: &'static str,
    pub size: Pixels,
    pub line_height: Pixels,
    pub weight: FontWeight,
}

/// Lines `text` wraps to at `width` in `role` (paragraph breaks count).
/// For deciding whether a clamp hides anything, e.g. whether More/Less is
/// needed; uses GPUI's own wrapper, so it matches the rendered text.
pub fn wrapped_lines(cx: &gpui::App, role: TextRole, text: &str, width: Pixels) -> usize {
    let spec = role.spec();
    let font = gpui::Font {
        family: spec.family.into(),
        weight: spec.weight,
        ..gpui::font(spec.family)
    };
    let mut wrapper = cx.text_system().line_wrapper(font, spec.size);
    text.split('\n')
        .map(|line| {
            let fragments = [gpui::LineFragment::text(line)];
            1 + wrapper
                .wrap_line(&fragments, width, gpui::IndentAdjustment::NoIndent)
                .count()
        })
        .sum()
}

/// How much one `Metrics::type_step` grows every role (TV couch distance).
const STEP_SCALE: f32 = 1.25;

impl TextRole {
    pub const ALL: [TextRole; 11] = [
        Self::Hero,
        Self::Display,
        Self::Headline,
        Self::Title,
        Self::BodyLg,
        Self::Body,
        Self::BodySm,
        Self::Label,
        Self::Caption,
        Self::Overline,
        Self::Mono,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Hero => "Hero",
            Self::Display => "Display",
            Self::Headline => "Headline",
            Self::Title => "Title",
            Self::BodyLg => "BodyLg",
            Self::Body => "Body",
            Self::BodySm => "BodySm",
            Self::Label => "Label",
            Self::Caption => "Caption",
            Self::Overline => "Overline",
            Self::Mono => "Mono",
        }
    }

    /// The role at pointer and touch density.
    pub const fn spec(self) -> TypeSpec {
        let (family, size, line_height, weight) = match self {
            Self::Hero => (DISPLAY_FAMILY, 64.0, 60.0, 850.0),
            Self::Display => (DISPLAY_FAMILY, 40.0, 42.0, 800.0),
            Self::Headline => (UI_FAMILY, 22.0, 28.0, 700.0),
            Self::Title => (UI_FAMILY, 15.0, 20.0, 600.0),
            Self::BodyLg => (UI_FAMILY, 15.0, 23.0, 400.0),
            Self::Body => (UI_FAMILY, 13.0, 19.0, 400.0),
            Self::BodySm => (UI_FAMILY, 12.0, 16.0, 400.0),
            Self::Label => (UI_FAMILY, 12.0, 16.0, 500.0),
            Self::Caption => (UI_FAMILY, 11.0, 14.0, 500.0),
            Self::Overline => (WIDE_FAMILY, 10.5, 13.0, 650.0),
            Self::Mono => (MONO_FAMILY, 12.0, 16.0, 400.0),
        };
        TypeSpec {
            family,
            size: px(size),
            line_height: px(line_height),
            weight: FontWeight(weight),
        }
    }

    /// The role after `step` density type steps: size and line height grow by
    /// a quarter per step, rounded to whole pixels.
    pub fn stepped(self, step: u8) -> TypeSpec {
        let spec = self.spec();
        if step == 0 {
            return spec;
        }
        let scale = STEP_SCALE.powi(i32::from(step));
        let grow = |value: Pixels| px((f32::from(value) * scale).round());
        TypeSpec {
            size: grow(spec.size),
            line_height: grow(spec.line_height),
            ..spec
        }
    }

    /// Set in capitals ([`caps`]).
    pub const fn is_caps(self) -> bool {
        matches!(self, Self::Hero | Self::Overline)
    }

    pub const fn size(self) -> Pixels {
        self.spec().size
    }

    pub const fn line_height(self) -> Pixels {
        self.spec().line_height
    }
}

/// Text for a capitals role (`Hero`, `Overline`): GPUI has no text-transform.
pub fn caps(text: impl AsRef<str>) -> SharedString {
    text.as_ref().to_uppercase().into()
}

/// UI weights for `.weight(..)` overrides. Display weights belong to their roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}

impl Weight {
    pub const fn value(self) -> FontWeight {
        FontWeight(match self {
            Self::Regular => 400.0,
            Self::Medium => 500.0,
            Self::Semibold => 600.0,
            Self::Bold => 700.0,
        })
    }
}

pub trait TypeExt: Styled + Sized {
    /// Apply a role at the base step (pointer and touch).
    fn text(self, role: TextRole) -> Self {
        self.type_spec(role.spec())
    }
    /// Apply a role at the density's `type_step` (TV grows the ramp). Prefer
    /// this in components that already read `theme::metrics(cx)`.
    fn text_at(self, role: TextRole, metrics: &Metrics) -> Self {
        self.type_spec(role.stepped(metrics.type_step))
    }
    fn type_spec(self, spec: TypeSpec) -> Self {
        self.font_family(spec.family)
            .text_size(spec.size)
            .line_height(spec.line_height)
            .font_weight(spec.weight)
    }
    fn weight(self, weight: Weight) -> Self {
        self.font_weight(weight.value())
    }
    /// Monospace family (keeps the role's size).
    fn mono(self) -> Self {
        self.font_family(MONO_FAMILY)
    }
    /// Tabular figures (`tnum`) so changing numbers do not jitter.
    fn tabular(self) -> Self {
        self.font_features(FontFeatures(Arc::new(vec![("tnum".to_string(), 1)])))
    }
    /// Wrap to at most `lines` lines and end the last with an ellipsis. Plain
    /// `line_clamp` without an ellipsis leaves the remainder of the text on
    /// the final line, unwrapped and clipped mid-word at the container edge.
    fn clamp_lines(self, lines: usize) -> Self {
        self.line_clamp(lines).text_ellipsis()
    }
}

impl<T: Styled + Sized> TypeExt for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::div;

    #[test]
    fn clamped_text_always_ends_with_an_ellipsis() {
        let mut el = div().clamp_lines(3);
        let text = &el.style().text;
        assert_eq!(text.line_clamp, Some(3));
        assert!(text.text_overflow.is_some());
    }

    #[test]
    fn ramp_matches_the_board() {
        let want = [
            (TextRole::Hero, DISPLAY_FAMILY, 64.0, 60.0, 850.0),
            (TextRole::Display, DISPLAY_FAMILY, 40.0, 42.0, 800.0),
            (TextRole::Headline, UI_FAMILY, 22.0, 28.0, 700.0),
            (TextRole::Title, UI_FAMILY, 15.0, 20.0, 600.0),
            (TextRole::BodyLg, UI_FAMILY, 15.0, 23.0, 400.0),
            (TextRole::Body, UI_FAMILY, 13.0, 19.0, 400.0),
            (TextRole::BodySm, UI_FAMILY, 12.0, 16.0, 400.0),
            (TextRole::Label, UI_FAMILY, 12.0, 16.0, 500.0),
            (TextRole::Caption, UI_FAMILY, 11.0, 14.0, 500.0),
            (TextRole::Overline, WIDE_FAMILY, 10.5, 13.0, 650.0),
            (TextRole::Mono, MONO_FAMILY, 12.0, 16.0, 400.0),
        ];
        assert_eq!(want.len(), TextRole::ALL.len());
        for (role, family, size, line, weight) in want {
            let spec = role.spec();
            assert_eq!(spec.family, family, "{role:?}");
            assert_eq!(
                (spec.size, spec.line_height),
                (px(size), px(line)),
                "{role:?}"
            );
            assert_eq!(spec.weight, FontWeight(weight), "{role:?}");
        }
        assert!(TextRole::Hero.is_caps() && TextRole::Overline.is_caps());
        assert!(!TextRole::Display.is_caps());
    }

    #[test]
    fn a_type_step_grows_size_and_line_height_only() {
        assert_eq!(TextRole::Body.stepped(0), TextRole::Body.spec());
        let tv = TextRole::Body.stepped(1);
        assert_eq!((tv.size, tv.line_height), (px(16.0), px(24.0)));
        assert_eq!(tv.weight, TextRole::Body.spec().weight);
        assert_eq!(tv.family, UI_FAMILY);
        let tv = TextRole::Caption.stepped(Metrics::tv().type_step);
        assert_eq!(tv.size, px(14.0));
    }

    #[test]
    fn text_applies_the_whole_role() {
        let mut el = div().text(TextRole::Overline);
        let text = &el.style().text;
        assert_eq!(
            text.font_family.as_ref().map(|f| f.as_ref()),
            Some(WIDE_FAMILY)
        );
        assert_eq!(text.font_weight, Some(FontWeight(650.0)));
        assert_eq!(caps("New season"), SharedString::from("NEW SEASON"));
    }

    #[test]
    fn tabular_sets_tnum() {
        let mut el = div().tabular();
        let Some(features) = el.style().text.font_features.clone() else {
            panic!("tabular() must set font features");
        };
        assert_eq!(features.tag_value_list(), &[("tnum".to_string(), 1)]);
    }
}
