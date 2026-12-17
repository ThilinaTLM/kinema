//! Icon tokens: the size buckets and the stroke weight chosen per size and
//! density. Phosphor-based glyphs are filled outlines whose stroke does not
//! scale linearly, so the weight is picked per size instead of drawn thinner
//! or thicker by the renderer.

use gpui::{Pixels, px};

use super::{Density, Metrics};

/// Icon size buckets. `Metrics::icon` picks the density's default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconSize {
    /// 12: inline in badges and captions.
    Xs,
    /// 16: the pointer default.
    Sm,
    /// 20: the touch default.
    Md,
    /// 24: the TV default.
    Lg,
    /// 32: empty states and heroes.
    Xl,
}

impl IconSize {
    pub const ALL: [IconSize; 5] = [Self::Xs, Self::Sm, Self::Md, Self::Lg, Self::Xl];

    pub const fn px(self) -> Pixels {
        px(match self {
            Self::Xs => 12.0,
            Self::Sm => 16.0,
            Self::Md => 20.0,
            Self::Lg => 24.0,
            Self::Xl => 32.0,
        })
    }
}

impl From<IconSize> for Pixels {
    fn from(size: IconSize) -> Self {
        size.px()
    }
}

/// Stroke weight of a glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconWeight {
    Light,
    #[default]
    Regular,
    Bold,
}

impl IconWeight {
    pub const ALL: [IconWeight; 3] = [Self::Light, Self::Regular, Self::Bold];

    /// Asset file infix (`<glyph>.<infix>.svg`).
    pub const fn file(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Regular => "regular",
            Self::Bold => "bold",
        }
    }

    /// The weight for a glyph drawn at `size` under `metrics`: TV draws Bold
    /// below 32 px; elsewhere small glyphs (≤ 13 px) go Bold so their strokes
    /// stay above a pixel, large ones (≥ 32 px) go Light, the rest Regular.
    pub fn for_size(size: Pixels, metrics: &Metrics) -> Self {
        let size = f32::from(size);
        if size >= f32::from(IconSize::Xl.px()) {
            Self::Light
        } else if metrics.density == Density::Tv || size <= SMALL_MAX {
            Self::Bold
        } else {
            metrics.icon_weight
        }
    }
}

/// Largest size (px) that still draws Bold at pointer and touch density.
const SMALL_MAX: f32 = 13.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_defaults_follow_the_design_language() {
        for (metrics, size, weight) in [
            (Metrics::pointer(), IconSize::Sm, IconWeight::Regular),
            (Metrics::touch(), IconSize::Md, IconWeight::Regular),
            (Metrics::tv(), IconSize::Lg, IconWeight::Bold),
        ] {
            assert_eq!(metrics.icon, size.px());
            assert_eq!(IconWeight::for_size(metrics.icon, &metrics), weight);
        }
    }

    #[test]
    fn weight_follows_the_size_bucket() {
        let m = Metrics::pointer();
        assert_eq!(
            IconWeight::for_size(IconSize::Xs.px(), &m),
            IconWeight::Bold
        );
        assert_eq!(IconWeight::for_size(px(14.0), &m), IconWeight::Regular);
        assert_eq!(
            IconWeight::for_size(IconSize::Xl.px(), &m),
            IconWeight::Light
        );
        assert_eq!(
            IconWeight::for_size(IconSize::Xl.px(), &Metrics::tv()),
            IconWeight::Light
        );
        let sizes = IconSize::ALL.map(IconSize::px);
        assert!(sizes.windows(2).all(|w| w[0] < w[1]));
    }
}
