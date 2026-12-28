//! Lamp design tokens (see `docs/architecture/design-system.md`).
//!
//! This is the only source of color, type and geometry for `ui` primitives, blocks
//! and views. Views must not use raw color or size literals. Pure values and
//! functions only; no GPUI elements.

use gpui::{App, Global};

pub mod color;
pub mod icon;
pub mod layout;
pub mod lighting;
pub mod metrics;
pub mod motion;
pub mod opacity;
pub mod radius;
pub mod size;
pub mod space;
pub mod typography;

pub use color::{Palette, transparent};
pub use icon::{IconSize, IconWeight};
pub use metrics::{ControlSize, Density, Metrics};

/// Effective color scheme. Dark is the product default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

/// Global theme state: effective mode + palette + reduced-motion preference.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: Mode,
    pub palette: Palette,
    /// Effective reduced motion (OS request or Settings override).
    pub reduce_motion: bool,
}

impl Global for Theme {}

impl Theme {
    pub fn new(mode: Mode, reduce_motion: bool) -> Self {
        let palette = match mode {
            Mode::Dark => Palette::dark(),
            Mode::Light => Palette::light(),
        };
        Self {
            mode,
            palette,
            reduce_motion,
        }
    }
}

/// Install the v3 theme global (dark, full motion) if absent.
pub fn init(cx: &mut App) {
    if !cx.has_global::<Theme>() {
        cx.set_global(Theme::new(Mode::Dark, false));
    }
}

pub fn theme(cx: &App) -> &Theme {
    cx.global::<Theme>()
}

pub fn palette(cx: &App) -> &Palette {
    &cx.global::<Theme>().palette
}

/// The active density's metrics; [`Metrics::pointer`] until [`set_density`]
/// picks another.
pub fn metrics(cx: &App) -> Metrics {
    cx.try_global::<ActiveMetrics>()
        .map(|active| active.0)
        .unwrap_or_default()
}

pub fn density(cx: &App) -> Density {
    metrics(cx).density
}

/// Switch every window to `density`'s metrics.
pub fn set_density(density: Density, cx: &mut App) {
    cx.set_global(ActiveMetrics(Metrics::for_density(density)));
    cx.refresh_windows();
}

/// The metrics a Settings input choice asks for.
pub fn density_for(choice: crate::settings::InputChoice) -> Density {
    use crate::settings::InputChoice;
    match choice {
        InputChoice::Mouse => Density::Pointer,
        InputChoice::Touch => Density::Touch,
        InputChoice::Tv => Density::Tv,
    }
}

/// The last applied Settings choice. A density forced with [`set_density`]
/// (the design lab's `--density`) holds until the choice itself changes.
#[derive(Clone, Copy, Default)]
struct InputPreference(crate::settings::InputChoice);
impl Global for InputPreference {}

fn apply_input(choice: crate::settings::InputChoice, cx: &mut App) {
    let applied = cx
        .try_global::<InputPreference>()
        .copied()
        .unwrap_or_default();
    if applied.0 != choice {
        cx.set_global(InputPreference(choice));
        set_density(density_for(choice), cx);
    }
}

/// Kept beside [`Theme`] so mode and motion changes leave density alone.
#[derive(Clone, Copy, Default)]
struct ActiveMetrics(Metrics);
impl Global for ActiveMetrics {}

pub fn set_mode(mode: Mode, cx: &mut App) {
    let reduce = cx
        .try_global::<Theme>()
        .map(|t| t.reduce_motion)
        .unwrap_or(false);
    cx.set_global(Theme::new(mode, reduce));
    cx.refresh_windows();
}

pub fn set_reduce_motion(reduce: bool, cx: &mut App) {
    let mode = cx.try_global::<Theme>().map(|t| t.mode).unwrap_or_default();
    cx.set_global(Theme::new(mode, reduce));
    cx.refresh_windows();
}

/// Resolve System against GPUI's current native window appearance.
pub fn resolve_mode(
    choice: crate::settings::ThemeChoice,
    appearance: gpui::WindowAppearance,
) -> Mode {
    use crate::settings::ThemeChoice;
    match choice {
        ThemeChoice::Dark => Mode::Dark,
        ThemeChoice::Light => Mode::Light,
        ThemeChoice::System => match appearance {
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark => Mode::Dark,
            _ => Mode::Light,
        },
    }
}

