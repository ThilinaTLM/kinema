//! `components` scene: the definitive gallery of Lamp primitives, laid out
//! like the design board (`docs/proposals/design-language/board.html`):
//! Controls, Menus & toasts, Lists, Loading & progress.
//!
//! Each section is its own entity embedded with `AnyView::cached` at a fixed
//! height. GPUI re-renders a view (and its uncached ancestors) when anything
//! in it animates or is hovered; caching the sections keeps a spinner or a
//! sheen in one section from re-rendering the others every frame.
use std::time::Duration;

use gpui::{prelude::*, *};
use kinema_core::catalog::ScoreSource;

use crate::ui::{
    primitives::alert::AlertTone,
    primitives::{
        Badge, BadgeTone, Card, Field, ListRow, Skeleton, Spinner, Tabs,
        button::{Button, ButtonSize, ButtonVariant},
        icon::IconName,
        menu::{Menu, MenuItem},
        overlay::Presentation,
        progress::Progress,
        search_field::SearchField,
        segmented::Segmented,
        switch::{Checkbox, Switch},
        text_input::TextInput,
        toast::Toast,
        tooltip::tooltip_chip,
    },
    theme::{
        self, radius, space as s,
        typography::{TextRole, TypeExt, TypeSpec, Weight, caps},
    },
};

/// Section heights at the lab's default widths (the cached views are not
/// measured from their content).
const CONTROLS_HEIGHT: f32 = 600.;
const MENUS_HEIGHT: f32 = 450.;
const LISTS_HEIGHT: f32 = 270.;
const LOADING_HEIGHT: f32 = 470.;

/// The board's section title: display face 700, 26/30.
fn section_title(title: &'static str, lede: &'static str, cx: &App) -> Div {
    let p = theme::palette(cx);
    div()
        .flex()
        .flex_col()
        .gap(s::S4)
        .pb(px(18.))
        .child(
            div()
                .type_spec(TypeSpec {
                    family: TextRole::Display.spec().family,
                    size: px(26.),
                    line_height: px(30.),
                    weight: FontWeight(700.),
                })
                .text_color(p.ink_1)
                .child(title),
        )
        .child(
            div()
                .max_w(px(760.))
                .text(TextRole::BodyLg)
                .text_color(p.ink_2)
                .child(lede),
        )
}

/// A board panel: `surface_1`, rim, 20 px padding, an overline heading.
fn panel(title: &'static str, cx: &App) -> Card {
    let p = theme::palette(cx);
    Card::new().p(s::S20).flex().flex_col().gap(px(10.)).child(
        div()
            .pb(s::S4)
            .text(TextRole::Overline)
            .text_color(p.ink_3)
            .child(caps(title)),
    )
}

fn overline(title: &'static str, cx: &App) -> Div {
    div()
        .pt(s::S8)
        .text(TextRole::Overline)
        .text_color(theme::palette(cx).ink_3)
        .child(caps(title))
}

fn row() -> Div {
    div().flex().flex_wrap().items_center().gap(px(10.))
}

fn note(text: &'static str, cx: &App) -> Div {
    div()
        .pt(s::S8)
        .text(TextRole::BodySm)
        .text_color(theme::palette(cx).ink_3)
        .child(text)
}

fn grid2(a: Card, b: Card) -> Div {
    div()
        .flex()
        .gap(s::S20)
        .items_stretch()
        .child(a.flex_1().min_w_0())
        .child(b.flex_1().min_w_0())
}

/// A toggle handler that stores the new value on the section and redraws it.
fn toggle<T: 'static>(
    cx: &mut Context<T>,
    set: impl Fn(&mut T, bool) + 'static,
) -> impl Fn(bool, &mut Window, &mut App) + 'static {
    let weak = cx.weak_entity();
    move |on, _, cx| {
        let _ = weak.update(cx, |this, cx| {
            set(this, on);
            cx.notify();
        });
    }
}

// ── Controls ────────────────────────────────────────────────────────────

struct Controls {
    kind: usize,
    view: usize,
    scope: usize,
    live: bool,
    account: bool,
    hide_watched: bool,
    search: Entity<SearchField>,
    token: Entity<TextInput>,
    limit: Entity<TextInput>,
}

