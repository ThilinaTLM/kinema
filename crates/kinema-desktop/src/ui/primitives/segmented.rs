//! Controlled segmented selection, with wraparound arrow-key navigation.
//!
//! Accessibility: a `TabList` (named by [`Segmented::label`]) of `Tab`s with
//! `selected`, name, position and set size. The group has one tab stop; once
//! focused, Left/Up and Right/Down move the selection with wraparound and
//! Home/End jump to the first/last option (selection follows focus, so no
//! Enter/Space is needed). The group draws the one focus ring
//! (`interaction::focus_ring`) inside its track, following the track radius.
//! Options are [`Pressable`] tabs without their own tab stop; unselected ones
//! fade in the `accent` fill on hover. The selected option is a raised pill
//! with accent ink, not colour alone.
use crate::{
    ui::motion::{
        interaction::{StateFill, focus_ring, focus_visible, state_spring},
        transition::FEEDBACK,
    },
    ui::primitives::Icon,
    ui::primitives::Pressable,
    ui::primitives::IconName,
    ui::theme::typography::{TextSize, TypeExt, Weight},
    ui::theme::{ControlSize, elevation, metrics, opacity, palette, radius, size, space},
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
    toolbar: bool,
    label: Option<SharedString>,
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
            toolbar: false,
            label: None,
        }
    }
    /// Leading glyph per option, matched by position.
    pub fn icons(mut self, icons: impl IntoIterator<Item = IconName>) -> Self {
        self.icons = icons.into_iter().collect();
        self
    }
    /// Trailing muted count per option (e.g. results per filter), by position.
    pub fn counts(mut self, counts: impl IntoIterator<Item = Option<usize>>) -> Self {
        self.counts = counts.into_iter().collect();
        self
    }
    /// Floating-header geometry and glass material (see `Palette::glass`).
    pub fn toolbar(mut self) -> Self {
        self.toolbar = true;
        self
    }
    /// Accessible name of the group.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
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
            .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let ring = focus_visible(&focus, window);
        let selected = self
            .options
            .iter()
            .position(|(value, _)| value == &self.selected)
            .unwrap_or(0);
        let options = self.options.clone();
        let keyboard_handler = self.on_change.clone();
        let icons = self.icons;
        let counts = self.counts;
        let muted = p.subtle_foreground;
        let in_toolbar = self.toolbar;
        let group_label = self.label.clone();
        let count = self.options.len();
        let (track, track_edge, height, outer, inner) = if in_toolbar {
            let (fill, _, edge) = p.glass();
            (fill, edge, m.toolbar_control(), radius::LG, radius::MD)
        } else {
            (
                p.secondary,
                p.border,
                m.control(ControlSize::Sm),
                radius::MD,
                radius::SM,
            )
        };
        let content = move |index: usize, label: SharedString, ink: Hsla| {
            div()
                .flex()
                .items_center()
                .gap(space::S6)
                .children(
                    icons
                        .get(index)
                        .map(|icon| Icon::new(*icon).size(m.icon_sm).color(ink)),
                )
                .child(label)
                .children(counts.get(index).copied().flatten().map(|count| {
                    // Counts read as secondary: muted at rest, softened accent when active.
                    let ink = if ink == p.primary_text {
                        ink.opacity(opacity::INK_SOFT)
                    } else {
                        muted
                    };
                    div()
                        .weight(Weight::Regular)
                        .text_color(ink)
                        .child(count.to_string())
                }))
        };
        div()
            .id(self.id)
            .relative()
            .flex()
            .h(height)
            .p(space::S2)
            .rounded(outer)
            .bg(track)
            .border(size::HAIRLINE)
            .border_color(track_edge)
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::TabList)
            .when_some(group_label, |el, label| el.aria_label(label))
            .on_key_down(move |event, window, cx| {
                if let Some(index) = navigate(selected, options.len(), &event.keystroke.key) {
                    cx.stop_propagation();
                    if let Some(handler) = &keyboard_handler {
                        handler(&options[index].0, window, cx);
                    }
                }
            })
                    .children(self.options.into_iter().enumerate().map(
                        |(index, (value, label))| {
                            let active = value == self.selected;
                            let handler = self.on_change.clone();
                            let inactive_ink = p.muted_foreground;
                            let active_ink = p.primary_text;
                            let pill = p.card;
                            let face = div()
                                .absolute()
                                .size_full()
                                .px(space::S12)
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(inner)
                                .text(TextSize::Sm)
                                .weight(Weight::Medium)
                                .when(active, |el| el.shadow(elevation::sm(&p)))
                                .child(content(
                                    index,
                                    label.clone(),
                                    if active {
                                        p.primary_text
                                    } else {
                                        p.muted_foreground
                                    },
                                ));
                            // Selected state is a raised pill that cross-fades, not an underline.
                            let face = state_spring(
                                face,
                                "segment-pill",
                                active,
                                FEEDBACK,
                                cx,
                                move |el, t| {
                                    el.bg(pill.opacity(t))
                                        .text_color(inactive_ink.blend(active_ink.opacity(t)))
                                },
                            );
                            Pressable::new(("segment", index), Role::Tab)
                                .name(label.clone())
                                .selected(active)
                                .tab_stop(false)
                                .fill(if active {
                                    StateFill::fixed(transparent_black())
                                } else {
                                    StateFill::hover(transparent_black(), p.accent)
                                })
                                .h_full()
                                .min_w(space::S32)
                                // Width comes from an invisible copy of the label plus padding.
                                .px(space::S12)
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(inner)
                                .text(TextSize::Sm)
                                .weight(Weight::Medium)
                                .aria_position_in_set(index + 1)
                                .aria_size_of_set(count)
                                .child(div().invisible().child(content(
                                    index,
                                    label,
                                    p.muted_foreground,
                                )))
                                .child(face)
                                .on_click(move |_, window, cx| {
                                    if let Some(handler) = &handler {
                                        handler(&value, window, cx);
                                    }
                                })
                        },
                    ))
            .when(ring, |el| el.child(focus_ring(&p, &m, outer)))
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
