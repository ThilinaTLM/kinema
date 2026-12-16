//! `overlays` and `overlays-menu` scenes: `overlay::Anchored` placements, and
//! an open popover (`overlays`) or menu (`overlays-menu`) in the presentation
//! the window asks for. At pointer density, and at any width other than
//! compact, both are anchored; `--density touch` at phone size shows them as
//! bottom sheets.
use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{prelude::*, *};

use crate::ui::{
    primitives::{
        button::{Button, ButtonVariant},
        icon::IconName,
        menu::{Menu, MenuItem},
        overlay::{self, Alignment, Anchored, Layer, Placement, Presentation, Side},
        popover::{Popover, PopoverHandle},
        progress::Progress,
    },
    theme::{
        self, radius, space as s,
        typography::{TextSize, TypeExt, Weight},
    },
};

pub struct OverlayScene {
    menu_scene: bool,
    popover: Rc<RefCell<Option<PopoverHandle>>>,
    menu: Option<Entity<Menu>>,
    _menu_dismissed: Option<Subscription>,
    _startup: Task<()>,
}

fn item(label: &'static str, shortcut: Option<&'static str>, checked: bool) -> MenuItem {
    MenuItem::Action {
        label: label.into(),
        shortcut: shortcut.map(Into::into),
        icon: None,
        disabled_reason: None,
        checked,
        handler: Rc::new(|_, _| {}),
    }
}

fn sort_menu() -> Vec<MenuItem> {
    vec![
        item("Recently added", None, true),
        item("Title", Some("Ctrl+1"), false),
        item("Release date", Some("Ctrl+2"), false),
        MenuItem::Separator,
        MenuItem::Submenu {
            label: "Group by".into(),
            items: vec![item("Kind", None, false), item("Year", None, false)],
        },
        MenuItem::Action {
            label: "Rating".into(),
            shortcut: None,
            icon: None,
            disabled_reason: Some("No ratings in this collection".into()),
            checked: false,
            handler: Rc::new(|_, _| {}),
        },
    ]
}

impl OverlayScene {
    pub fn new(menu_scene: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let popover: Rc<RefCell<Option<PopoverHandle>>> = Rc::default();
        // Open after the first frames, as a user would (a menu opened before
        // the window settles is dismissed by its bounds change).
        let handle = popover.clone();
        let startup = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.menu_scene {
                    this.open_menu(window, cx);
                } else if let Some(handle) = handle.borrow().clone() {
                    handle.show(window, cx);
                }
            });
        });
        Self {
            menu_scene,
            popover,
            menu: None,
            _menu_dismissed: None,
            _startup: startup,
        }
    }

    fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let menu = cx.new(|cx| Menu::new(sort_menu(), window, cx).label("Sort"));
        self._menu_dismissed = Some(cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        }));
        self.menu = Some(menu);
        cx.notify();
    }
}

/// A plain anchor box with a tag placed against it.
fn specimen(
    id: &'static str,
    label: &'static str,
    placement: Placement,
    p: theme::Palette,
    height: Pixels,
) -> impl IntoElement {
    let tag = div()
        .px(s::S8)
        .py(s::S4)
        .rounded(radius::SM)
        .bg(p.popover)
        .border(theme::size::HAIRLINE)
        .border_color(p.input)
        .text(TextSize::Xs)
        .text_color(p.muted_foreground)
        .child(label);
    div()
        .relative()
        .w(theme::layout::controls::MENU_MIN_WIDTH / 2.)
        .h(height)
        .rounded(radius::MD)
        .bg(p.selection)
        .border(theme::size::HAIRLINE)
        .border_color(p.primary)
        .child(
            // Below the popover and menu layers, which may cover the window
            // as bottom sheets.
            Anchored::parent(id)
                .placement(placement)
                .layer(Layer::Popover)
                .child(tag),
        )
}

