//! The one button: variants, sizes, square/icon form, toggled state, busy
//! spinner, count badge, shortcut and tooltip. GPUI generates Enter/Space
//! clicks.
//!
//! Lamp: every button is a tone with a rim, no edge. Hover is one tone step
//! up and pressed two; the primary is the lamp (`accent` with a white top
//! highlight) and glows on hover. Ghost buttons are ink only until hovered.
//! Disabled buttons drop to `surface_2` with `ink_4` (a dimmed lamp for the
//! primary); busy ones keep their width and swap the label for a spinner.
//! A labelled button is at least as wide as it is tall.
//!
//! Built on [`Pressable`]: `Role::Button`; the accessible name is `name(..)`,
//! else the tooltip, else the label (icon-only buttons therefore need a
//! tooltip or name). `toggled(..)` (implied by `selected(..)`) reports a
//! [`ToggleState`]. Disabled and busy buttons drop the tab stop and the click
//! action; GPUI has no `disabled` attribute, so assistive technology sees a
//! button without a click action. Tab focuses, Enter/Space activate; focus
//! is Pressable's halo. A selected button also gets the `accent_wash` fill
//! and `accent_text` ink, and its glyph is drawn filled: pair it with a
//! distinct label or glyph where it matters.
use std::rc::Rc;

use gpui::{prelude::*, *};

use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::Spinner,
    ui::primitives::pressable::{ClickHandler, Pressable, ToggleState},
    ui::theme::layout::controls::{
        BUTTON_GAP_MD, BUTTON_GAP_SM, BUTTON_PAD_LG, BUTTON_PAD_MD, BUTTON_PAD_SM, SPINNER_INLINE,
    },
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{ControlSize, Palette, lighting, metrics, opacity, palette, radius, transparent},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    /// The lamp: the one main action of a context.
    Primary,
    /// A raised tone (`surface_3` and a rim): the default.
    #[default]
    Secondary,
    /// Ink only until hovered.
    Ghost,
    /// A quieter tone (`surface_2`), for actions next to a stronger one.
    Quiet,
    /// The secondary tone with `err` ink (was `Danger`).
    Destructive,
    /// A round white disc with dark ink: the player's play/pause, the one
    /// solid control on the cinema surface.
    Disc,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// [`ControlSize::Sm`] tall (28 px at pointer density).
    #[default]
    Sm,
    /// [`ControlSize::Md`] tall (32 px at pointer density).
    Md,
    /// `Md` tall and square, glyph only; the name comes from tooltip/name.
    Icon,
    /// [`ControlSize::Lg`] tall (40 px at pointer density): hero actions
    /// over artwork. Combine with `square(true)` for the icon form.
    Lg,
}

impl ButtonSize {
    const fn control(self) -> ControlSize {
        match self {
            Self::Sm => ControlSize::Sm,
            Self::Md | Self::Icon => ControlSize::Md,
            Self::Lg => ControlSize::Lg,
        }
    }
}

/// The ID must remain stable across renders. Busy preserves the label and width.
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    size: ButtonSize,
    icon: Option<IconName>,
    disabled: bool,
    busy: bool,
    handler: Option<ClickHandler>,
    focus: Option<FocusHandle>,
    square: bool,
    badge: Option<usize>,
    over_art: bool,
    tooltip: Option<SharedString>,
    /// Selected look (wash fill and lamp ink); ignored when disabled.
    selected: bool,
    /// Toggle semantics; `None` for ordinary actions and unknown state.
    aria_toggled: Option<ToggleState>,
    /// Custom leading glyph (e.g. a watch mark) drawn instead of `icon`.
    glyph: Option<AnyElement>,
    /// Muted trailing text after the label (e.g. a count).
    sub: Option<SharedString>,
    /// Accessible name overriding tooltip and label.
    aria_name: Option<SharedString>,
    /// Sits on a raised panel (a toast, a menu): one tone above it.
    in_panel: bool,
    /// Only looks like a button; see [`Button::face_only`].
    face_only: bool,
}

/// Colours of a button state: fills, ink and the light on its face.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Look {
    pub fill: StateFill,
    pub ink: (Hsla, Hsla),
    pub light: (Vec<BoxShadow>, Vec<BoxShadow>),
}

impl Look {
    fn steady(fill: StateFill, ink: Hsla, light: Vec<BoxShadow>) -> Self {
        Self {
            fill,
            ink: (ink, ink),
            light: (light.clone(), light),
        }
    }
}