#[derive(Clone, Copy)]
struct AppearancePreference(crate::settings::ThemeChoice);
impl Global for AppearancePreference {}

/// The Settings motion choice and the last OS reduced-motion reading. The OS
/// value stays false until [`watch_os_motion`] reads it, or when it cannot.
#[derive(Clone, Copy, Default)]
struct MotionPreference {
    choice: crate::settings::MotionChoice,
    os_reduced: bool,
}
impl Global for MotionPreference {}

/// Effective reduced motion: Always forces it; System follows the OS reading.
pub fn resolve_reduce_motion(choice: crate::settings::MotionChoice, os_reduced: bool) -> bool {
    match choice {
        crate::settings::MotionChoice::Always => true,
        crate::settings::MotionChoice::System => os_reduced,
    }
}

/// True when the last OS reading asked for reduced motion.
pub fn os_reduce_motion(cx: &App) -> bool {
    cx.try_global::<MotionPreference>()
        .is_some_and(|preference| preference.os_reduced)
}

fn apply_motion(preference: MotionPreference, cx: &mut App) {
    cx.set_global(preference);
    let reduce = resolve_reduce_motion(preference.choice, preference.os_reduced);
    if cx
        .try_global::<Theme>()
        .is_none_or(|current| current.reduce_motion != reduce)
    {
        set_reduce_motion(reduce, cx);
    }
}

/// Apply the Settings appearance choices. Motion System uses the OS reading
/// from [`watch_os_motion`]; Always also settles running widget animations.
pub fn apply_preferences(
    theme: crate::settings::ThemeChoice,
    motion: crate::settings::MotionChoice,
    input: crate::settings::InputChoice,
    cx: &mut App,
) {
    apply_input(input, cx);
    cx.set_global(AppearancePreference(theme));
    let mode = resolve_mode(theme, cx.window_appearance());
    if cx
        .try_global::<Theme>()
        .is_none_or(|current| current.mode != mode)
    {
        set_mode(mode, cx);
    }
    let os_reduced = os_reduce_motion(cx);
    apply_motion(
        MotionPreference {
            choice: motion,
            os_reduced,
        },
        cx,
    );
}

/// Record an OS reduced-motion reading and re-resolve the effective value.
pub fn set_os_reduce_motion(reduced: bool, cx: &mut App) {
    let mut preference = cx
        .try_global::<MotionPreference>()
        .copied()
        .unwrap_or_default();
    preference.os_reduced = reduced;
    apply_motion(preference, cx);
}

/// Hold for the app's lifetime; dropping it stops watching.
struct OsMotionWatch {
    _task: gpui::Task<()>,
}
impl Global for OsMotionWatch {}

/// Start following the OS reduced-motion preference (once per app). Reading
/// and watching run on the background executor; results apply on the UI
/// thread. Not started by tests, which stay deterministic.
pub fn watch_os_motion(cx: &mut App) {
    if cx.has_global::<OsMotionWatch>() {
        return;
    }
    let (sender, receiver) = smol::channel::bounded(1);
    let task = cx.spawn(async move |cx| {
        let _watch = cx
            .background_executor()
            .spawn(crate::desktop_integration::reduced_motion::watch(sender));
        while let Ok(reduced) = receiver.recv().await {
            cx.update(|cx| set_os_reduce_motion(reduced, cx));
        }
    });
    cx.set_global(OsMotionWatch { _task: task });
}

