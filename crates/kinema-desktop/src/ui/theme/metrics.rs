//! Density-dependent component and page metrics: [`Density`], [`ControlSize`]
//! and [`Metrics`].
//!
//! Everything that sizes interactive or page chrome (control heights, rows,
//! chips, icons, hit targets, page insets, the title-bar header, the focus ring)
//! lives here rather than in [`super::size`], so a density change is one switch
//! read with `theme::metrics(cx)`. [`Metrics::pointer`] is the desktop look and
//! the only density the shipped app uses today.

use gpui::{Pixels, px};

use super::{
    icon::IconWeight,
    typography::{TextRole, TypeSpec},
};

/// How the user points at the UI. Chosen at runtime (never by compile
/// target): a desktop touchscreen or a tablet with a keyboard picks its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Density {
    /// Mouse and keyboard; compact desktop metrics.
    #[default]
    Pointer,
    /// Finger input: 48 px minimum targets.
    Touch,
    /// Remote control at couch distance: 48 px targets, larger type, an
    /// overscan-safe page inset.
    Tv,
}

impl Density {
    pub const ALL: [Density; 3] = [Self::Pointer, Self::Touch, Self::Tv];

    /// Lower-case name, as used by the design lab's `--density` flag.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pointer => "pointer",
            Self::Touch => "touch",
            Self::Tv => "tv",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|density| density.name() == name)
    }
}

/// Height step of a sizable control (buttons, segmented controls, inputs,
/// selects, header chips). Resolved to pixels by [`Metrics::control`]. Add a
/// variant only when a component needs a new step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ControlSize {
    /// Inline and form controls (pointer 28).
    Sm,
    /// Prominent and header controls (pointer 32).
    #[default]
    Md,
    /// Hero actions over artwork (pointer 40).
    Lg,
}

impl ControlSize {
    pub const ALL: [ControlSize; 3] = [Self::Sm, Self::Md, Self::Lg];
}

/// Horizontal and vertical page inset. TV insets differ per axis
/// (overscan-safe area); the other densities use one value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inset {
    pub x: Pixels,
    pub y: Pixels,
}

/// Vertical padding of the title-bar header around its control row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeaderPad {
    pub top: Pixels,
    pub bottom: Pixels,
}

/// Component and page metrics for one [`Density`]. Read the active one with
/// `theme::metrics(cx)`; never cache it across renders.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub density: Density,
    control_sm: Pixels,
    control_md: Pixels,
    control_lg: Pixels,
    /// Menu, settings and list row.
    pub row: Pixels,
    /// Menu row (denser than a list row on pointer).
    pub menu_row: Pixels,
    /// Two-line list row (title over meta).
    pub row_tall: Pixels,
    /// Chip and badge height (not a hit target).
    pub chip: Pixels,
    /// Default glyph.
    pub icon: Pixels,
    /// Compact glyph (player chrome, switch thumb).
    pub icon_sm: Pixels,
    /// Stroke weight of the default glyph (`IconWeight::for_size` refines it).
    pub icon_weight: IconWeight,
    /// Square icon-only button and its glyph slot.
    pub icon_target: Pixels,
    /// Smallest hit target an interactive element may have.
    pub min_target: Pixels,
    /// Main-window page inset (sides, and top/bottom of pages).
    pub page_inset: Inset,
    /// Title-bar header padding above and below its control row. TV keeps
    /// the overscan-safe inset above the controls.
    pub header_pad: HeaderPad,
    /// Focus-ring width.
    pub focus_ring: Pixels,
    /// Type steps applied to every [`TextRole`] (see [`Metrics::text`]).
    pub type_step: u8,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::pointer()
    }
}

impl Metrics {
    /// Desktop metrics; the values the app has always used.
    pub const fn pointer() -> Self {
        Self {
            density: Density::Pointer,
            control_sm: px(28.0),
            control_md: px(32.0),
            control_lg: px(40.0),
            row: px(32.0),
            menu_row: px(30.0),
            row_tall: px(56.0),
            chip: px(20.0),
            icon: px(16.0),
            icon_sm: px(14.0),
            icon_weight: IconWeight::Regular,
            icon_target: px(28.0),
            min_target: px(24.0),
            page_inset: Inset {
                x: px(20.0),
                y: px(20.0),
            },
            header_pad: HeaderPad {
                top: px(6.0),
                bottom: px(6.0),
            },
            focus_ring: px(2.0),
            type_step: 0,
        }
    }

    /// Finger metrics: every control and row reaches the 48 px minimum target
    /// (Material/Compose). `Sm` equals `Md` until hit areas can exceed the
    /// visual control. The page inset stays; size classes own margins.
    pub const fn touch() -> Self {
        Self {
            density: Density::Touch,
            control_sm: px(48.0),
            control_md: px(48.0),
            control_lg: px(48.0),
            row: px(48.0),
            menu_row: px(48.0),
            row_tall: px(72.0),
            chip: px(24.0),
            icon: px(20.0),
            icon_sm: px(16.0),
            icon_weight: IconWeight::Regular,
            icon_target: px(48.0),
            min_target: px(48.0),
            page_inset: Inset {
                x: px(20.0),
                y: px(20.0),
            },
            header_pad: HeaderPad {
                top: px(4.0),
                bottom: px(4.0),
            },
            focus_ring: px(2.0),
            type_step: 0,
        }
    }