/// The look of `variant` (selected or disabled) on palette `p`. `over_art`
/// gives the secondary and ghost variants the glass of artwork banners.
pub(crate) fn look(
    variant: ButtonVariant,
    selected: bool,
    disabled: bool,
    over_art: bool,
    p: &Palette,
) -> Look {
    let rim = lighting::rim(p);
    if disabled {
        return match variant {
            ButtonVariant::Primary => Look::steady(
                StateFill::fixed(p.canvas.blend(p.accent.opacity(opacity::DISABLED_LAMP))),
                p.accent_ink
                    .blend(p.accent.opacity(opacity::DISABLED_LAMP_INK)),
                Vec::new(),
            ),
            ButtonVariant::Ghost => {
                Look::steady(StateFill::fixed(transparent_black()), p.ink_4, Vec::new())
            }
            ButtonVariant::Disc => Look::steady(
                StateFill::fixed(p.ink_1.opacity(opacity::DISABLED_OVER_ART)),
                p.canvas,
                Vec::new(),
            ),
            _ if over_art => Look::steady(
                StateFill::fixed(p.ink_1.opacity(opacity::GLASS_ON_ART)),
                p.ink_4,
                Vec::new(),
            ),
            _ => Look::steady(StateFill::fixed(p.surface_2), p.ink_4, Vec::new()),
        };
    }
    if selected && !matches!(variant, ButtonVariant::Primary | ButtonVariant::Disc) {
        let hover = p
            .accent_wash
            .alpha((p.accent_wash.a * opacity::SELECTION_HOVER_GAIN).min(1.0));
        return Look {
            fill: StateFill::new(p.accent_wash, hover, hover),
            ink: (p.accent_text, p.accent_text),
            light: (Vec::new(), Vec::new()),
        };
    }
    match variant {
        ButtonVariant::Primary => {
            let glow = lighting::glow(p.accent_glow);
            let mut rest = lighting::rim_accent();
            rest.extend(glow.iter().map(|g| BoxShadow {
                color: transparent(g.color),
                ..g.clone()
            }));
            let mut hover = lighting::rim_accent_hover();
            hover.extend(glow);
            Look {
                fill: StateFill::new(p.accent, p.accent_hi, p.accent_lo),
                ink: (p.accent_ink, p.accent_ink),
                light: (rest, hover),
            }
        }
        ButtonVariant::Disc => {
            // Like the lamp: the glow layers exist at rest, transparent.
            let glow = lighting::glow(p.ink_1.opacity(opacity::DISC_GLOW));
            let rest = glow
                .iter()
                .map(|g| BoxShadow {
                    color: transparent(g.color),
                    ..g.clone()
                })
                .collect();
            Look {
                fill: StateFill::new(p.ink_1, p.ink_1, p.ink_2),
                ink: (p.canvas, p.canvas),
                light: (rest, glow),
            }
        }
        ButtonVariant::Ghost if over_art => Look {
            fill: StateFill::new(
                transparent_black(),
                p.ink_1.opacity(opacity::GLASS_ON_ART),
                p.ink_1.opacity(opacity::GLASS_ON_ART_HOVER),
            ),
            ink: (p.ink_1, p.ink_1),
            light: (Vec::new(), Vec::new()),
        },
        ButtonVariant::Ghost => Look {
            fill: StateFill::new(transparent_black(), p.surface_3, p.surface_4),
            ink: (p.ink_2, p.ink_1),
            light: (Vec::new(), Vec::new()),
        },
        _ if over_art => Look {
            fill: StateFill::new(
                p.ink_1.opacity(opacity::GLASS_ON_ART),
                p.ink_1.opacity(opacity::GLASS_ON_ART_HOVER),
                p.ink_1.opacity(opacity::GLASS_ON_ART_HOVER),
            ),
            ink: (
                if variant == ButtonVariant::Destructive {
                    p.err
                } else {
                    p.ink_1
                },
                if variant == ButtonVariant::Destructive {
                    p.err
                } else {
                    p.ink_1
                },
            ),
            light: (lighting::rim_strong(p), lighting::rim_strong(p)),
        },
        ButtonVariant::Quiet => Look {
            fill: StateFill::new(p.surface_2, p.surface_3, p.surface_4),
            ink: (p.ink_1, p.ink_1),
            light: (rim.clone(), rim),
        },
        ButtonVariant::Secondary | ButtonVariant::Destructive => {
            let ink = if variant == ButtonVariant::Destructive {
                p.err
            } else {
                p.ink_1
            };
            Look {
                fill: StateFill::new(p.surface_3, p.surface_4, p.surface_5),
                ink: (ink, ink),
                light: (rim.clone(), rim),
            }
        }
    }
}

