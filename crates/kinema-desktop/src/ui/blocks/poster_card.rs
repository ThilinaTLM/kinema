//! Poster-only production card. Hosts supply metadata, artwork and truthful commands.
//! Subscribe to `CardOpened` for the mouse-up / Enter open handler.
use crate::ui::theme::layout::poster::{
    POSTER_ASPECT, POSTER_CHIP_INSET, POSTER_PLAY, POSTER_PROGRESS, POSTER_SHEEN_REACH,
};
use crate::ui::theme::opacity;
use crate::{
    ui::blocks::state_toggle::{StateToggle, ToggleKind, ToggleStatus},
    ui::motion::{
        self, AnimateExt, CardHover, card_hover as hv,
        interaction::{self, StateFill, focus_visible},
        transition::CROSSFADE,
    },
    ui::primitives::badge::Badge,
    ui::primitives::menu::{ContextMenuExt, MenuItem},
    ui::primitives::{Icon, IconName, Pressable},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{self, Palette, lighting, radius, space as s},
};
use gpui::{prelude::*, *};
use kinema_core::catalog::CardScore;
use std::{sync::Arc, time::Instant};
fn col() -> Div {
    div().flex().flex_col().gap(s::S8)
}
pub struct PosterCard {
    index: usize,
    title: SharedString,
    image: Option<Arc<RenderImage>>,
    art_generation: usize,
    art_from: f32,
    score: Option<CardScore>,
    focus: FocusHandle,
    hovered: bool,
    hover: CardHover,
    origin: Instant,
    pub width: f32,
    pub facts: SharedString,
    pub genres: SharedString,
    pub synopsis: SharedString,
    pub year: SharedString,
    pub series: bool,
    pub menu: Vec<MenuItem>,
    /// Shared personal-state snapshot; `Loading` until the host has a successful read.
    pub membership: ToggleStatus,
    /// Where the user stands with the title, e.g. "S2 E4"; empty shows nothing.
    pub caption: SharedString,
    /// Watched share of what plays next, drawn as a line at the bottom.
    pub progress: Option<f32>,
    /// Offer Play, and removal from Continue watching.
    pub continues: bool,
}
pub struct CardOpened;
impl EventEmitter<CardOpened> for PosterCard {}
/// Desired membership from the top-right toggle; never emitted with `CardOpened`.
pub struct MembershipRequested(pub bool);
impl EventEmitter<MembershipRequested> for PosterCard {}
/// The card's play button: open the title and play what is next.
pub struct PlayRequested;
impl EventEmitter<PlayRequested> for PosterCard {}
/// Remove the title from Continue watching (× or Delete).
pub struct RemoveRequested;
impl EventEmitter<RemoveRequested> for PosterCard {}
/// The personal-state read failed and the user asked to retry it.
pub struct MembershipRetry;
impl EventEmitter<MembershipRetry> for PosterCard {}

