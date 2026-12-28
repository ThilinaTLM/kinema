//! Controlled rounded boolean controls on [`Pressable`]. Switch is for
//! immediate settings only. A `Checkbox` also takes a [`ToggleState`], whose
//! `Mixed` draws a dash.
//!
//! Accessibility: `Switch` is `Role::Switch`, `Checkbox` is `CheckBox` and
//! `Radio` is `RadioButton`; the label is the name and the checked state is
//! reported as toggled (`Mixed` too). The whole row is one tab stop;
//! Enter/Space (or a click on the label) activates it. A switch flips, a
//! mixed or unchecked checkbox checks, and a radio only selects and never
//! clears. Disabled controls leave the tab order and ignore input (GPUI has no
//! disabled attribute). The row reserves `space::S2 + focus_ring` around its
//! content (layout-neutral, so it is also a larger hit area) and the focus
//! ring sits at that edge, following the row radius; state shows in the knob
//! position / check / dash / dot as well as colour. The host owns grouping, so
//! arrow-key navigation between radios is not provided here.
use crate::{
    ui::motion::{
        interaction::{mix, state_spring, state_spring_free},
        transition::{FEEDBACK, TOGGLE},
    },
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::pressable::{Pressable, ToggleState},
    ui::theme::motion::entry::CHECK_SCALE_FROM,
    ui::theme::typography::{TextRole, TypeExt},
    ui::theme::{
        ControlSize, Palette, layout::controls, lighting, metrics, opacity, palette, radius, space,
    },
};
use gpui::{prelude::*, *};
use std::rc::Rc;
type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    label: SharedString,
    checked: ToggleState,
    disabled: bool,
    handler: Option<ToggleHandler>,
    role: Role,
    label_hidden: bool,
}
impl Checkbox {
    /// `checked` is a `bool` or a [`ToggleState`] (`Mixed` for a partial set).
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        checked: impl Into<ToggleState>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            checked: checked.into(),
            disabled: false,
            handler: None,
            role: Role::CheckBox,
            label_hidden: false,
        }
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// Draw only the indicator; the label stays the accessible name. For rows
    /// that already show the name in their own column.
    pub fn label_hidden(mut self, hidden: bool) -> Self {
        self.label_hidden = hidden;
        self
    }
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.handler = Some(Rc::new(handler));
        self
    }
}

/// Track (or box) colours of a toggle: `(off, on)`. Off is a sunken
/// `surface_5` track (switch) or a raised `surface_4` box; on is the lamp.
/// Disabled toggles dim their whole indicator instead.
fn toggle_fill(role: Role, p: &Palette) -> (Hsla, Hsla) {
    let off = if role == Role::Switch {
        p.surface_5
    } else {
        p.surface_4
    };
    (off, p.accent)
}

impl RenderOnce for Checkbox {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let state = self.checked;
        let on = state.is_on();
        let indicator = match self.role {
            Role::Switch => switch_indicator(on, cx),
            Role::RadioButton => radio_indicator(on, cx),
            _ => check_indicator(state, cx),
        };
        let indicator = div()
            .flex_none()
            .when(self.disabled, |el| el.opacity(opacity::DISABLED_LAMP))
            .child(indicator);
        let ink = if self.disabled { p.ink_4 } else { p.ink_1 };
        let inset = space::S2;
        let radio = self.role == Role::RadioButton;
        let handler = self.handler;
        Pressable::new(self.id, self.role)
            .name(self.label.clone())
            .toggled(state)
            .disabled(self.disabled)
            .flex()
            .items_center()
            .gap(space::S8)
            .h(m.control(ControlSize::Sm) + inset * 2.)
            // An indicator on its own is narrower than a touch or TV target:
            // the hit area grows around it, the drawn control does not.
            .when(self.label_hidden, |el| {
                el.min_w(m.min_target).justify_center()
            })
            .p(inset)
            .m(-inset)
            .rounded(radius::CONTROL + inset)
            .child(indicator)
            .when(!self.label_hidden, |el| {
                el.child(div().text(TextRole::Body).text_color(ink).child(self.label))
            })
            .when_some(handler, |el, handler| {
                el.on_click(move |_, window, cx| handler(radio || !on, window, cx))
            })
    }
}