/// A control inside a raised panel (a toast, a menu) is one tone above it:
/// the secondary steps shift up two tones (`surface_5` at rest).
pub(crate) fn raised(look: Look, p: &Palette) -> Look {
    if look.fill.rest != p.surface_3 {
        return look;
    }
    Look {
        fill: StateFill::new(p.surface_5, p.hover(p.surface_5), p.pressed(p.surface_5)),
        ..look
    }
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::Secondary,
            size: ButtonSize::Sm,
            icon: None,
            disabled: false,
            busy: false,
            handler: None,
            focus: None,
            square: false,
            face_only: false,
            badge: None,
            over_art: false,
            tooltip: None,
            selected: false,
            aria_toggled: None,
            glyph: None,
            sub: None,
            aria_name: None,
            in_panel: false,
        }
    }
    /// Ghost, square, glyph-only button. `label` is both the accessible name
    /// and the tooltip; it must describe the action.
    pub fn icon_button(
        id: impl Into<ElementId>,
        icon: IconName,
        label: impl Into<SharedString>,
    ) -> Self {
        let label = label.into();
        let mut button = Self::new(id, "")
            .variant(ButtonVariant::Ghost)
            .size(ButtonSize::Icon)
            .icon(icon);
        button.tooltip = Some(label);
        button
    }
    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }
    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }
    /// Glyph-only box as wide as it is tall; the label becomes the
    /// accessible name and default tooltip.
    pub fn square(mut self, square: bool) -> Self {
        self.square = square;
        self
    }
    /// The look alone, for the trigger of a [`Popover`](super::popover::Popover):
    /// the popover owns the role, the name, the focus and the click.
    pub fn face_only(mut self) -> Self {
        self.face_only = true;
        self
    }
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
    /// A custom leading glyph, e.g. a `WatchMark`; replaces `icon`.
    pub fn glyph(mut self, glyph: impl IntoElement) -> Self {
        self.glyph = Some(glyph.into_any_element());
        self
    }
    /// Muted trailing text, hidden for square buttons.
    pub fn trailing(mut self, sub: impl Into<SharedString>) -> Self {
        self.sub = Some(sub.into());
        self
    }
    /// Count shown beside the glyph of square buttons; zero hides it.
    pub fn badge(mut self, count: usize) -> Self {
        self.badge = (count > 0).then_some(count);
        self
    }
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
    /// Accessible name when it should differ from the visible label/tooltip.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.aria_name = Some(name.into());
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Disable the button; `reason` becomes its tooltip.
    pub fn disabled_because(mut self, reason: impl Into<SharedString>) -> Self {
        self.disabled = true;
        self.tooltip = Some(reason.into());
        self
    }
    /// Selected look (replaces the old accent `on` state). Also exposes toggle
    /// semantics unless [`Button::toggled`] was set explicitly.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// Expose toggle semantics (`bool` or a tri-state) without changing the look.
    pub fn toggled(mut self, state: impl Into<ToggleState>) -> Self {
        self.aria_toggled = Some(state.into());
        self
    }
    /// Glass over artwork (dark ink and translucent white fills, whatever
    /// the theme), for buttons on banners and backdrops.
    pub fn over_art(mut self, over_art: bool) -> Self {
        self.over_art = over_art;
        self
    }
    /// The button sits on a raised panel (a toast, a menu, a sheet) and
    /// steps one tone above it.
    pub fn in_panel(mut self, in_panel: bool) -> Self {
        self.in_panel = in_panel;
        self
    }
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }
    pub fn focus_handle(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.handler = Some(Rc::new(handler));
        self
    }
    fn is_square(&self) -> bool {
        self.square || self.size == ButtonSize::Icon
    }
    /// Disabled and busy buttons are inert: no tab stop, no click action.
    #[cfg(test)]
    fn is_blocked(&self) -> bool {
        self.disabled || self.busy
    }
    /// Toggle state exposed to assistive technology; `selected` implies on.
    fn toggled_state(&self) -> Option<ToggleState> {
        self.aria_toggled
            .or(self.selected.then_some(ToggleState::On))
    }
    /// Name exposed to assistive technology.
    fn accessible_name(&self) -> SharedString {
        self.aria_name
            .clone()
            .or_else(|| self.tooltip.clone())
            .unwrap_or_else(|| self.label.clone())
    }
}

