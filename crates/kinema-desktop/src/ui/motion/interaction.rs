//! Interaction state shared by every interactive surface: the one hover and
//! pressed mechanism ([`StateFill`] on a keyed spring), the one focus ring
//! ([`focus_ring`]) and shadow interpolation.
//!
//! - **Hover** is a keyed `bool` ([`hover_state`]) driving a spring
//!   ([`state_spring`]) with the caller's preset (`FEEDBACK` for fills), so it
//!   animates in and out and a reversal keeps its progress and velocity.
//!   Reduced motion crossfades with `SNAP` or snaps (instant presets).
//! - **Pressed** is GPUI's `.active` style over the spring: immediate on press,
//!   released on mouse up.
//! - **Focus** is [`focus_ring`], an inset ring layer painted over the host's
//!   content while [`focus_visible`] holds. It follows the host radius and
//!   never changes layout.
//!
//! `primitives::Pressable` applies all three; a non-interactive face inside
//! an interactive owner (a popover trigger face) uses [`StateFill::apply`].
use gpui::{prelude::*, *};

use super::{
    resolve,
    transition::{Transition, spring_config},
};
use crate::ui::theme::{Metrics, Palette, lighting, motion::tolerance, size};

/// Drive `apply(el, t)` with a keyed spring toward `active` (1) or rest (0), so
/// reversing mid-flight keeps its progress and velocity. An instant preset
/// (reduced motion) snaps to the target.
pub(crate) fn state_spring<E: IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    active: bool,
    preset: Transition,
    cx: &App,
    apply: impl FnOnce(E, f32) -> E + 'static,
) -> AnyElement {
    let target = if active { 1.0_f32 } else { 0.0 };
    let resolved = resolve(preset, cx);
    if resolved.is_instant() {
        apply(el, target).into_any_element()
    } else {
        el.with_spring(
            key,
            SpringAnimation::new(spring_config(resolved.spring))
                .with_epsilon(tolerance::EFFECT)
                .to(target),
            move |el, t| apply(el, t.clamp(0.0, 1.0)),
        )
        .into_any_element()
    }
}

/// [`state_spring`] without clamping: `apply` sees a `LIVELY` spring's small
/// overshoot (a knob or check that bounces into place).
pub(crate) fn state_spring_free<E: IntoElement + 'static>(
    el: E,
    key: impl Into<ElementId>,
    active: bool,
    preset: Transition,
    cx: &App,
    apply: impl FnOnce(E, f32) -> E + 'static,
) -> AnyElement {
    let target = if active { 1.0_f32 } else { 0.0 };
    let resolved = resolve(preset, cx);
    if resolved.is_instant() {
        apply(el, target).into_any_element()
    } else {
        el.with_spring(
            key,
            SpringAnimation::new(spring_config(resolved.spring))
                .with_epsilon(tolerance::EFFECT)
                .to(target),
            apply,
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
/// and the last input was the keyboard. At TV density focus is always visible:
/// it is the only pointer a remote has.
pub fn focus_visible(focus: &FocusHandle, window: &Window, cx: &App) -> bool {
    focus.is_focused(window) && shows_focus(window, cx)
}

/// Whether a focused element draws its focus light now (see [`focus_visible`]).
pub fn shows_focus(window: &Window, cx: &App) -> bool {
    window.last_input_was_keyboard()
        || crate::ui::theme::density(cx) == crate::ui::theme::Density::Tv
}

/// The one focus ring: a `Metrics::focus_ring` wide `accent_text` band at the
/// host's edge with a hairline `canvas` gap inside it, so it reads on any fill
/// (including `accent`, which shares the ring hue). Opaque hosts may use the
/// outer `lighting::halo` instead. Add it as the **last**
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
        .border_color(palette.accent_text)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded((radius - width).max(Pixels::ZERO))
                .border(size::HAIRLINE)
                .border_color(palette.canvas),
        )
}

/// The one focus treatment for hosts that are not opaque: the
/// `lighting::halo` drawn as rings outside the host's edge
/// (`lighting::halo_rings`), so a translucent face never shows the glow
/// through. Add it as the **last** child of a `relative` host while
/// [`focus_visible`] holds; it is absolute, takes no input and never shifts
/// layout. `radius` is the host's corner radius. The host must not clip
/// (`overflow_hidden`) its own children; opaque hosts use the
/// `lighting::halo` shadow instead (`primitives::Pressable` picks).
pub fn focus_halo(palette: &Palette, radius: Pixels) -> Div {
    lighting::halo_rings(palette).into_iter().fold(
        div().absolute().inset_0(),
        |layer, (outset, color)| {
            layer.child(
                div()
                    .absolute()
                    .top(-outset)
                    .bottom(-outset)
                    .left(-outset)
                    .right(-outset)
                    .rounded(radius + outset)
                    .border(lighting::HALO_WIDTH)
                    .border_color(color),
            )
        },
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
/// the palette (tone steps, `Palette::hover`/`pressed`, `accent_hi`/`accent_lo`,
/// `accent_wash`), never by hand.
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

    /// List and tab rows on a `surface_1` panel: transparent at rest with a
    /// raised `surface_2` hover; selected rows sit on `surface_3` (pair them
    /// with a lamp marker, never the fill alone).
    pub fn row(p: &Palette, selected: bool) -> Self {
        if selected {
            Self::fixed(p.surface_3)
        } else {
            Self::hover(transparent_black(), p.surface_2)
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
    use crate::ui::theme::{Palette, lighting};
    use gpui::transparent_black;

    #[test]
    fn shadow_lerp_hits_both_ends() {
        let p = Palette::dark();
        let (a, b) = (lighting::lift_1(&p), lighting::lift_2(&p));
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
        let fill = StateFill::hover(transparent_black(), p.surface_4);
        assert_eq!(fill.at(0.0), transparent_black(), "rest is exact");
        assert_eq!(fill.at(1.0), p.surface_4, "hover is exact");
        let mid = fill.at(0.5);
        assert!((mid.a - p.surface_4.a * 0.5).abs() < 1e-3, "alpha fades in");
        // A transparent start keeps the target hue instead of passing through black.
        assert!(
            (mid.l - p.surface_4.l).abs() < 1e-3,
            "{mid:?} vs {:?}",
            p.surface_4
        );
        let opaque = mix(p.surface_3, p.surface_4, 0.5);
        assert!(opaque.l > p.surface_3.l && opaque.l < p.surface_4.l);
        assert_eq!(opaque.a, 1.0);
    }
}