/// A 34x20 sunken pill; the white knob springs across (with a small
/// overshoot) and the track blends to the lamp.
fn switch_indicator(checked: bool, cx: &App) -> AnyElement {
    let p = *palette(cx);
    let (off, on) = toggle_fill(Role::Switch, &p);
    let inset = (controls::SWITCH_HEIGHT - controls::SWITCH_KNOB) / 2.;
    let travel = controls::SWITCH_WIDTH - controls::SWITCH_KNOB - inset * 2.;
    let knob = div()
        .absolute()
        .top(inset)
        .size(controls::SWITCH_KNOB)
        .rounded(radius::PILL)
        .bg(p.knob)
        .shadow(lighting::knob(&p));
    // Retargets from the current position when the setting changes mid-slide.
    let knob = state_spring_free(knob, "switch-knob", checked, TOGGLE, cx, move |el, t| {
        el.left(inset + travel * t)
    });
    let track = div()
        .relative()
        .w(controls::SWITCH_WIDTH)
        .h(controls::SWITCH_HEIGHT)
        .rounded(radius::PILL)
        .shadow(lighting::well(&p))
        .child(knob);
    state_spring(
        track,
        "switch-track",
        checked,
        FEEDBACK,
        cx,
        move |el, t| el.bg(mix(off, on, t)),
    )
}

/// An 18 px rounded box one tone up; checking fills it with the lamp and the
/// check (or the mixed dash) pops in from `scale(.6)`.
fn check_indicator(state: ToggleState, cx: &App) -> AnyElement {
    let p = *palette(cx);
    let (off, on) = toggle_fill(Role::CheckBox, &p);
    let marked = state != ToggleState::Off;
    let glyph = if state == ToggleState::Mixed {
        IconName::Minus
    } else {
        IconName::Check
    };
    let mark = div()
        .flex()
        .items_center()
        .justify_center()
        .size(controls::CHECK_BOX);
    let mark = state_spring_free(mark, "check-mark", marked, TOGGLE, cx, move |el, t| {
        let shown = t.clamp(0.0, 1.0);
        el.child(
            Icon::new(glyph)
                .size(controls::CHECK_GLYPH)
                .color(p.accent_ink.opacity(shown))
                .scale(CHECK_SCALE_FROM + (1.0 - CHECK_SCALE_FROM) * t),
        )
    });
    let tile = div()
        .size(controls::CHECK_BOX)
        .rounded(radius::CHIP)
        .shadow(lighting::rim(&p))
        .child(mark);
    state_spring(tile, "check-box", marked, FEEDBACK, cx, move |el, t| {
        el.bg(mix(off, on, t))
    })
}

/// An 18 px round box one tone up; selecting fills it with the lamp and an
/// ink dot pops in.
fn radio_indicator(selected: bool, cx: &App) -> AnyElement {
    let p = *palette(cx);
    let (off, on) = toggle_fill(Role::RadioButton, &p);
    let dot = div().size(space::S6).rounded(radius::PILL).bg(p.accent_ink);
    let dot = state_spring_free(dot, "radio-dot", selected, TOGGLE, cx, move |el, t| {
        el.opacity(t.clamp(0.0, 1.0)).size(space::S6 * t.max(0.0))
    });
    let tile = div()
        .size(controls::CHECK_BOX)
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius::PILL)
        .shadow(lighting::rim(&p))
        .child(dot);
    state_spring(tile, "radio-box", selected, FEEDBACK, cx, move |el, t| {
        el.bg(mix(off, on, t))
    })
}

/// Immediate boolean setting with a round sliding knob.
#[derive(IntoElement)]
pub struct Switch(Checkbox);
impl Switch {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, checked: bool) -> Self {
        let mut control = Checkbox::new(id, label, checked);
        control.role = Role::Switch;
        Self(control)
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.0 = self.0.disabled(disabled);
        self
    }
    /// See [`Checkbox::label_hidden`].
    pub fn label_hidden(mut self, hidden: bool) -> Self {
        self.0 = self.0.label_hidden(hidden);
        self
    }
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.0 = self.0.on_change(handler);
        self
    }
}
impl RenderOnce for Switch {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

/// Controlled single-choice option. Selecting an already-selected option never clears it.
/// The host owns the group selection and deselects sibling options.
#[derive(IntoElement)]
pub struct Radio(Checkbox);
impl Radio {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: bool) -> Self {
        let mut control = Checkbox::new(id, label, selected);
        control.role = Role::RadioButton;
        Self(control)
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.0 = self.0.disabled(disabled);
        self
    }
    pub fn on_select(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.0 = self.0.on_change(move |_, window, cx| handler(window, cx));
        self
    }
}
impl RenderOnce for Radio {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    use super::{Radio, Switch};
    use gpui::{
        AppContext, Context, InputEvent, IntoElement, ParentElement, Render, Styled,
        TestAppContext, Window,
    };
    use std::{cell::Cell, rc::Rc};