impl PosterCard {
    pub fn new(
        index: usize,
        title: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let entity_id = cx.entity_id();
        window
            .on_focus_in(&focus, cx, move |_, cx| cx.notify(entity_id))
            .detach();
        window
            .on_focus_out(&focus, cx, move |_, _, cx| cx.notify(entity_id))
            .detach();
        Self {
            index,
            title: title.into(),
            image: None,
            art_generation: 0,
            art_from: 0.,
            score: None,
            focus,
            hovered: false,
            hover: CardHover::default(),
            origin: Instant::now(),
            width: 190.,
            facts: "".into(),
            genres: "".into(),
            synopsis: "".into(),
            year: "".into(),
            series: false,
            menu: Vec::new(),
            membership: ToggleStatus::Loading,
            caption: "".into(),
            progress: None,
            continues: false,
        }
    }
    pub fn set_title(&mut self, title: impl Into<SharedString>) {
        self.title = title.into();
    }
    /// Set the artwork; returns whether it changed (the host then notifies
    /// the card, which it embeds as a cached view).
    pub fn set_art(&mut self, image: Option<Arc<RenderImage>>) -> bool {
        let changed = match (&self.image, &image) {
            (None, None) => false,
            (Some(old), Some(next)) => !Arc::ptr_eq(old, next),
            _ => true,
        };
        if changed && image.is_some() {
            self.art_generation += 1;
            self.art_from = 0.;
        }
        self.image = image;
        changed
    }
    /// Width and artwork for this frame; returns whether either changed.
    pub fn set_layout(&mut self, width: f32, image: Option<Arc<RenderImage>>) -> bool {
        let resized = self.width != width;
        self.width = width;
        self.set_art(image) || resized
    }
    /// Embed `card` as a cached view of its definite poster size: a hover or
    /// focus change re-renders this card alone, not its siblings in the grid.
    /// The host notifies the card when its inputs change (`set_layout`).
    pub fn cached_in(card: &Entity<Self>, width: f32) -> AnyElement {
        card.clone()
            .cached(
                StyleRefinement::default()
                    .w(px(width))
                    .h(px(width * POSTER_ASPECT)),
            )
            .into_any_element()
    }
    pub fn set_score(&mut self, score: Option<CardScore>) {
        // Scores start at 1.0; a zero is an unrated placeholder, not a score.
        self.score = score.filter(|s| s.value > 0.0);
    }
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus.focus(window, cx);
    }
}
impl Render for PosterCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let dark = Palette::dark();
        let focus = self.focus.clone();
        // Focus on the card or on its Watchlist toggle lights the card.
        let target = self.hovered || focus.contains_focused(window, cx);
        let now = self.origin.elapsed().as_secs_f32() * 1000.;
        let reduced = cx.reduce_motion() || motion::reduced(cx);
        self.hover.set_target(now, target, reduced);
        let hover = self.hover.values(now);
        if !self.hover.settled(now) {
            // Frame-driven so a reversal mid-flight continues from the current value.
            window.request_animation_frame();
        }
        let w = self.width;
        let h = w * POSTER_ASPECT;
        let placeholder = col()
            .absolute()
            .inset_0()
            .justify_center()
            .items_center()
            .p(s::S12)
            .rounded(radius::POSTER)
            .bg(p.surface_2)
            .when(self.image.is_none(), |el| {
                el.child(
                    div()
                        .text(TextRole::Title)
                        .weight(Weight::Semibold)
                        .text_center()
                        .clamp_lines(3)
                        .child(self.title.clone()),
                )
                .when(!self.year.is_empty(), |el| {
                    el.child(div().text_color(p.ink_3).child(self.year.clone()))
                })
            });
        let artwork = self.image.as_ref().map(|image| {
            let image = img(image.clone())
                .object_fit(ObjectFit::Cover)
                .rounded(radius::POSTER)
                .size_full();
            // `img` measures to its natural size even when absolutely positioned,
            // so pin it with a fixed-bounds wrapper instead of insets on the image.
            let frame = |child: AnyElement| {
                div()
                    .absolute()
                    .inset_0()
                    .size_full()
                    .overflow_hidden()
                    .child(child)
                    .into_any_element()
            };
            if reduced {
                self.art_from = 1.;
                frame(image.into_any_element())
            } else {
                let art_from = self.art_from;
                frame(image.animate_with(
                    ("art-fade", self.art_generation),
                    CROSSFADE,
                    cx,
                    move |el, t| el.opacity(art_from + (1. - art_from) * t),
                ))
            }
        });
        // The rating already sits on its chip; the facts line stays plain.
        let meta = if self.facts.is_empty() {
            self.year.clone()
        } else {
            self.facts.clone()
        };
        let meta: SharedString = match (self.caption.is_empty(), meta.is_empty()) {
            (true, _) => meta,
            (false, true) => self.caption.clone(),
            (false, false) => format!("{} · {meta}", self.caption).into(),
        };
        let row = |el: Div, value: f32| {
            el.relative()
                .top(hv::ROW_RISE * (1. - value))
                .opacity(value)
        };
        let [r_title, r_meta, r_genres, r_synopsis] = hover.rows;
        let panel = col()
            .gap(s::S4)
            .absolute()
            .bottom_0()
            .left_0()
            .w_full()
            .px(s::S12)
            .pb(s::S12)
            .pt(s::S32)
            .rounded_b(radius::POSTER)
            .text_color(dark.ink_1)
            .child(
                // Scrim fades on its own so the text rows can rise independently.
                div()
                    .absolute()
                    .inset_0()
                    .rounded_b(radius::POSTER)
                    .opacity(hover.scrim)
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(theme::transparent(dark.scrim), 0.),
                        linear_color_stop(dark.scrim.opacity(opacity::POSTER_SCRIM_PEAK), 0.55),
                    )),
            )
            .child(row(
                div()
                    .text(TextRole::Title)
                    .weight(Weight::Semibold)
                    .clamp_lines(2)
                    .child(self.title.clone()),
                r_title,
            ))
            .when(!meta.is_empty(), |el| {
                el.child(row(
                    div()
                        .text(TextRole::BodySm)
                        .tabular()
                        .text_color(dark.ink_2)
                        .child(meta),
                    r_meta,
                ))
            })
            .when(!self.genres.is_empty(), |el| {
                el.child(row(
                    div()
                        .text(TextRole::BodySm)
                        .text_color(dark.ink_2)
                        .child(self.genres.clone()),
                    r_genres,
                ))
            })
            // The play button needs the room above the facts.
            .when(
                w >= 172. && !self.continues && !self.synopsis.is_empty(),
                |el| {
                    el.child(row(
                        div()
                            .text(TextRole::Body)
                            .clamp_lines(2)
                            .overflow_hidden()
                            .child(self.synopsis.clone()),
                        r_synopsis,
                    ))
                },
            );
        let panel_visible = hover.scrim > 0. || hover.rows.iter().any(|v| *v > 0.);
        let this = cx.entity();
        // Posters never move on hover: the light rises instead. At rest the
        // card sits on `lift_1`; hover blends to `lift_2`, brightens the inner
        // edge and fades a top sheen in. Keyboard focus adds the halo.
        let mut shadow =
            interaction::lerp_shadows(&lighting::lift_1(&p), &lighting::lift_2(&p), hover.light);
        if focus_visible(&self.focus, window, cx) {
            shadow.extend(lighting::halo(&p));
        }
        let edge = interaction::mix(p.poster_edge, p.poster_edge_hover, hover.light);
        // The Watchlist toggle shows at rest only when it says something
        // (saved, writing, unreadable); otherwise it comes with the hover.
        // A status that could not be read stays visible but faint, so it is
        // honest without outshining the artwork.
        let toggle_reveal = match self.membership {
            // Faint only over artwork: on a plain (light) placeholder a faded
            // art chip would vanish.
            ToggleStatus::Failed if self.image.is_some() => {
                opacity::INK_FAINT + (1. - opacity::INK_FAINT) * hover.light
            }
            ToggleStatus::Failed => 1.,
            status if StateToggle::persistent(status) => 1.,
            _ => hover.light,
        };
        // At rest the caption and progress sit on the artwork; on hover the
        // facts panel repeats the caption, so the chip leaves with the light.
        let at_rest = 1. - hover.light;
        let standing = (!self.caption.is_empty() || self.progress.is_some()).then(|| {
            div()
                .absolute()
                .left(POSTER_CHIP_INSET)
                .right(POSTER_CHIP_INSET)
                .bottom(POSTER_CHIP_INSET)
                .flex()
                .flex_col()
                .gap(s::S6)
                .opacity(at_rest)
                .when(!self.caption.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .child(Badge::new(self.caption.clone()).over_art(true)),
                    )
                })
                .when_some(self.progress, |el, value| {
                    el.child(
                        div()
                            .w_full()
                            .h(POSTER_PROGRESS)
                            .rounded(radius::PILL)
                            .bg(dark.art_chip)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(value))
                                    .rounded(radius::PILL)
                                    .bg(dark.accent),
                            ),
                    )
                })
        });
        let action = |id: &'static str, label: String, icon, size: Pixels, glyph: Pixels| {
            Pressable::new((id, self.index), Role::Button)
                .name(label.clone())
                .tooltip(label)
                // The keyboard has Enter, Delete and the menu.
                .tab_stop(false)
                .fill(StateFill::new(dark.art_chip, dark.scrim, dark.scrim))
                .hover_ink(dark.ink_1, dark.accent_hi)
                .size(size)
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius::PILL)
                .child(Icon::new(icon).size(glyph).inherit())
        };
        let m = theme::metrics(cx);
        let actions = (self.continues && hover.light > 0.).then(|| {
            let (play, remove) = (this.clone(), this.clone());
            // Consume pointer events, so an action never opens the card.
            let own = |el: Div| {
                el.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            };
            div()
                .absolute()
                .inset_0()
                .opacity(hover.light)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            own(div()).child(
                                action(
                                    "poster-play",
                                    format!("Play {}", self.title),
                                    IconName::Play,
                                    POSTER_PLAY,
                                    m.icon,
                                )
                                .on_click(move |_, _, cx| {
                                    play.update(cx, |_, cx| cx.emit(PlayRequested))
                                }),
                            ),
                        ),
                )
                .child(
                    own(div())
                        .absolute()
                        .right(POSTER_CHIP_INSET)
                        // Below the Watchlist toggle.
                        .top(POSTER_CHIP_INSET + m.icon_target + s::S4)
                        .child(
                            action(
                                "poster-remove",
                                format!("Remove {} from Continue watching", self.title),
                                IconName::Close,
                                m.icon_target,
                                m.icon_sm,
                            )
                            .on_click(move |_, _, cx| {
                                remove.update(cx, |_, cx| cx.emit(RemoveRequested))
                            }),
                        ),
                )
        });
        let lift = div()
            .size_full()
            .relative()
            .rounded(radius::POSTER)
            .shadow(shadow)
            .child(placeholder)
            .children(artwork)
            .child(
                // Top sheen: a soft key light from above, hover only.
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius::POSTER)
                    .opacity(hover.light)
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(dark.ink_1.opacity(opacity::SHEEN), 0.),
                        linear_color_stop(theme::transparent(dark.ink_1), POSTER_SHEEN_REACH),
                    )),
            )
            .children(standing)
            .when(panel_visible, |el| el.child(panel))
            .children(actions)
            .child(
                // Independent anchors: the optional rating never moves the top-right toggle.
                div()
                    .absolute()
                    .inset_0()
                    .child(
                        div()
                            .absolute()
                            .top(POSTER_CHIP_INSET)
                            .left(POSTER_CHIP_INSET)
                            .flex()
                            .gap(s::S4)
                            .child(Badge::score(self.score).over_art(true))
                            .when(self.series, |el| el.child(Badge::series().over_art(true))),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(POSTER_CHIP_INSET)
                            .right(POSTER_CHIP_INSET)
                            .opacity(toggle_reveal)
                            .child(
                                StateToggle::new(
                                    ("poster-watchlist", self.index),
                                    ToggleKind::Membership,
                                    self.membership,
                                    self.title.clone(),
                                )
                                .over_art(true)
                                .on_change({
                                    let this = this.clone();
                                    move |wanted, _, cx| {
                                        this.update(cx, |_, cx| {
                                            cx.emit(MembershipRequested(wanted))
                                        })
                                    }
                                })
                                .on_retry({
                                    let this = this.clone();
                                    move |_, cx| this.update(cx, |_, cx| cx.emit(MembershipRetry))
                                }),
                            ),
                    ),
            )
            .child(
                // The inner edge: an inset line that brightens on hover.
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius::POSTER)
                    .shadow(lighting::inner_edge(edge)),
            );
        let card = div()
            .id(("poster", self.index))
            .track_focus(&focus)
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(format!(
                "{}{}, {}, {}, {}",
                self.title,
                if self.caption.is_empty() {
                    String::new()
                } else {
                    format!(", {}", self.caption)
                },
                self.year,
                if self.series { "Series" } else { "Movie" },
                self.score
                    .map(|s| format!("{} {:.1}", s.source.label(), s.value))
                    .unwrap_or_else(|| "rating unknown".into())
            ))
            .w(px(w))
            .h(px(h))
            .flex_none()
            .relative()
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .on_click(cx.listener(move |_, _, window, cx| {
                focus.focus(window, cx);
                cx.emit(CardOpened);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // Enter on a child toggle bubbles here; only the card itself opens.
                if !this.focus.is_focused(window) {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "enter" => cx.emit(CardOpened),
                    "delete" if this.continues => cx.emit(RemoveRequested),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(lift);
        let items = self.menu.clone();
        let target_focus = self.focus.clone();
        card.context_menu(("poster-menu", self.index), move |window, cx| {
            target_focus.focus(window, cx);
            items.clone()
        })
    }
}

impl Focusable for PosterCard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(all(test, feature = "ui-probe-test"))]
#[allow(
    clippy::unwrap_used,
    reason = "test setup and event dispatch must succeed"
)]
mod interaction_tests {
    use super::{CardOpened, MembershipRequested, PosterCard, ToggleStatus};
    use crate::ui::theme;
    use gpui::{
        AppContext, InputEvent, KeyDownEvent, KeyUpEvent, Keystroke, MouseButton, MouseDownEvent,
        MouseUpEvent, TestAppContext, WindowHandle, px,
    };
    use kinema_core::catalog::{CardScore, ScoreSource};
    use std::{cell::Cell, rc::Rc};