/// Palette used by a button: the dark palette when over artwork, else the theme's.
fn surface_palette(over_art: bool, themed: Palette) -> Palette {
    if over_art { Palette::dark() } else { themed }
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = surface_palette(self.over_art, *palette(cx));
        let m = metrics(cx);
        let square = self.is_square();
        let selected = self.selected && !self.disabled;
        // "On" glyphs are drawn filled.
        let on = self.toggled_state().is_some_and(ToggleState::is_on);
        let look = look(self.variant, selected, self.disabled, self.over_art, &p);
        let look = if self.in_panel {
            raised(look, &p)
        } else {
            look
        };
        let control = self.size.control();
        let height = m.control(control);
        let (pad, gap, role, glyph) = match control {
            ControlSize::Lg => (BUTTON_PAD_LG, BUTTON_GAP_MD, TextRole::Title, m.icon),
            ControlSize::Md => (BUTTON_PAD_MD, BUTTON_GAP_MD, TextRole::Body, m.icon),
            ControlSize::Sm => (BUTTON_PAD_SM, BUTTON_GAP_SM, TextRole::Label, m.icon_sm),
        };
        let (ink, _) = look.ink;
        let name = self.accessible_name();
        let toggled = self.toggled_state();
        let tooltip = self
            .tooltip
            .clone()
            .or_else(|| square.then(|| self.label.clone()));
        let busy = self.busy;
        // Busy hides the face (keeping its width) under a spinner.
        let face_ink = |color: Hsla| if busy { transparent(color) } else { color };
        let (rest_ink, hover_ink) = (face_ink(look.ink.0), face_ink(look.ink.1));
        let face_only = self.face_only;
        let semantics = if face_only {
            Role::GenericContainer
        } else {
            Role::Button
        };
        Pressable::new(self.id.clone(), semantics)
            .focusable(!face_only)
            .when(!face_only, |el| el.name(name))
            .when_some(toggled, |el, state| el.toggled(state))
            .disabled(self.disabled)
            .busy(busy)
            .when_some(self.focus, |el, focus| el.focus_handle(focus))
            .when_some(tooltip, |el, text| el.tooltip(text))
            .on_click_rc(self.handler)
            .fill(look.fill)
            .hover_ink(rest_ink, hover_ink)
            .hover_shadow(look.light.0, look.light.1)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(gap)
            .h(height)
            .px(pad)
            .rounded(if self.variant == ButtonVariant::Disc {
                radius::PILL
            } else if control == ControlSize::Lg {
                radius::CONTROL_LG
            } else {
                radius::CONTROL
            })
            .text(role)
            .weight(Weight::Semibold)
            // A short label never makes a target narrower than it is tall.
            .when(!square, |el| el.min_w(height))
            .when(square && self.badge.is_none(), |el| {
                el.w(height).px(Pixels::ZERO)
            })
            .when(square && self.badge.is_some(), |el| {
                el.min_w(height).px(BUTTON_GAP_SM).gap(BUTTON_GAP_SM)
            })
            .when_some(self.icon, |el, icon| {
                el.child(
                    Icon::new(icon)
                        .size(glyph)
                        .filled(on && icon.fills_when_on())
                        .inherit(),
                )
            })
            .children(self.glyph)
            .when(!square, |el| el.child(self.label.clone()))
            .when_some(self.sub.clone().filter(|_| !square), |el, sub| {
                el.child(
                    div()
                        .text(TextRole::BodySm)
                        .tabular()
                        .text_color(face_ink(if selected { ink } else { p.ink_3 }))
                        .child(sub),
                )
            })
            .when_some(self.badge, |el, count| {
                el.child(
                    div()
                        .text(TextRole::Caption)
                        .weight(Weight::Semibold)
                        .tabular()
                        .text_color(face_ink(if self.disabled {
                            p.ink_4
                        } else {
                            p.accent_text
                        }))
                        .child(count.to_string()),
                )
            })
            .when(busy, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Spinner::new((self.id, "busy"))
                                .size(SPINNER_INLINE)
                                .color(ink)
                                .decorative(true),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{Button, ButtonSize, ButtonVariant, look, raised, surface_palette};
    use crate::ui::primitives::IconName;
    use crate::ui::theme::Palette;
    use ::core::prelude::v1::test;

    const VARIANTS: [ButtonVariant; 6] = [
        ButtonVariant::Disc,
        ButtonVariant::Primary,
        ButtonVariant::Secondary,
        ButtonVariant::Ghost,
        ButtonVariant::Quiet,
        ButtonVariant::Destructive,
    ];

    #[test]
    fn over_art_uses_the_dark_palette_in_any_theme() {
        let dark = Palette::dark();
        let p = surface_palette(true, Palette::light());
        assert_eq!(p.ink_1, dark.ink_1);
        assert_eq!(
            surface_palette(false, Palette::light()).ink_1,
            Palette::light().ink_1
        );
    }

    #[test]
    fn hover_is_one_tone_up_and_pressed_two() {
        for p in [Palette::dark(), Palette::light()] {
            let secondary = look(ButtonVariant::Secondary, false, false, false, &p);
            assert_eq!(
                (
                    secondary.fill.rest,
                    secondary.fill.hover,
                    secondary.fill.pressed
                ),
                (p.surface_3, p.surface_4, p.surface_5)
            );
            let primary = look(ButtonVariant::Primary, false, false, false, &p);
            assert_eq!(
                (primary.fill.rest, primary.fill.hover, primary.fill.pressed),
                (p.accent, p.accent_hi, p.accent_lo)
            );
            // The primary glows only on hover: same layers, transparent at rest.
            assert_eq!(primary.light.0.len(), primary.light.1.len());
            assert_eq!(primary.light.0.last().map(|s| s.color.a), Some(0.0));
            assert!(primary.light.1.last().is_some_and(|s| s.color.a > 0.0));
            let ghost = look(ButtonVariant::Ghost, false, false, false, &p);
            assert_eq!(ghost.fill.rest.a, 0.0, "ghost is ink only at rest");
            assert_eq!(ghost.ink, (p.ink_2, p.ink_1));
            assert_eq!(
                look(ButtonVariant::Destructive, false, false, false, &p)
                    .ink
                    .0,
                p.err
            );
        }
    }

    #[test]
    fn disabled_is_ink_4_without_light_in_both_themes() {
        for p in [Palette::dark(), Palette::light()] {
            for variant in VARIANTS {
                let l = look(variant, false, true, false, &p);
                assert_eq!(l.fill.rest, l.fill.hover, "{variant:?} does not react");
                assert!(l.light.0.is_empty(), "{variant:?}");
                if variant == ButtonVariant::Primary {
                    assert_ne!(l.fill.rest, p.accent, "a dimmed lamp");
                } else if variant == ButtonVariant::Disc {
                    assert!(l.fill.rest.a < 1.0, "a dimmed disc");
                } else {
                    assert_eq!(l.ink.0, p.ink_4, "{variant:?}");
                }
            }
        }
    }

    #[test]
    fn the_disc_is_white_with_dark_ink_and_ignores_selection() {
        let p = Palette::dark();
        let disc = look(ButtonVariant::Disc, true, false, false, &p);
        assert_eq!(disc.fill.rest, p.ink_1);
        assert_eq!(disc.ink.0, p.canvas);
        assert_eq!(disc.light.0.len(), disc.light.1.len());
        assert!(disc.light.0.iter().all(|s| s.color.a == 0.0));
    }

    #[test]
    fn selected_state_uses_the_wash_and_lamp_ink() {
        for p in [Palette::dark(), Palette::light()] {
            let l = look(ButtonVariant::Ghost, true, false, false, &p);
            assert_eq!(l.fill.rest, p.accent_wash);
            assert_eq!(l.ink.0, p.accent_text);
            assert!(l.fill.hover.a > l.fill.rest.a, "hover deepens the wash");
        }
    }

    #[test]
    fn controls_in_raised_panels_step_up() {
        let p = Palette::dark();
        let base = look(ButtonVariant::Secondary, false, false, false, &p);
        assert_eq!(raised(base, &p).fill.rest, p.surface_5);
        let primary = look(ButtonVariant::Primary, false, false, false, &p);
        assert_eq!(raised(primary.clone(), &p), primary);
    }

    #[test]
    fn name_prefers_explicit_then_tooltip_then_label() {
        let plain = Button::new("b", "Play");
        assert_eq!(plain.accessible_name().as_ref(), "Play");
        let tip = Button::new("b", "Play").tooltip("Play trailer");
        assert_eq!(tip.accessible_name().as_ref(), "Play trailer");
        let named = Button::new("b", "Play").tooltip("tip").name("Play Dune");
        assert_eq!(named.accessible_name().as_ref(), "Play Dune");
        let icon = Button::icon_button("b", IconName::Play, "Play");
        assert_eq!(icon.accessible_name().as_ref(), "Play");
        assert!(icon.is_square());
        assert_eq!(icon.size, ButtonSize::Icon);
    }

    #[test]
    fn toggle_state_follows_selected_and_toggled() {
        use crate::ui::primitives::ToggleState;
        assert_eq!(Button::new("b", "x").toggled_state(), None);
        assert_eq!(
            Button::new("b", "x").selected(true).toggled_state(),
            Some(ToggleState::On)
        );
        assert_eq!(
            Button::new("b", "x").toggled(false).toggled_state(),
            Some(ToggleState::Off)
        );
        assert_eq!(
            Button::new("b", "x")
                .toggled(ToggleState::Mixed)
                .toggled_state(),
            Some(ToggleState::Mixed)
        );
        assert_eq!(
            Button::new("b", "x")
                .toggled(true)
                .selected(false)
                .toggled_state(),
            Some(ToggleState::On)
        );
    }

    #[test]
    fn disabled_and_busy_buttons_are_inert() {
        assert!(!Button::new("b", "x").is_blocked());
        assert!(Button::new("b", "x").disabled(true).is_blocked());
        assert!(Button::new("b", "x").busy(true).is_blocked());
        let reason = Button::new("b", "x").disabled_because("Needs an account");
        assert!(reason.is_blocked());
        assert_eq!(reason.accessible_name().as_ref(), "Needs an account");
    }

    #[test]
    fn zero_badge_is_absent() {
        assert_eq!(Button::new("b", "").badge(0).badge, None);
        assert_eq!(Button::new("b", "").badge(3).badge, Some(3));
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    use super::{Button, ButtonVariant};
    use gpui::{
        App, AppContext, Context, FocusHandle, InputEvent, IntoElement, KeyDownEvent, KeyUpEvent,
        Keystroke, Render, TestAppContext, Window,
    };
    use std::{cell::Cell, rc::Rc};

    struct Fixture {
        focus: FocusHandle,
        clicks: Rc<Cell<usize>>,
        disabled: bool,
        busy: bool,
        variant: ButtonVariant,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let clicks = self.clicks.clone();
            Button::new("test-button", "Activate")
                .variant(self.variant)
                .focus_handle(self.focus.clone())
                .disabled(self.disabled)
                .busy(self.busy)
                .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
        }
    }

    #[test]
    fn enter_and_space_activate_but_disabled_and_busy_block() {
        for (variant, disabled, busy, expected) in [
            ButtonVariant::Primary,
            ButtonVariant::Secondary,
            ButtonVariant::Ghost,
            ButtonVariant::Quiet,
            ButtonVariant::Destructive,
        ]
        .into_iter()
        .flat_map(|variant| {
            [
                (false, false, 3),
                (true, false, 0),
                (false, true, 0),
                (true, true, 0),
            ]
            .map(|(disabled, busy, expected)| (variant, disabled, busy, expected))
        }) {
            let mut cx = TestAppContext::single();
            cx.update(crate::ui::theme::init);
            let focus = cx.update(|cx: &mut App| cx.focus_handle());
            let clicks = Rc::new(Cell::new(0));
            let window = cx.add_window({
                let focus = focus.clone();
                let clicks = clicks.clone();
                move |_, _| Fixture {
                    focus,
                    clicks,
                    disabled,
                    busy,
                    variant,
                }
            });
            cx.update_window(window.into(), |_, window, cx| {
                focus.focus(window, cx);
                window.draw(cx).clear(cx);
            })
            .unwrap();
            for key in ["enter", "space"] {
                let keystroke = Keystroke::parse(key).unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(
                        KeyDownEvent {
                            keystroke: keystroke.clone(),
                            is_held: false,
                            prefer_character_input: false,
                        }
                        .to_platform_input(),
                        cx,
                    );
                    window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
                })
                .unwrap();
            }
            cx.update_window(window.into(), |_, window, cx| {
                let position = gpui::point(gpui::px(12.0), gpui::px(12.0));
                window.dispatch_event(
                    gpui::MouseDownEvent {
                        position,
                        button: gpui::MouseButton::Left,
                        click_count: 1,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                window.dispatch_event(
                    gpui::MouseUpEvent {
                        position,
                        button: gpui::MouseButton::Left,
                        click_count: 1,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
            })
            .unwrap();
            assert_eq!(
                clicks.get(),
                expected,
                "variant={variant:?}, disabled={disabled}, busy={busy}"
            );
        }
    }
}