impl Controls {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            let mut field = SearchField::new(window, cx).shortcut_hint("Ctrl K");
            field.set_placeholder("Search movies and series", cx);
            field
        });
        let token = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("TMDB access token", cx);
            input.set_text("fixture-secret-token", cx);
            input.set_secret(true, cx);
            input
        });
        let limit = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("Media limit", cx);
            input.set_text("0.5 GiB", cx);
            input.set_invalid(true, cx);
            input
        });
        Self {
            kind: 0,
            view: 1,
            scope: 0,
            live: true,
            account: true,
            hide_watched: false,
            search,
            token,
            limit,
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Card {
        let md = |id: &'static str, label: &'static str, variant| {
            Button::new(id, label)
                .variant(variant)
                .size(ButtonSize::Md)
                .on_click(|_, _, _| {})
        };
        let sm = |id: &'static str, label: &'static str, variant| {
            Button::new(id, label)
                .variant(variant)
                .on_click(|_, _, _| {})
        };
        panel("Buttons · md 32 / sm 28", cx)
            .child(
                row()
                    .child(md("btn-play", "Play", ButtonVariant::Primary).icon(IconName::Play))
                    .child(md("btn-trailer", "Trailer", ButtonVariant::Secondary))
                    .child(md("btn-ghost", "Ghost", ButtonVariant::Ghost))
                    .child(
                        md("btn-stop", "Stop serving", ButtonVariant::Destructive)
                            .icon(IconName::Close),
                    ),
            )
            .child(
                row()
                    .child(
                        sm("btn-resume", "Resume S1 E3", ButtonVariant::Primary)
                            .icon(IconName::Play),
                    )
                    .child(
                        sm("btn-library", "Library", ButtonVariant::Secondary).icon(IconName::Plus),
                    )
                    .child(sm("btn-watched", "Watched", ButtonVariant::Ghost).icon(IconName::Check))
                    .child(sm("btn-disabled", "Disabled", ButtonVariant::Secondary).disabled(true))
                    .child(sm("btn-busy", "Busy", ButtonVariant::Primary).busy(true)),
            )
            .child(
                row()
                    .child(Button::icon_button(
                        "btn-refresh",
                        IconName::Refresh,
                        "Refresh",
                    ))
                    .child(Button::icon_button(
                        "btn-bell",
                        IconName::Bell,
                        "Notifications",
                    ))
                    .child(Button::icon_button(
                        "btn-settings",
                        IconName::Settings,
                        "Settings",
                    ))
                    .child(
                        Button::icon_button("btn-more", IconName::MoreHorizontal, "More")
                            .variant(ButtonVariant::Secondary),
                    )
                    .child(tooltip_chip(
                        "Refresh catalog".into(),
                        Some("F5".into()),
                        cx,
                    )),
            )
    }

    fn choices(&self, cx: &mut Context<Self>) -> Card {
        panel("Segmented · scope tabs", cx)
            .child(
                row()
                    .child(
                        Segmented::new(
                            "gal-kind",
                            [(0, "Movies".into()), (1, "Series".into())],
                            self.kind,
                        )
                        .icons([IconName::Film, IconName::Tv])
                        .label("Kind")
                        .on_change(cx.listener(
                            |this, value: &usize, _, cx| {
                                this.kind = *value;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        Segmented::new(
                            "gal-view",
                            [
                                (0, "Grid".into()),
                                (1, "List".into()),
                                (2, "Compact".into()),
                            ],
                            self.view,
                        )
                        .label("View")
                        .on_change(cx.listener(
                            |this, value: &usize, _, cx| {
                                this.view = *value;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                Tabs::new(
                    "gal-scope",
                    [(0, "Discover".into()), (1, "Library".into())],
                    self.scope,
                )
                .label("Scope")
                .on_change(cx.listener(|this, value: &usize, _, cx| {
                    this.scope = *value;
                    cx.notify();
                })),
            )
            .child(overline("Toggles", cx))
            .child(
                row()
                    .gap(px(22.))
                    .child(
                        Switch::new("gal-live", "Live search", self.live)
                            .on_change(toggle(cx, |this, on| this.live = on)),
                    )
                    .child(
                        Checkbox::new("gal-account", "In my debrid account", self.account)
                            .on_change(toggle(cx, |this, on| this.account = on)),
                    )
                    .child(
                        Checkbox::new("gal-hide", "Hide watched", self.hide_watched)
                            .on_change(toggle(cx, |this, on| this.hide_watched = on)),
                    ),
            )
    }

    fn fields(&self, cx: &mut Context<Self>) -> Card {
        panel("Fields", cx)
            .child(self.search.clone())
            .child(
                Field::new("TMDB access token")
                    .hint("Stored in the system keyring only.")
                    .child(self.token.clone()),
            )
            .child(
                Field::new("Media limit")
                    .error(Some("Use at least 1 GiB.".into()))
                    .child(div().w(px(160.)).child(self.limit.clone())),
            )
    }

    fn badges(&self, cx: &mut Context<Self>) -> Card {
        panel("Badges · text first, never outlined", cx)
            .child(
                row()
                    .gap(s::S8)
                    .child(Badge::rating(Some(8.1), ScoreSource::Imdb))
                    .child(Badge::rating(Some(7.4), ScoreSource::Tmdb))
                    .children(
                        ["4K", "HDR10", "Dolby Vision", "HEVC"]
                            .into_iter()
                            .map(Badge::quality),
                    )
                    .child(Badge::series()),
            )
            .child(
                row()
                    .gap(s::S8)
                    .child(Badge::status("In account", BadgeTone::Success))
                    .child(Badge::status("Low seeds", BadgeTone::Warning))
                    .child(Badge::status("Failed", BadgeTone::Destructive))
                    .child(Badge::status("Best match", BadgeTone::Primary)),
            )
            .child(note(
                "Quality badges use the display face at an expanded width: reads as \u{201c}spec label\u{201d}, not as a web pill.",
                cx,
            ))
    }
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(section_title(
                "Controls",
                "Every control is a tone with a rim. Hover lightens one step, pressed two; the primary is the lamp and glows on hover. Focus (press Tab) is a halo that never moves layout.",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s::S20)
                    .child(grid2(self.buttons(cx), self.choices(cx)))
                    .child(grid2(self.fields(cx), self.badges(cx))),
            )
    }
}

// ── Menus & toasts ──────────────────────────────────────────────────────

struct Menus {
    menu: Entity<Menu>,
    /// Restarts the timed toast's countdown line every timeout.
    timer: u64,
    _tick: Task<()>,
}

const TOAST_DEMO_TIMEOUT: Duration = Duration::from_secs(5);

fn card_actions() -> Vec<MenuItem> {
    let noop = |_: &mut Window, _: &mut App| {};
    vec![
        MenuItem::Header("North Harbor".into()),
        MenuItem::action("Play", noop)
            .icon(IconName::Play)
            .shortcut("Enter"),
        MenuItem::action("Choose stream", noop).icon(IconName::Menu),
        MenuItem::action("Add to Library", noop).icon(IconName::Bookmark),
        MenuItem::action("Mark watched", noop).icon(IconName::Eye),
        MenuItem::Separator,
        MenuItem::action("Copy title", noop).icon(IconName::Copy),
        MenuItem::action("Open on TMDB", noop).icon(IconName::ExternalLink),
        MenuItem::Separator,
        MenuItem::action("Clear progress", noop)
            .icon(IconName::History)
            .danger(true),
    ]
}

impl Menus {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let previous = window.focused(cx);
        let menu = cx.new(|cx| {
            Menu::presented(card_actions(), Presentation::Anchored, window, cx)
                .label("North Harbor")
                .pinned()
        });
        // A pinned specimen must not keep the focus it takes on creation.
        match previous {
            Some(previous) => previous.focus(window, cx),
            None => window.blur(cx),
        }
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TOAST_DEMO_TIMEOUT).await;
                if this
                    .update(cx, |this, cx| {
                        this.timer += 1;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            menu,
            timer: 0,
            _tick: tick,
        }
    }
}

impl Render for Menus {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toasts = div()
            .w(theme::layout::controls::TOAST_WIDTH)
            .flex()
            .flex_col()
            .gap(s::S12)
            .child(
                Toast::new(
                    ("gal-toast", 0usize),
                    AlertTone::Success,
                    "Added to Library",
                )
                .body("North Harbor")
                .timer(TOAST_DEMO_TIMEOUT, self.timer)
                .on_close(|_, _, _| {}),
            )
            .child(
                Toast::new(
                    ("gal-toast", 1usize),
                    AlertTone::Info,
                    "Removed from Library",
                )
                .body("The Quiet Orbit")
                .action(Button::new("gal-undo", "Undo").on_click(|_, _, _| {}))
                .on_close(|_, _, _| {}),
            )
            .child(
                Toast::new(("gal-toast", 2usize), AlertTone::Error, "Playback problem")
                    .body("The debrid link expired before the player opened.")
                    .action(
                        Button::new("gal-retry", "Retry")
                            .variant(ButtonVariant::Primary)
                            .on_click(|_, _, _| {}),
                    )
                    .on_close(|_, _, _| {}),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(section_title(
                "Menus & toasts",
                "Floating surfaces are one tone up with a strong rim and a deep, soft shadow. No borders, no arrows.",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(s::S24)
                    .child(div().w(px(236.)).child(self.menu.clone()))
                    .child(toasts),
            )
    }
}

// ── Lists ───────────────────────────────────────────────────────────────

struct Lists {
    selected: usize,
}

const STREAMS: [(&str, &[&str], &str, &str, &str); 3] = [
    (
        "North.Harbor.2024.2160p.WEB-DL.DDP5.1.HDR.HEVC",
        &["4K", "HDR"],
        "14.2 GB",
        "1,284 seeds",
        "Torrentio",
    ),
    (
        "North.Harbor.2024.1080p.BluRay.x264.DTS",
        &["1080p"],
        "9.8 GB",
        "611 seeds",
        "Best match",
    ),
    (
        "North.Harbor.2024.720p.WEBRip.AAC",
        &["720p"],
        "2.1 GB",
        "92 seeds",
        "",
    ),
];

impl Render for Lists {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let dot = || div().size(px(3.)).rounded(radius::PILL).bg(p.ink_4);
        let rows = STREAMS
            .iter()
            .enumerate()
            .map(|(i, (title, tags, size, seeds, source))| {
                let detail = div()
                    .flex()
                    .items_center()
                    .gap(s::S8)
                    .tabular()
                    .child(
                        div()
                            .flex()
                            .gap(s::S4)
                            .children(tags.iter().map(|tag| Badge::quality(*tag))),
                    )
                    .child(*size)
                    .child(dot())
                    .child(*seeds)
                    .when(!source.is_empty(), |el| el.child(dot()).child(*source));
                let trailing = match i {
                    0 => Badge::status("In account", BadgeTone::Success).into_any_element(),
                    1 if self.selected == 1 => Button::new("gal-row-play", "Play")
                        .variant(ButtonVariant::Primary)
                        .icon(IconName::Play)
                        .on_click(|_, _, _| {})
                        .into_any_element(),
                    1 => Badge::status("Best match", BadgeTone::Primary).into_any_element(),
                    _ => Badge::status("Low seeds", BadgeTone::Warning).into_any_element(),
                };
                ListRow::new(("gal-row", i), *title)
                    .detail(detail)
                    .trailing(trailing)
                    .selected(self.selected == i)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = i;
                        cx.notify();
                    }))
            });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(section_title(
                "Lists",
                "Streams and settings rows: a raised tone on hover, a lamp marker for selection (never color alone), facts as quiet captions.",
                cx,
            ))
            .child(
                Card::new()
                    .max_w(px(820.))
                    .p(s::S4)
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }
}

// ── Loading & progress ──────────────────────────────────────────────────

struct Loading;

/// Fixture poster tints (the palette the app extracts from artwork).
const TINTS: [Option<u32>; 5] = [
    Some(0x2a1d33),
    Some(0x1d2a33),
    Some(0x33241d),
    None,
    Some(0x1f2b22),
];

impl Render for Loading {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *theme::palette(cx);
        let posters = panel("Poster placeholders · tinted sheen", cx)
            .child(div().flex().gap(px(14.)).children(TINTS.iter().map(|tint| {
                div().flex_1().min_w_0().child(
                    Skeleton::block()
                        .h(px(154.))
                        .tint(tint.map(|c| rgb(c).into())),
                )
            })))
            .child(
                div()
                    .pt(s::S8)
                    .flex()
                    .flex_col()
                    .gap(s::S8)
                    .child(Skeleton::line().w(relative(0.7)))
                    .child(Skeleton::line().w(relative(0.92)))
                    .child(Skeleton::line().w(relative(0.54))),
            );
        let labelled = |label: &'static str, fact: &'static str, bar: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(s::S8)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .text(TextRole::Label)
                                .weight(Weight::Medium)
                                .text_color(p.ink_1)
                                .child(label),
                        )
                        .child(
                            div()
                                .text(TextRole::Caption)
                                .tabular()
                                .text_color(p.ink_3)
                                .child(fact),
                        ),
                )
                .child(bar)
        };
        let buffer = div()
            .relative()
            .w(px(260.))
            .h(px(146.))
            .rounded(radius::POPOVER)
            .overflow_hidden()
            .bg(linear_gradient(
                135.,
                linear_color_stop(rgb(0x2a1d3a), 0.),
                linear_color_stop(rgb(0x0c2b33), 0.6),
            ))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius::POPOVER)
                    .bg(rgba(0x00000059)),
            )
            .child(
                Spinner::new("gal-buffer")
                    .size(px(40.))
                    .color(gpui::white())
                    .label("Buffering"),
            )
            .child(
                div()
                    .absolute()
                    .left(s::S12)
                    .bottom(px(10.))
                    .text(TextRole::Caption)
                    .text_color(gpui::white().opacity(0.8))
                    .child("Buffering · shown after 300 ms"),
            );
        let progress = panel("Progress", cx)
            .gap(px(18.))
            .child(labelled(
                "Downloading North Harbor",
                "6.1 of 14.2 GB · 42 %",
                Progress::new("gal-download", 0.78)
                    .label("Downloading North Harbor")
                    .into_any_element(),
            ))
            .child(labelled(
                "Preparing stream",
                "Resolving with Real-Debrid",
                Progress::indeterminate("gal-prepare")
                    .label("Preparing stream")
                    .into_any_element(),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(26.))
                    .child(Spinner::new("gal-spin-sm"))
                    .child(Spinner::new("gal-spin-md").size(px(34.)))
                    .child(buffer),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(section_title(
                "Loading & progress",
                "Placeholders carry the artwork's own color (from the palette we already extract) with a soft sheen instead of a grey pulse. Progress is a thin lamp with a glowing head. Spinners are rotating arcs (a sprite transform in GPUI: no relayout).",
                cx,
            ))
            .child(grid2(posters, progress))
    }
}

// ── The gallery ─────────────────────────────────────────────────────────

pub struct Gallery {
    controls: Entity<Controls>,
    menus: Entity<Menus>,
    lists: Entity<Lists>,
    loading: Entity<Loading>,
}

impl Gallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            controls: cx.new(|cx| Controls::new(window, cx)),
            menus: cx.new(|cx| Menus::new(window, cx)),
            lists: cx.new(|_| Lists { selected: 1 }),
            loading: cx.new(|_| Loading),
        }
    }
}

fn cached(view: AnyView, height: f32) -> impl IntoElement {
    let mut style = StyleRefinement::default();
    style.size.width = Some(relative(1.).into());
    style.size.height = Some(px(height).into());
    view.cached(style)
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette(cx);
        div()
            .w_full()
            .px(px(28.))
            .pt(px(20.))
            .pb(s::S48)
            .flex()
            .flex_col()
            .gap(px(36.))
            .text_color(p.ink_1)
            .child(cached(self.controls.clone().into(), CONTROLS_HEIGHT))
            .child(cached(self.menus.clone().into(), MENUS_HEIGHT))
            .child(cached(self.lists.clone().into(), LISTS_HEIGHT))
            .child(cached(self.loading.clone().into(), LOADING_HEIGHT))
    }
}