    type Fixture = (
        TestAppContext,
        WindowHandle<PosterCard>,
        Rc<Cell<usize>>,
        Rc<std::cell::RefCell<Vec<bool>>>,
    );
    fn setup(status: ToggleStatus) -> Fixture {
        setup_with(status, None, false)
    }
    fn setup_with(status: ToggleStatus, rating: Option<CardScore>, series: bool) -> Fixture {
        let mut cx = TestAppContext::single();
        cx.update(theme::init);
        let window = cx.add_window(|window, cx| {
            let mut card = PosterCard::new(0, "Fixture", window, cx);
            card.membership = status;
            card.set_score(rating);
            card.series = series;
            card
        });
        let opened = Rc::new(Cell::new(0));
        let wanted = Rc::new(std::cell::RefCell::new(Vec::new()));
        let entity = window.root(&mut cx).unwrap();
        let (o, w) = (opened.clone(), wanted.clone());
        cx.update(|cx| {
            cx.subscribe(&entity, move |_, _: &CardOpened, _| o.set(o.get() + 1))
                .detach();
            cx.subscribe(&entity, move |_, e: &MembershipRequested, _| {
                w.borrow_mut().push(e.0)
            })
            .detach();
        });
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        (cx, window, opened, wanted)
    }

    fn click(cx: &mut TestAppContext, window: WindowHandle<PosterCard>, x: f32, y: f32) {
        cx.update_window(window.into(), |_, window, cx| {
            let position = gpui::point(px(x), px(y));
            window.dispatch_event(
                MouseDownEvent {
                    position,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseUpEvent {
                    position,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        })
        .unwrap();
    }

    #[test]
    fn toggle_pointer_click_requests_once_without_opening() {
        let (mut cx, window, opened, wanted) = setup(ToggleStatus::Known {
            on: false,
            pending: false,
        });
        // Top-right target: card is 190 px wide; the 28 px control sits 8 px in.
        click(&mut cx, window, 190. - 8. - 14., 8. + 14.);
        assert_eq!(*wanted.borrow(), vec![true]);
        assert_eq!(opened.get(), 0);
        // The card body still opens.
        click(&mut cx, window, 60., 200.);
        assert_eq!(opened.get(), 1);
        assert_eq!(wanted.borrow().len(), 1);
    }

    #[test]
    fn rated_series_cards_keep_toggle_top_right() {
        let (mut cx, window, opened, wanted) = setup_with(
            ToggleStatus::Known {
                on: false,
                pending: false,
            },
            Some(CardScore {
                source: ScoreSource::Imdb,
                value: 8.1,
            }),
            true,
        );
        click(&mut cx, window, 190. - 8. - 14., 8. + 14.);
        assert_eq!(*wanted.borrow(), vec![true]);
        assert_eq!(opened.get(), 0);
    }

    #[test]
    fn toggle_enter_and_space_each_request_once_without_opening() {
        for key in ["enter", "space"] {
            let (mut cx, window, opened, wanted) = setup(ToggleStatus::Known {
                on: true,
                pending: false,
            });
            cx.update_window(window.into(), |_, window, cx| {
                // Card is the first tab stop; the next stop is the toggle.
                window.focus_next(cx);
                window.focus_next(cx);
                window.draw(cx).clear(cx);
            })
            .unwrap();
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
            assert_eq!(*wanted.borrow(), vec![false], "{key}");
            assert_eq!(opened.get(), 0, "{key}");
        }
    }

    #[test]
    fn loading_and_pending_toggles_do_not_write_or_open() {
        for status in [
            ToggleStatus::Loading,
            ToggleStatus::Known {
                on: false,
                pending: true,
            },
        ] {
            let (mut cx, window, opened, wanted) = setup(status);
            click(&mut cx, window, 190. - 8. - 14., 8. + 14.);
            assert!(wanted.borrow().is_empty(), "{status:?}");
            assert_eq!(opened.get(), 0, "{status:?}");
        }
    }
}