/// Keep this subscription for the lifetime of a native window. Register on the
/// main window as well, so System continues following the OS with Settings closed.
pub fn observe_appearance(window: &gpui::Window) -> gpui::Subscription {
    window.observe_window_appearance(|_, cx| {
        if let Some(preference) = cx.try_global::<AppearancePreference>() {
            let mode = resolve_mode(preference.0, cx.window_appearance());
            set_mode(mode, cx);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_appearance_and_explicit_override() {
        use crate::settings::ThemeChoice;
        use gpui::WindowAppearance;
        assert_eq!(
            resolve_mode(ThemeChoice::System, WindowAppearance::VibrantDark),
            Mode::Dark
        );
        assert_eq!(
            resolve_mode(ThemeChoice::System, WindowAppearance::Light),
            Mode::Light
        );
        assert_eq!(
            resolve_mode(ThemeChoice::Dark, WindowAppearance::Light),
            Mode::Dark
        );
        assert_eq!(
            resolve_mode(ThemeChoice::Light, WindowAppearance::Dark),
            Mode::Light
        );
    }

    #[test]
    fn theme_new_selects_the_palette_for_the_mode() {
        let dark = Theme::new(Mode::Dark, false);
        let light = Theme::new(Mode::Light, true);
        assert_eq!(dark.palette.canvas, Palette::dark().canvas);
        assert_eq!(light.palette.canvas, Palette::light().canvas);
        assert!(light.reduce_motion && !dark.reduce_motion);
    }

    #[test]
    fn system_motion_follows_the_os_and_always_overrides_it() {
        use crate::settings::MotionChoice;
        assert!(!resolve_reduce_motion(MotionChoice::System, false));
        assert!(resolve_reduce_motion(MotionChoice::System, true));
        assert!(resolve_reduce_motion(MotionChoice::Always, false));
        assert!(resolve_reduce_motion(MotionChoice::Always, true));
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
mod motion_tests {
    use super::*;

    #[gpui::test]
    fn os_readings_apply_only_while_motion_follows_the_system(cx: &mut gpui::TestAppContext) {
        use crate::settings::{MotionChoice, ThemeChoice};
        cx.update(|cx| {
            init(cx);
            apply_preferences(
                ThemeChoice::Dark,
                MotionChoice::System,
                Default::default(),
                cx,
            );
            assert!(!theme(cx).reduce_motion);
            set_os_reduce_motion(true, cx);
            assert!(theme(cx).reduce_motion && os_reduce_motion(cx));
            // A later Settings change keeps the OS reading.
            apply_preferences(
                ThemeChoice::Light,
                MotionChoice::System,
                Default::default(),
                cx,
            );
            assert!(theme(cx).reduce_motion);
            apply_preferences(
                ThemeChoice::Light,
                MotionChoice::Always,
                Default::default(),
                cx,
            );
            set_os_reduce_motion(false, cx);
            assert!(theme(cx).reduce_motion);
            apply_preferences(
                ThemeChoice::Light,
                MotionChoice::System,
                Default::default(),
                cx,
            );
            assert!(!theme(cx).reduce_motion);
        });
    }

    #[gpui::test]
    fn density_defaults_to_pointer_and_survives_mode_changes(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            assert_eq!(metrics(cx), Metrics::pointer());
            set_density(Density::Tv, cx);
            set_mode(Mode::Light, cx);
            set_reduce_motion(true, cx);
            assert_eq!(density(cx), Density::Tv);
            assert_eq!(metrics(cx), Metrics::tv());
        });
    }

    #[gpui::test]
    fn the_input_choice_picks_the_density_and_a_forced_one_holds(cx: &mut gpui::TestAppContext) {
        use crate::settings::{InputChoice, MotionChoice, ThemeChoice};
        cx.update(|cx| {
            init(cx);
            let mut apply = |input| {
                apply_preferences(ThemeChoice::Dark, MotionChoice::System, input, cx);
                density(cx)
            };
            assert_eq!(apply(InputChoice::Mouse), Density::Pointer);
            assert_eq!(apply(InputChoice::Touch), Density::Touch);
            assert_eq!(apply(InputChoice::Tv), Density::Tv);
            assert_eq!(apply(InputChoice::Mouse), Density::Pointer);
            // The lab forces a density; re-applying the same choice keeps it.
            set_density(Density::Tv, cx);
            apply_preferences(
                ThemeChoice::Light,
                MotionChoice::System,
                InputChoice::Mouse,
                cx,
            );
            assert_eq!(density(cx), Density::Tv);
        });
    }

    #[gpui::test]
    fn an_os_reading_before_settings_load_uses_the_system_default(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            set_os_reduce_motion(true, cx);
            assert!(theme(cx).reduce_motion);
        });
    }
}
