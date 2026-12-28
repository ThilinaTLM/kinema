//! Controlled segmented selection: a sunken well with a thumb that glides
//! to the selected option (the `TOGGLE` spring), with wraparound arrow keys.
//!
//! Accessibility: a `TabList` (named by [`Segmented::label`]) of `Tab`s with
//! `selected`, name, position and set size. The group has one tab stop; once
//! focused, Left/Up and Right/Down move the selection with wraparound and
//! Home/End jump to the first/last option (selection follows focus, so no
//! Enter/Space is needed). Keyboard focus shows the focus halo on the
//! selected option. Options are [`Pressable`] tabs without their own tab
//! stop; their ink brightens on hover. The selected option sits on the raised
//! thumb in full ink, not colour alone.
use crate::{
    ui::motion::{focus_reveal, interaction::focus_visible},
    ui::primitives::Icon,
    ui::primitives::IconName,
    ui::primitives::Pressable,
    ui::primitives::indicator::{Indicator, gliding_row},
    ui::theme::layout::controls::SEGMENT_PAD_X,
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{ControlSize, Density, lighting, metrics, palette, radius, space},
};
use gpui::{prelude::*, *};
use std::rc::Rc;

/// Return a target for recognized navigation keys; empty groups never select.
pub fn navigate(index: usize, len: usize, key: &str) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let index = index.min(len - 1);
    match key {
        "left" | "up" => Some(if index == 0 { len - 1 } else { index - 1 }),
        "right" | "down" => Some((index + 1) % len),
        "home" => Some(0),
        "end" => Some(len - 1),
        _ => None,
    }
}
pub type ChangeHandler<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
#[derive(IntoElement)]
pub struct Segmented<T: Clone + PartialEq + 'static> {
    id: ElementId,
    options: Vec<(T, SharedString)>,
    selected: T,
    on_change: Option<ChangeHandler<T>>,
    icons: Vec<IconName>,
    counts: Vec<Option<usize>>,
    size: ControlSize,
    label: Option<SharedString>,
    icon_only: bool,
    disabled: Vec<Option<SharedString>>,
}
impl<T: Clone + PartialEq + 'static> Segmented<T> {
    pub fn new(
        id: impl Into<ElementId>,
        options: impl IntoIterator<Item = (T, SharedString)>,
        selected: T,
    ) -> Self {
        Self {
            id: id.into(),
            options: options.into_iter().collect(),
            selected,
            on_change: None,
            icons: Vec::new(),
            counts: Vec::new(),
            size: ControlSize::Sm,
            label: None,
            icon_only: false,
            disabled: Vec::new(),
        }
    }
    /// Leading glyph per option, matched by position.
    pub fn icons(mut self, icons: impl IntoIterator<Item = IconName>) -> Self {
        self.icons = icons.into_iter().collect();
        self
    }
    /// Show only the glyphs (where given); labels stay the accessible names
    /// and become tooltips. For narrow headers.
    pub fn icon_only(mut self, icon_only: bool) -> Self {
        self.icon_only = icon_only;
        self
    }
    /// Trailing muted count per option (e.g. results per filter), by position.
    pub fn counts(mut self, counts: impl IntoIterator<Item = Option<usize>>) -> Self {
        self.counts = counts.into_iter().collect();
        self
    }
    /// Outer height (default `Sm`; header controls are `Md`).
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }
    /// Accessible name of the group.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// Unavailable options, by position: `Some(reason)` dims the option,
    /// takes it out of clicks and arrow keys, and shows the reason as its
    /// tooltip and accessible description.
    pub fn disabled(mut self, reasons: impl IntoIterator<Item = Option<SharedString>>) -> Self {
        self.disabled = reasons.into_iter().collect();
        self
    }
    pub fn on_change(mut self, handler: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}