    /// TV metrics: 48 px minimum targets, larger controls and rows, one type
    /// step up, and the Android TV overscan-safe inset (48 horizontal, 27
    /// vertical: 5 % of a 960×540 logical screen).
    pub const fn tv() -> Self {
        Self {
            density: Density::Tv,
            control_sm: px(48.0),
            control_md: px(56.0),
            control_lg: px(64.0),
            row: px(56.0),
            menu_row: px(56.0),
            row_tall: px(80.0),
            chip: px(24.0),
            icon: px(24.0),
            icon_sm: px(20.0),
            icon_weight: IconWeight::Bold,
            icon_target: px(48.0),
            min_target: px(48.0),
            page_inset: Inset {
                x: px(48.0),
                y: px(27.0),
            },
            header_pad: HeaderPad {
                top: px(27.0),
                bottom: px(8.0),
            },
            focus_ring: px(3.0),
            type_step: 1,
        }
    }

    pub const fn for_density(density: Density) -> Self {
        match density {
            Density::Pointer => Self::pointer(),
            Density::Touch => Self::touch(),
            Density::Tv => Self::tv(),
        }
    }

    /// Height of a control of `size`.
    pub const fn control(&self, size: ControlSize) -> Pixels {
        match size {
            ControlSize::Sm => self.control_sm,
            ControlSize::Md => self.control_md,
            ControlSize::Lg => self.control_lg,
        }
    }

    /// Every header control (chips, segmented, search, icon groups).
    pub const fn toolbar_control(&self) -> Pixels {
        self.control(ControlSize::Md)
    }

    /// Space above the header controls inside the title bar.
    pub fn toolbar_top(&self) -> Pixels {
        self.header_pad.top
    }

    /// The title-bar header: padding, one control row, padding. Pages are
    /// laid out below it, never under it.
    pub fn toolbar_height(&self) -> Pixels {
        self.header_pad.top + self.toolbar_control() + self.header_pad.bottom
    }

    /// Where page content starts inside the page area beneath the header.
    pub fn page_top(&self) -> Pixels {
        self.page_inset.y
    }

    /// `role` at this density's [`Metrics::type_step`]. Components that read
    /// the metrics apply it with `TypeExt::text_at`; `TypeExt::text` is the
    /// base step (pointer and touch).
    pub fn text(&self, role: TextRole) -> TypeSpec {
        role.stepped(self.type_step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_pins_the_desktop_values() {
        let m = Metrics::pointer();
        assert_eq!(m.control(ControlSize::Sm), px(28.0));
        assert_eq!(m.control(ControlSize::Md), px(32.0));
        assert_eq!(m.control(ControlSize::Lg), px(40.0));
        assert_eq!(m.toolbar_control(), px(32.0));
        assert_eq!(
            (m.icon, m.icon_sm, m.icon_target),
            (px(16.0), px(14.0), px(28.0))
        );
        assert_eq!((m.row, m.row_tall, m.chip), (px(32.0), px(56.0), px(20.0)));
        assert_eq!(m.menu_row, px(30.0));
        assert_eq!(m.min_target, px(24.0));
        assert_eq!(m.focus_ring, px(2.0));
        assert_eq!(
            m.page_inset,
            Inset {
                x: px(20.0),
                y: px(20.0)
            }
        );
        assert_eq!(m.toolbar_top(), px(6.0));
        assert_eq!(m.toolbar_height(), px(44.0));
        assert_eq!(m.page_top(), px(20.0));
        assert_eq!(m.type_step, 0);
        assert_eq!(Metrics::default(), m);
    }

    #[test]
    fn header_is_a_compact_title_bar() {
        for density in Density::ALL {
            let m = Metrics::for_density(density);
            assert_eq!(m.density, density);
            assert_eq!(
                m.toolbar_height(),
                m.header_pad.top + m.toolbar_control() + m.header_pad.bottom
            );
            assert_eq!(m.page_top(), m.page_inset.y);
        }
        // Pointer is a 44 px title bar; touch keeps its 48 px controls.
        assert_eq!(Metrics::pointer().toolbar_height(), px(44.0));
        assert_eq!(Metrics::touch().toolbar_height(), px(56.0));
        // TV keeps the overscan-safe inset above the controls.
        assert_eq!(Metrics::tv().toolbar_top(), Metrics::tv().page_inset.y);
    }

    #[test]
    fn sizes_are_ordered_and_targets_meet_the_minimum() {
        for density in Density::ALL {
            let m = Metrics::for_density(density);
            assert!(m.control(ControlSize::Sm) <= m.control(ControlSize::Md));
            assert!(m.control(ControlSize::Md) <= m.control(ControlSize::Lg));
            assert!(m.icon_sm < m.icon && m.icon < m.icon_target);
            assert!(m.chip < m.row && m.row < m.row_tall);
            for size in ControlSize::ALL {
                assert!(m.control(size) >= m.min_target, "{density:?} {size:?}");
            }
            assert!(m.icon_target >= m.min_target && m.row >= m.min_target);
            assert!(m.menu_row >= m.min_target && m.menu_row <= m.row);
        }
    }

    #[test]
    fn touch_and_tv_use_48px_targets_and_tv_is_overscan_safe() {
        for m in [Metrics::touch(), Metrics::tv()] {
            assert_eq!(m.min_target, px(48.0));
        }
        let tv = Metrics::tv();
        assert_eq!(
            tv.page_inset,
            Inset {
                x: px(48.0),
                y: px(27.0)
            }
        );
        assert_eq!(tv.type_step, 1);
        assert!(tv.text(TextRole::Body).size > TextRole::Body.size());
        assert_eq!(Metrics::touch().text(TextRole::Body), TextRole::Body.spec());
        // Only TV grows controls past the touch minimum.
        assert!(tv.control(ControlSize::Md) > Metrics::touch().control(ControlSize::Md));
    }

    #[test]
    fn density_names_round_trip() {
        for density in Density::ALL {
            assert_eq!(Density::from_name(density.name()), Some(density));
        }
        assert_eq!(Density::from_name("compact"), None);
    }
}