    struct Fixture {
        checked: bool,
        radio: bool,
        disabled: bool,
        changed: Rc<Cell<Option<bool>>>,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changed = self.changed.clone();
            if self.radio {
                Radio::new("option", "Example", self.checked)
                    .disabled(self.disabled)
                    .on_select(move |_, _| changed.set(Some(true)))
                    .into_any_element()
            } else {
                Switch::new("option", "Example", self.checked)
                    .disabled(self.disabled)
                    .on_change(move |value, _, _| changed.set(Some(value)))
                    .into_any_element()
            }
        }
    }

    #[test]
    fn keyboard_toggles_a_focused_switch_unless_disabled() {
        for (disabled, expected) in [(false, Some(true)), (true, None)] {
            let mut cx = TestAppContext::single();
            cx.update(crate::ui::theme::init);
            let changed = Rc::new(Cell::new(None));
            let window = cx.add_window({
                let changed = changed.clone();
                move |_, _| Fixture {
                    checked: false,
                    radio: false,
                    disabled,
                    changed,
                }
            });
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                window.focus_next(cx);
            })
            .unwrap();
            for key in ["space", "enter"] {
                changed.set(None);
                let keystroke = gpui::Keystroke::parse(key).unwrap();
                cx.update_window(window.into(), |_, window, cx| {
                    window.dispatch_event(
                        gpui::KeyDownEvent {
                            keystroke: keystroke.clone(),
                            is_held: false,
                            prefer_character_input: false,
                        }
                        .to_platform_input(),
                        cx,
                    );
                    window.dispatch_event(gpui::KeyUpEvent { keystroke }.to_platform_input(), cx);
                })
                .unwrap();
                assert_eq!(changed.get(), expected, "{key} disabled={disabled}");
            }
        }
    }

    #[test]
    fn labels_toggle_switches_and_select_radios_without_clearing() {
        for (radio, checked, disabled, expected) in [
            (false, false, false, Some(true)),
            (false, true, false, Some(false)),
            (true, false, false, Some(true)),
            (true, true, false, Some(true)),
            (false, false, true, None),
            (true, false, true, None),
        ] {
            let mut cx = TestAppContext::single();
            cx.update(crate::ui::theme::init);
            let changed = Rc::new(Cell::new(None));
            let window = cx.add_window({
                let changed = changed.clone();
                move |_, _| Fixture {
                    checked,
                    radio,
                    disabled,
                    changed,
                }
            });
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                let position = gpui::point(gpui::px(40.0), gpui::px(12.0));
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
                changed.get(),
                expected,
                "radio={radio}, checked={checked}, disabled={disabled}"
            );
        }
    }

    /// A bare indicator is 38 px wide on pointer and reaches the 48 px
    /// target on touch and TV.
    #[test]
    fn a_hidden_label_keeps_a_full_touch_target() {
        use crate::ui::theme::Density;
        for (density, hit) in [
            (Density::Pointer, false),
            (Density::Touch, true),
            (Density::Tv, true),
        ] {
            let mut cx = TestAppContext::single();
            cx.update(crate::ui::theme::init);
            cx.update(|cx| crate::ui::theme::set_density(density, cx));
            let changed = Rc::new(Cell::new(None));
            let window = cx.add_window({
                let changed = changed.clone();
                move |_, _| Bare { changed }
            });
            cx.update_window(window.into(), |_, window, cx| {
                window.draw(cx).clear(cx);
                let position = gpui::point(gpui::px(44.0), gpui::px(12.0));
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
            assert_eq!(changed.get().is_some(), hit, "{density:?}");
        }
    }

    struct Bare {
        changed: Rc<Cell<Option<bool>>>,
    }
    impl Render for Bare {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let changed = self.changed.clone();
            // A column of `items_start` so the row keeps its own width.
            gpui::div().flex().items_start().child(
                Switch::new("bare", "Example", false)
                    .label_hidden(true)
                    .on_change(move |value, _, _| changed.set(Some(value))),
            )
        }
    }
}
