//! Interaction state shared by every interactive surface: the one hover and
//! pressed mechanism ([`StateFill`] on a keyed spring), the one focus ring
//! ([`focus_ring`]) and shadow interpolation.
//!
//! - **Hover** is a keyed `bool` ([`hover_state`]) driving a spring
//!   ([`state_spring`]) with the caller's preset (`FEEDBACK` for fills), so it
//!   animates in and out and a reversal keeps its progress. Reduced motion
//!   snaps.
//! - **Pressed** is GPUI's `.active` style over the spring: immediate on press,
//!   released on mouse up.
//! - **Focus** is [`focus_ring`], an inset ring layer painted over the host's
//!   content while [`focus_visible`] holds. It follows the host radius and
//!   never changes layout.
//!
//! `primitives::Pressable` applies all three; a non-interactive face inside
//! an interactive owner (a popover trigger face) uses [`StateFill::apply`].
use std::time::Duration;

use gpui::{prelude::*, *};

use super::{resolve, transition::Transition};
use crate::ui::theme::{Metrics, Palette, opacity, size};

/// Critically damped spring used by hover/press fills (same curve as `Button`).
pub(crate) fn spring(duration: Duration) -> SpringConfig {
    SpringConfig::new(
        (6.0 / duration.as_secs_f32()).powi(2),
        12.0 / duration.as_secs_f32(),
        1.0,
    )
}

/// Drive `apply(el, t)` with a keyed spring toward `active` (1) or rest (0), so
/// reversing mid-flight keeps its progress. The spring settles in about the
/// preset's duration; zero duration (reduced motion) snaps to the target.
pub(crate) fn state_spring<E: IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    active: bool,
    preset: Transition,
    cx: &App,
    apply: impl FnOnce(E, f32) -> E + 'static,
) -> AnyElement {
    let target = if active { 1.0_f32 } else { 0.0 };
    let duration = resolve(preset, cx).duration;
    if duration.is_zero() {
        apply(el, target).into_any_element()
    } else {
        el.with_spring(
            key,
            SpringAnimation::new(spring(duration)).to(target),
            move |el, t| apply(el, t.clamp(0.0, 1.0)),
        )
        .into_any_element()
    }
}

/// Interpolate two colours in premultiplied sRGB: `t = 0` is exactly `from`
/// and `t = 1` exactly `to`, and a transparent end fades only its alpha (so a
/// fill fading in from `transparent_black` never passes through grey).
pub(crate) fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    if t <= 0.0 {
        return from;
    }
    if t >= 1.0 {
        return to;
    }
    let (a, b) = (Rgba::from(from), Rgba::from(to));
    let alpha = a.a + (b.a - a.a) * t;
    if alpha <= 0.0 {
        return from;
    }
    let channel = |x: f32, y: f32| (x * a.a * (1.0 - t) + y * b.a * t) / alpha;
    Hsla::from(Rgba {
        r: channel(a.r, b.r),
        g: channel(a.g, b.g),
        b: channel(a.b, b.b),
        a: alpha,
    })
}

/// Linear blend of two shadow stacks (e.g. `raised` -> `card_hover`).
/// Layers are paired by index; surplus layers are kept unchanged.
pub(crate) fn lerp_shadows(from: &[BoxShadow], to: &[BoxShadow], t: f32) -> Vec<BoxShadow> {
    let t = t.clamp(0.0, 1.0);
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    from.iter()
        .zip(to)
        .map(|(a, b)| BoxShadow {
            color: a.color.alpha(lerp(a.color.a, b.color.a)),
            offset: point(
                px(lerp(f32::from(a.offset.x), f32::from(b.offset.x))),
                px(lerp(f32::from(a.offset.y), f32::from(b.offset.y))),
            ),
            blur_radius: px(lerp(f32::from(a.blur_radius), f32::from(b.blur_radius))),
            spread_radius: px(lerp(f32::from(a.spread_radius), f32::from(b.spread_radius))),
            inset: a.inset,
        })
        .collect()
}

/// GPUI's `focus_visible` rule, read at render: `focus` holds keyboard focus
/// and the last input was the keyboard.
pub fn focus_visible(focus: &FocusHandle, window: &Window) -> bool {
    window.last_input_was_keyboard() && focus.is_focused(window)
}

/// The one focus ring: a `Metrics::focus_ring` wide `ring` band at the host's
/// edge with a hairline `background` gap inside it, so it reads on any fill
/// (including `primary`, which shares the ring hue). Add it as the **last**
/// child of a `relative` host while [`focus_visible`] holds: it is absolute,
/// paints over the content, takes no input and never shifts layout. `radius`
/// is the host's corner radius.
pub fn focus_ring(palette: &Palette, metrics: &Metrics, radius: Pixels) -> Div {
    let width = metrics.focus_ring;
    div()
        .absolute()
        .inset_0()
        .rounded(radius)
        .border(width)
        .border_color(palette.ring)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded((radius - width).max(Pixels::ZERO))
                .border(size::HAIRLINE)
                .border_color(palette.background),
        )
}

