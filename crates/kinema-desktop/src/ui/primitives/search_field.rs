//! Search editor with cancellable, generation-checked live queries.
//!
//! Accessibility: the inner field is a `SearchInput` named "Search" (its
//! placeholder may refine the hint). Tab moves from the field to the clear
//! button, which appears only for non-empty text, is a named `Button`, and is
//! activated with Enter/Space or a click; clearing returns focus to the field.
//! Focus draws the field's inset lamp ring inside its edge (a well, see
//! [`field`](super::field)); the clear button is a [`Pressable`] with its own
//! halo. The header field is glass instead of a well and fades to the glass
//! hover fill like the other header controls; it shows the same focus ring.
use crate::{
    ui::motion::{
        interaction::{StateFill, hover_state},
        transition::FEEDBACK,
    },
    ui::primitives::Pressable,
    ui::primitives::field::{FieldState, field_look},
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::kbd::Kbd,
    ui::primitives::text_input::{TextInput, TextInputEvent},
    ui::theme::layout::controls::{FIELD_GLYPH, FIELD_PAD_X},
    ui::theme::{ControlSize, Density, lighting, metrics, palette, radius, space},
};
use gpui::{prelude::*, *};

/// Live queries are delayed; submissions are immediate. Read the query via `text`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchFieldEvent {
    Changed,
    Submitted,
}
impl EventEmitter<SearchFieldEvent> for SearchField {}

pub struct SearchField {
    input: Entity<TextInput>,
    clear_focus: FocusHandle,
    generation: u64,
    debounce: Option<Task<()>>,
    shortcut_hint: Option<SharedString>,
    toolbar: bool,
    _subscription: Subscription,
}
impl SearchField {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_chromeless(true, cx);
            input.set_search_role(true, cx);
            input.set_label("Search", cx);
            input
        });
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                TextInputEvent::Changed => {
                    this.generation = this.generation.wrapping_add(1);
                    let generation = this.generation;
                    this.debounce = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(crate::ui::theme::motion::timing::SEARCH_DEBOUNCE)
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            if this.generation == generation {
                                cx.emit(SearchFieldEvent::Changed);
                            }
                        });
                    }));
                    cx.notify();
                }
                TextInputEvent::Submitted => {
                    this.cancel_debounce();
                    cx.emit(SearchFieldEvent::Submitted);
                }
                TextInputEvent::Cancelled => {
                    this.input.update(cx, |input, cx| input.set_text("", cx));
                    window.blur(cx);
                }
                _ => {}
            });
        Self {
            input,
            clear_focus: cx.focus_handle().tab_stop(true),
            generation: 0,
            debounce: None,
            shortcut_hint: None,
            toolbar: false,
            _subscription: subscription,
        }
    }
    /// Trailing key hint (e.g. "Ctrl K"), shown only while the field is empty
    /// and the user has a keyboard (pointer density).
    pub fn shortcut_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.shortcut_hint = Some(hint.into());
        self
    }
    /// Floating-header geometry and glass material (see [`toolbar`]).
    pub fn toolbar_style(mut self) -> Self {
        self.toolbar = true;
        self
    }
    pub fn set_shortcut_hint(&mut self, hint: Option<SharedString>, cx: &mut Context<Self>) {
        self.shortcut_hint = hint;
        cx.notify();
    }
    fn cancel_debounce(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.debounce = None;
    }
    pub fn text<'a>(&'a self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }
    pub fn input(&self) -> Entity<TextInput> {
        self.input.clone()
    }
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_text(text, cx));
    }
    pub fn set_placeholder(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_placeholder(text, cx));
    }
}
impl Focusable for SearchField {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}
impl Render for SearchField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *palette(cx);
        let m = metrics(cx);
        let nonempty = !self.text(cx).is_empty();
        let focus = self.input.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let (hovered, on_hover) = hover_state("kinema-search-field", window, cx);
        let (fill, hover, light) = if self.toolbar {
            let (fill, hover, _) = p.glass();
            let light = if focused {
                lighting::field_focus(&p)
            } else {
                lighting::rim(&p)
            };
            (fill, hover, light)
        } else {
            let (fill, light) = field_look(
                FieldState {
                    focused,
                    hovered,
                    ..Default::default()
                },
                &p,
            );
            (fill, fill, light)
        };
        let corner = if self.toolbar {
            radius::POSTER
        } else {
            radius::CONTROL
        };
        let field = div()
            .id("kinema-search-field")
            .relative()
            .flex()
            .items_center()
            .gap(space::S8)
            .h(if self.toolbar {
                m.toolbar_control()
            } else {
                m.control(ControlSize::Md)
            })
            .w_full()
            .pl(if self.toolbar {
                space::S12
            } else {
                FIELD_PAD_X
            })
            .pr(space::S4)
            .rounded(corner)
            .on_hover(on_hover)
            .shadow(light)
            .text_color(if focused { p.ink_2 } else { p.ink_3 })
            .child(Icon::new(IconName::Search).size(FIELD_GLYPH).inherit())
            .child(div().flex_1().min_w(Pixels::ZERO).child(self.input.clone()))
            .when_some(
                self.shortcut_hint
                    .clone()
                    .filter(|_| !nonempty && m.density == Density::Pointer),
                |s, hint| s.child(div().flex_none().mr(space::S4).child(Kbd::new(hint))),
            )
            .when(nonempty, |s| {
                s.child(
                    Pressable::new("clear-search", Role::Button)
                        .name("Clear search")
                        .focus_handle(self.clear_focus.clone())
                        .fill(StateFill::hover(transparent_black(), p.surface_4))
                        .rounded(radius::CHIP)
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            if event.keystroke.key == "enter" || event.keystroke.key == "space" {
                                this.input.update(cx, |input, cx| input.set_text("", cx));
                                this.focus(window, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .size((m.icon_target - space::S4).max(m.min_target))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(IconName::Close).color(p.ink_2))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.input.update(cx, |input, cx| input.set_text("", cx));
                            this.focus(window, cx);
                        })),
                )
            });
        // Only the header field reacts to hover; focus holds the rest fill.
        let fill = if self.toolbar && !focused {
            StateFill::hover(fill, hover)
        } else {
            StateFill::fixed(fill)
        };
        fill.apply(field, "search-field-fill", hovered, true, FEEDBACK, cx)
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(clippy::unwrap_used)]
mod interaction_tests {
    use super::{SearchField, SearchFieldEvent};
    use gpui::TestAppContext;
    use std::{cell::Cell, rc::Rc, time::Duration};

    #[gpui::test]
    fn debounce_supersedes(cx: &mut TestAppContext) {
        cx.update(crate::ui::theme::init);
        let handle = cx.add_window(SearchField::new);
        let changed = Rc::new(Cell::new(0));
        let subscription = cx.update(|cx| {
            let count = changed.clone();
            let root = handle.root(cx).unwrap();
            cx.subscribe(&root, move |_, e: &SearchFieldEvent, _| {
                if *e == SearchFieldEvent::Changed {
                    count.set(count.get() + 1);
                }
            })
        });
        for text in ["one", "two"] {
            handle
                .update(cx, |field, _, cx| {
                    field.set_text(text, cx);
                })
                .unwrap();
            cx.run_until_parked();
            cx.background_executor
                .advance_clock(Duration::from_millis(200));
        }
        cx.run_until_parked();
        assert_eq!(changed.get(), 0);
        cx.background_executor
            .advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert_eq!(changed.get(), 1);
        drop(subscription);
    }
}