impl Render for OverlayScene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let presentation = match overlay::presentation(window, cx) {
            Presentation::Anchored => "Anchored",
            Presentation::BottomSheet => "Bottom sheet",
        };
        let note = format!(
            "Presentation for this window: {presentation} (density {}).",
            m.density.name()
        );
        let anchor = m.control(theme::ControlSize::Md);
        let mut page =
            div()
                .size_full()
                .relative()
                .flex()
                .flex_col()
                .gap(s::S24)
                .px(m.page_inset.x)
                .py(m.page_inset.y)
                .child(div().text(TextSize::Lg).weight(Weight::Semibold).child(
                    if self.menu_scene {
                        "Overlays · menu"
                    } else {
                        "Overlays · placement and popover"
                    },
                ))
                .child(div().text_color(p.muted_foreground).child(note))
                // Bottom-right corner: a bottom placement that does not fit flips
                // up and slides left into the margin. Before the popover, so it
                // paints below it.
                .child(
                    div()
                        .absolute()
                        .bottom(m.page_inset.y)
                        .right(m.page_inset.x)
                        .child(specimen(
                            "place-flipped",
                            "Bottom · start, flipped",
                            Placement::BOTTOM_START,
                            p,
                            anchor,
                        )),
                );
        if self.menu_scene {
            let trigger = Button::new("overlays-sort", "Sort")
                .variant(ButtonVariant::Secondary)
                .icon(IconName::ChevronDown)
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.menu.is_none() {
                        this.open_menu(window, cx);
                    }
                }));
            page = page.child(
                div()
                    .flex()
                    .child(div().relative().child(trigger).when_some(
                        self.menu.clone(),
                        |el, menu| {
                            el.child(
                                Anchored::parent("overlays-sort-menu")
                                    .presentation(menu.read(cx).presentation())
                                    .child(menu),
                            )
                        },
                    )),
            );
        } else {
            let handle = self.popover.clone();
            page = page
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(s::S48 * 3.)
                        .py(s::S32)
                        .px(s::S48 * 2.)
                        .child(specimen(
                            "place-bottom-start",
                            "Bottom · start",
                            Placement::BOTTOM_START,
                            p,
                            anchor,
                        ))
                        .child(specimen(
                            "place-bottom-end",
                            "Bottom · end",
                            Placement::BOTTOM_END,
                            p,
                            anchor,
                        ))
                        .child(specimen(
                            "place-top-center",
                            "Top · center",
                            Placement::new(Side::Top, Alignment::Center),
                            p,
                            anchor,
                        ))
                        .child(specimen(
                            "place-start-center",
                            "Start · center",
                            Placement::new(Side::Start, Alignment::Center),
                            p,
                            anchor,
                        ))
                        .child(specimen(
                            "place-end-center",
                            "End · center",
                            Placement::new(Side::End, Alignment::Center),
                            p,
                            anchor,
                        )),
                )
                .child(
                    div().flex().flex_col().items_start().child(
                        Popover::new("overlays-popover")
                            .label("Transfers")
                            .trigger(Button::new("overlays-transfers", "Transfers"))
                            .on_handle(move |popover| *handle.borrow_mut() = Some(popover))
                            .content(
                                // A fixed width that still fits a phone-wide sheet.
                                div()
                                    .w(theme::size::POPOVER_WIDTH)
                                    .max_w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(s::S8)
                                    .child(
                                        div()
                                            .text(TextSize::Lg)
                                            .weight(Weight::Semibold)
                                            .child("Transfers"),
                                    )
                                    .child("North Harbor · S01E02")
                                    .child(
                                        div()
                                            .text(TextSize::Sm)
                                            .text_color(p.muted_foreground)
                                            .child("Downloading 1.4 / 4.2 GiB · serving"),
                                    )
                                    .child(Progress::new("overlays-progress", 0.33))
                                    // In a row: a `Button` that is a direct child
                                    // of this column collapses the panel's height.
                                    .child(
                                        div().flex().child(
                                            Button::new("overlays-cancel", "Cancel transfer")
                                                .variant(ButtonVariant::Ghost),
                                        ),
                                    ),
                            ),
                    ),
                );
        }
        page
    }
}