/// Keyed hover flag of the element `key` names; returns the current value and
/// the `on_hover` listener that keeps it. `key` must be the id of the element
/// that registers the listener, or another id unique among its siblings.
pub fn hover_state(
    key: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> (bool, impl Fn(&bool, &mut Window, &mut App) + 'static) {
    let state = window.use_keyed_state(key, cx, |_, _| false);
    let hovered = *state.read(cx);
    (
        hovered,
        move |value: &bool, _: &mut Window, cx: &mut App| {
            state.update(cx, |state, cx| {
                if *state != *value {
                    *state = *value;
                    cx.notify();
                }
            })
        },
    )
}

/// Rest, hover and pressed fills of an interactive surface. Derive them from
/// the palette (`Palette::hover`/`pressed`/`primary_*`, `accent`, `selection`),
/// never by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateFill {
    pub rest: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
}

impl StateFill {
    pub const fn new(rest: Hsla, hover: Hsla, pressed: Hsla) -> Self {
        Self {
            rest,
            hover,
            pressed,
        }
    }

    /// Hover and pressed share one fill (rows, chips and tiles).
    pub const fn hover(rest: Hsla, hover: Hsla) -> Self {
        Self::new(rest, hover, hover)
    }

    /// A fill that never changes (selected or open states).
    pub const fn fixed(fill: Hsla) -> Self {
        Self::new(fill, fill, fill)
    }

    /// List and tab rows: transparent with an `accent` hover, or the
    /// `selection` tint deepened by `SELECTED_HOVER` when selected.
    pub fn row(p: &Palette, selected: bool) -> Self {
        if selected {
            Self::hover(
                p.selection,
                p.selection.blend(p.accent.opacity(opacity::SELECTED_HOVER)),
            )
        } else {
            Self::hover(transparent_black(), p.accent)
        }
    }

    /// The fill at hover progress `t` (0 = rest, 1 = hover).
    pub fn at(&self, t: f32) -> Hsla {
        mix(self.rest, self.hover, t)
    }

    /// Fill `el` with this state: the rest fill when `enabled` is false, else
    /// the hover spring toward `hovered` (keyed by `key`) under the pressed
    /// fill. Apply last: the returned element can no longer be styled.
    pub fn apply(
        self,
        el: Stateful<Div>,
        key: impl Into<ElementId>,
        hovered: bool,
        enabled: bool,
        preset: Transition,
        cx: &App,
    ) -> AnyElement {
        if !enabled {
            return el.bg(self.rest).into_any_element();
        }
        let pressed = self.pressed;
        let el = el.active(move |s| s.bg(pressed));
        state_spring(el, key, hovered, preset, cx, move |el, t| el.bg(self.at(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::{StateFill, lerp_shadows, mix};
    use crate::ui::theme::{Palette, elevation};
    use gpui::transparent_black;

    #[test]
    fn shadow_lerp_hits_both_ends() {
        let p = Palette::dark();
        let (a, b) = (elevation::sm(&p), elevation::md(&p));
        let start = lerp_shadows(&a, &b, 0.0);
        let end = lerp_shadows(&a, &b, 1.0);
        assert_eq!(start[0].offset, a[0].offset);
        assert_eq!(end[0].blur_radius, b[0].blur_radius);
        let mid = lerp_shadows(&a, &b, 0.5);
        assert!(mid[0].blur_radius > a[0].blur_radius && mid[0].blur_radius < b[0].blur_radius);
    }

    #[test]
    fn mix_is_exact_at_the_ends_and_fades_alpha_from_transparent() {
        let p = Palette::dark();
        let fill = StateFill::hover(transparent_black(), p.accent);
        assert_eq!(fill.at(0.0), transparent_black(), "rest is exact");
        assert_eq!(fill.at(1.0), p.accent, "hover is exact");
        let mid = fill.at(0.5);
        assert!((mid.a - p.accent.a * 0.5).abs() < 1e-3, "alpha fades in");
        // A transparent start keeps the target hue instead of passing through black.
        assert!(
            (mid.l - p.accent.l).abs() < 1e-3,
            "{mid:?} vs {:?}",
            p.accent
        );
        let opaque = mix(p.secondary, p.accent, 0.5);
        assert!(opaque.l > p.secondary.l && opaque.l < p.accent.l);
        assert_eq!(opaque.a, 1.0);
    }
}