impl<T: Clone + PartialEq + 'static> RenderOnce for Segmented<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let focus = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let ring = focus_visible(&focus, window, cx);
        let selected = self
            .options
            .iter()
            .position(|(value, _)| value == &self.selected);
        let current = selected.unwrap_or(0);
        let options = self.options.clone();
        let keyboard_handler = self.on_change.clone();
        let count = self.options.len();
        let blocked: Vec<bool> = (0..count)
            .map(|index| matches!(self.disabled.get(index), Some(Some(_))))
            .collect();
        let keyboard_blocked = blocked.clone();
        let inset = space::S2;
        let tv = m.density == Density::Tv;
        let mark = focus_reveal::mark(&focus, window, cx);
        // Each segment is at least a full hit target; the track grows around
        // it (touch and TV), so the inset never eats into the target.
        let segment = (m.control(self.size) - inset * 2.).max(m.min_target);
        let track = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_none()
            .h(segment + inset * 2.)
            .p(inset)
            .rounded(radius::CONTROL + inset)
            .bg(p.well)
            .shadow(lighting::well(&p))
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::TabList)
            .when_some(self.label.clone(), |el, label| el.aria_label(label))
            .on_key_down(move |event, window, cx| {
                // A remote needs up and down to leave the group.
                if tv && matches!(event.keystroke.key.as_str(), "up" | "down") {
                    return;
                }
                if let Some(index) = navigate(current, options.len(), &event.keystroke.key)
                    .filter(|index| !keyboard_blocked.get(*index).copied().unwrap_or(false))
                {
                    cx.stop_propagation();
                    if let Some(handler) = &keyboard_handler {
                        handler(&options[index].0, window, cx);
                    }
                }
            });
        let items = self
            .options
            .into_iter()
            .enumerate()
            .map(|(index, (value, label))| {
                let active = Some(index) == selected;
                let handler = self.on_change.clone();
                let rest = if active { p.ink_1 } else { p.ink_3 };
                let glyph_only = self.icon_only && self.icons.get(index).is_some();
                let reason = self.disabled.get(index).cloned().flatten();
                let rest = if reason.is_some() { p.ink_4 } else { rest };
                let hover = if reason.is_some() { p.ink_4 } else { p.ink_1 };
                Pressable::new(("segment", index), Role::Tab)
                    .name(label.clone())
                    .selected(active)
                    // The group holds focus, so arrows and the ring follow the selection.
                    .focusable(false)
                    .show_ring(ring && active)
                    .hover_ink(rest, hover)
                    .disabled(blocked[index])
                    .when_some(reason, |el, reason| {
                        el.aria_description(reason.clone()).tooltip(reason)
                    })
                    .h_full()
                    .min_w(m.min_target)
                    .px(SEGMENT_PAD_X)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(space::S6)
                    .rounded(radius::CONTROL)
                    .text(TextRole::Label)
                    .weight(Weight::Semibold)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .children(
                        self.icons
                            .get(index)
                            .map(|icon| Icon::new(*icon).size(m.icon_sm).inherit()),
                    )
                    .when(glyph_only, |el| el.tooltip(label.clone()))
                    .when(!glyph_only, |el| el.child(label))
                    .children(self.counts.get(index).copied().flatten().map(|count| {
                        div()
                            .weight(Weight::Regular)
                            .tabular()
                            .text_color(p.ink_3)
                            .child(count.to_string())
                    }))
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &handler {
                            handler(&value, window, cx);
                        }
                    })
                    .into_any_element()
            })
            .collect();
        track.children(mark).child(gliding_row(
            (self.id, "thumb"),
            div().relative().flex().h_full(),
            items,
            selected,
            Indicator::Thumb {
                fill: p.surface_4,
                radius: radius::CONTROL,
                shadows: lighting::thumb(&p),
            },
            window,
            cx,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::navigate;
    #[test]
    fn navigation_wraps_and_handles_empty_groups() {
        assert_eq!(navigate(0, 0, "right"), None);
        assert_eq!(navigate(0, 2, "left"), Some(1));
        assert_eq!(navigate(1, 2, "right"), Some(0));
        assert_eq!(navigate(1, 2, "home"), Some(0));
        assert_eq!(navigate(0, 2, "end"), Some(1));
        assert_eq!(navigate(0, 1, "left"), Some(0));
        assert_eq!(navigate(99, 2, "right"), Some(0));
        assert_eq!(navigate(0, 2, "enter"), None);
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(clippy::unwrap_used, reason = "test setup must succeed")]
mod interaction_tests {
    use super::Segmented;
    use gpui::{AppContext, Context, IntoElement, Render, TestAppContext, Window};
    use std::{cell::RefCell, rc::Rc};

    struct Fixture {
        selected: u8,
        seen: Rc<RefCell<Vec<u8>>>,
    }
    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let this = cx.entity().downgrade();
            let seen = self.seen.clone();
            Segmented::new(
                "seg",
                [(0u8, "A".into()), (1, "B".into()), (2, "C".into())],
                self.selected,
            )
            .label("Letters")
            .on_change(move |value, _, cx| {
                seen.borrow_mut().push(*value);
                let value = *value;
                let _ = this.update(cx, |fixture, cx| {
                    fixture.selected = value;
                    cx.notify();
                });
            })
        }
    }

    #[gpui::test]
    fn arrows_home_end_move_selection(cx: &mut TestAppContext) {
        cx.update(crate::ui::theme::init);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let handle = cx.add_window({
            let seen = seen.clone();
            move |_, _| Fixture { selected: 0, seen }
        });
        cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            window.focus_next(cx);
        })
        .unwrap();
        for key in ["right", "right", "right", "left", "end", "home"] {
            cx.simulate_keystrokes(handle.into(), key);
            cx.update_window(handle.into(), |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
        }
        assert_eq!(*seen.borrow(), vec![1, 2, 0, 2, 2, 0]);
    }
}
