//! Detail page: compact hero (backdrop, poster, chips, actions) and the
//! scrolling page body that hosts the other sections.
use super::layout;
use super::*;
use crate::ui::blocks::{MediaHero, MetaItem, uses_over_art};
use crate::ui::primitives::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::theme::layout::SizeClass;
use crate::ui::theme::typography::{TextRole, TypeExt, Weight};

/// Wraps a page section in the shared frame: the same side gutters and
/// maximum width as the hero content, centred only beyond that width.
pub(super) fn body_shell(child: impl IntoElement, gutter: Pixels) -> Div {
    div().w_full().flex().justify_center().child(
        div()
            .w_full()
            .max_w(geometry::PAGE_MAX_WIDTH)
            .px(gutter)
            .child(child),
    )
}

impl Detail {
    /// Poster face: placeholder title until the image arrives.
    fn poster_face(
        &self,
        title: &BrowseTitle,
        poster_url: Option<&str>,
        cx: &mut App,
    ) -> Stateful<Div> {
        let p = *theme::palette(cx);
        let bounds = self.bounds.clone();
        let mut poster = div()
            .id("detail-hero-poster")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(p.surface_3)
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .px(s::S12)
                    .gap(s::S8)
                    .text_color(p.ink_1)
                    .child(
                        div()
                            .text(TextRole::Title)
                            .weight(Weight::Semibold)
                            .text_center()
                            .child(title.name().to_owned()),
                    )
                    .when_some(title.year(), |el, year| {
                        el.child(
                            div()
                                .text(TextRole::BodySm)
                                .text_color(p.ink_3)
                                .child(year.to_string()),
                        )
                    }),
            );
        if let Some(image) = self.image(poster_url, ArtworkKind::Poster, &self.title.key(), cx) {
            poster = poster.child(
                img(image)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            );
        }
        poster.child(
            canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
                .absolute()
                .inset_0(),
        )
    }

    /// Hero meta line: plain text pieces separated by small dots, with the
    /// certification as a chip. The SERIES marker moves to the overline.
    fn meta_items(parts: Vec<layout::MetaPart>, muted: Hsla) -> Vec<MetaItem> {
        let mut items = Vec::new();
        let parts = parts
            .into_iter()
            .filter(|part| !matches!(part, layout::MetaPart::Kind(_)));
        for (i, part) in parts.enumerate() {
            if i > 0 {
                items.push(MetaItem::Element(
                    div()
                        .flex_none()
                        .size(geometry::META_DOT)
                        .rounded(theme::radius::PILL)
                        .bg(muted)
                        .into_any_element(),
                ));
            }
            items.push(match part {
                layout::MetaPart::Text(text) => {
                    MetaItem::Element(div().child(text).into_any_element())
                }
                layout::MetaPart::Chip(text) => MetaItem::Badge(Badge::new(text)),
                layout::MetaPart::Kind(text) => {
                    MetaItem::Badge(Badge::new(text).tone(BadgeTone::Primary))
                }
            });
        }
        items
    }

    /// What the primary button does, as a label request: Resume when the
    /// embedded player can pick up a saved position.
    fn primary_label(&self, action: &PrimaryAction, cx: &mut Context<Self>) -> labels::Primary {
        match action {
            PrimaryAction::Episodes => labels::Primary::Episodes,
            PrimaryAction::Continue(season, episode) => {
                match self.resume_offered(Some((*season, *episode)), cx) {
                    Some(point) => labels::Primary::Resume {
                        episode: Some((*season, *episode)),
                        at: point.timestamp(),
                    },
                    None => labels::Primary::Continue(*season, *episode),
                }
            }
            PrimaryAction::Streams => match self.resume_offered(None, cx) {
                Some(point) => labels::Primary::Resume {
                    episode: None,
                    at: point.timestamp(),
                },
                None => labels::Primary::Play,
            },
            PrimaryAction::Blocked(_) => labels::Primary::Play,
        }
    }

    /// The accent overline above the title: the kind, and where a saved
    /// position stops when the primary resumes it.
    fn overline(&self, cx: &mut Context<Self>) -> SharedString {
        let action = self.primary_action(cx);
        let stopped_at = match self.primary_label(&action, cx) {
            labels::Primary::Resume { at, .. } => Some(at),
            _ => None,
        };
        labels::overline(self.is_series(), stopped_at.as_deref()).into()
    }

    fn primary_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let action = self.primary_action(cx);
        let icon = match &action {
            PrimaryAction::Episodes => IconName::Tv,
            _ => IconName::Play,
        };
        let text = labels::primary(&self.primary_label(&action, cx));
        let blocked = match &action {
            PrimaryAction::Blocked(reason) => Some(*reason),
            _ => None,
        };
        let mut button = Button::new("detail-primary", text.label.clone())
            .variant(ButtonVariant::Primary)
            .size(ButtonSize::Lg)
            .icon(icon)
            .focus_handle(self.primary_focus.clone())
            .on_click(cx.listener(|this, _, _, cx| this.run_primary(cx)));
        if text.name != text.label {
            button = button.name(text.name.clone()).tooltip(text.name);
        }
        // The reason becomes the tooltip of the disabled button.
        if let Some(reason) = blocked {
            button = button.disabled_because(reason);
        }
        button.into_any_element()
    }

    /// Compact hero: ambient backdrop behind poster, title, chips, key facts,
    /// overview and actions, followed by the inline notices (play panel,
    /// progress-clear confirmation) when there are any.
    pub(super) fn hero(
        &self,
        title: &BrowseTitle,
        status: &MetaStatus,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let class = SizeClass::for_size(viewport);
        let viewport = viewport.width;
        let ten_foot = theme::metrics(cx).type_step > 0;
        let arrangement = layout::hero_arrangement(class, ten_foot);
        let p = self.tinted_palette(cx);
        let (poster_url, backdrop) = self.hero_art(title, cx);
        let over_art = uses_over_art(backdrop.is_some(), theme::theme(cx).mode);
        let poster = self.poster_face(title, poster_url.as_deref(), cx);

        let mut hero_layout = layout::hero_layout(viewport);
        if arrangement.short_poster {
            hero_layout.poster = geometry::HERO_POSTER_SHORT;
        }
        // TV text is already a step up; capitals on top would fill the screen.
        let title_role = match layout::hero_title_role(title.name(), viewport) {
            TextRole::Hero if ten_foot => TextRole::Display,
            role => role,
        };
        let view = self.facts_view(title, cx);
        let mut banner = MediaHero::new("detail-hero", title.name().to_owned())
            .backdrop(backdrop)
            .poster(poster)
            .fade_into(p.canvas)
            .title_role(title_role)
            .stacked(arrangement.stacked)
            .actions_first(arrangement.actions_first)
            .eyebrow(self.overline(cx))
            .frame(gutter(cx), geometry::PAGE_MAX_WIDTH)
            .sizing(hero_layout.poster, hero_layout.overview_max)
            .overview_loading(status.busy && !status.loaded)
            .primary(self.primary_button(cx));
        for item in Self::meta_items(view.meta.clone(), p.ink_4) {
            banner = banner.meta_item(item);
        }
        if let Some(tagline) = view.tagline.clone() {
            banner = banner.tagline(tagline);
        }
        if let Some(facts) = self.key_facts(&view, cx) {
            banner = banner.facts(facts);
        }
        if let Some(text) = title.overview().filter(|o| !o.trim().is_empty()) {
            banner = banner.overview(text.to_owned());
        }
        if let Some(lines) = arrangement.overview_lines {
            banner = banner.overview_lines(lines);
        }
        // Beside the title; on a phone it joins the actions, so the title
        // keeps the width.
        let copy = CopyTitleButton {
            title: title.name().to_owned().into(),
            over_art,
            in_actions: arrangement.stacked,
        };
        let copy = if arrangement.stacked {
            Some(copy)
        } else {
            banner = banner.title_action(copy);
            None
        };
        // Action row: primary, Watched, Watchlist, Favorites, Collections, Refresh, IMDb, then the
        // watched progress as a caption. The buttons share one
        // Button face; Watched and Watchlist collapse to icons when narrow.
        let compact = layout::compact_actions(viewport);
        // Continue and Resume play without the stream list; this is the way back to it.
        if let PrimaryAction::Continue(season, episode) = self.primary_action(cx) {
            banner = banner.secondary(
                Button::new("detail-choose-stream", labels::CHOOSE_STREAM)
                    .size(ButtonSize::Lg)
                    .icon(IconName::Menu)
                    .over_art(over_art)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.choose_stream(season, episode, cx)),
                    ),
            );
        }
        // Watched: the state word or the action; progress is a quiet
        // caption at the end of the row, never part of the label.
        let (watched, caption) = if self.is_series() {
            (
                self.series_watched_toggle(cx),
                self.series_tally(cx)
                    .filter(|_| self.title_id(cx).is_some())
                    .and_then(labels::watched_caption),
            )
        } else {
            (self.movie_hero_toggle(cx), None)
        };
        banner = banner.secondary(
            watched
                .compact(compact)
                .size(ButtonSize::Lg)
                .over_art(over_art),
        );
        // "Add to Watchlist" / "In Watchlist"; a glyph when narrow.
        banner = banner.secondary(
            self.membership_toggle(cx)
                .compact(compact)
                .size(ButtonSize::Lg)
                .over_art(over_art),
        );
        banner = banner.secondary(self.favorite_button(over_art, cx));
        banner = banner.secondary(self.collections_button(over_art, cx));
        banner = banner.secondary(
            Button::new("detail-refresh", "Refresh")
                .size(ButtonSize::Lg)
                .square(true)
                .icon(IconName::Refresh)
                .over_art(over_art)
                .busy(self.refresh_busy(cx))
                .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
        );
        if let Some(id) = title.imdb() {
            let url = format!("https://www.imdb.com/title/{}/", id.as_str());
            banner = banner.secondary(
                Button::new("detail-imdb", "Open on IMDb")
                    .size(ButtonSize::Lg)
                    .square(true)
                    .icon(IconName::ExternalLink)
                    .over_art(over_art)
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }

        if let Some(copy) = copy {
            banner = banner.secondary(copy);
        }

        // Progress is text, not a control: it ends the row.
        if let Some(caption) = caption.filter(|_| !compact) {
            banner = banner.secondary(
                div()
                    .debug_selector(|| "detail-watched-caption".into())
                    .pl(s::S4)
                    .text(TextRole::Label)
                    .tabular()
                    .text_color(p.ink_3)
                    .child(caption),
            );
        }

        let mut section = div()
            .id("detail-hero-body")
            .w_full()
            .flex()
            .flex_col()
            .child(div().w_full().child(banner));
        if let Some(notices) = self.personal_notices(cx) {
            section = section.child(notices);
        }
        let commands = self.hero_commands(cx);
        section
            .context_menu("detail-hero-menu", move |_, _| commands.clone())
            .into_any_element()
    }

    /// The detail page: compact hero, then one scrolling body of facts,
    /// episodes (series) or similar titles (movies), and provenance.
    pub(super) fn overview_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        #[cfg(all(test, feature = "ui-probe-test"))]
        super::work::count(super::work::Section::Overview, 1);
        let title = self.display_title(cx);
        let status = self.meta_status(cx);
        let p = self.tinted_palette(cx);
        let viewport_size = crate::ui::blocks::window_frame::content_size(window, cx);
        let viewport = viewport_size.width;
        let gutter = gutter(cx);
        let width = content_width(viewport, gutter);
        #[cfg(all(test, feature = "ui-probe-test"))]
        let _hero_watch = super::work::stopwatch(super::work::Timed::Hero);
        let hero = self.hero(&title, &status, viewport_size, cx);
        #[cfg(all(test, feature = "ui-probe-test"))]
        drop(_hero_watch);
        let facts = self.facts_section(&title, &status, width, cx);
        let similar = self.recommendations(width, cx);
        let footer = self.metadata_footer(&title, &status, cx);
        // Movies: hero, facts + cast, similar. Series: hero, episodes, then
        // "About the series" (facts + cast), similar.
        let mut scroll = ScrollArea::new("detail-scroll", self.scroll.clone()).child(hero);
        if self.is_series() {
            #[cfg(all(test, feature = "ui-probe-test"))]
            let _watch = super::work::stopwatch(super::work::Timed::EpisodesSection);
            let episodes = self.episodes_section(width, window, cx);
            scroll = scroll
                .child(body_shell(episodes, gutter))
                .child(body_shell(facts, gutter));
        } else {
            scroll = scroll.child(body_shell(facts, gutter));
        }
        // Below the header: only the frame's bottom corners are rounded.
        let corners = crate::ui::blocks::window_frame::page_corners(window, cx);
        crate::ui::blocks::window_frame::rounded_to_frame(div(), corners)
            .size_full()
            .bg(p.canvas)
            .child(
                scroll
                    .child(body_shell(similar, gutter))
                    .child(body_shell(footer, gutter)),
            )
            .into_any_element()
    }
}

/// Icon-only "Copy title" button beside the title; swaps to a check mark and
/// a "Copied" tooltip label briefly after copying.
#[derive(IntoElement)]
struct CopyTitleButton {
    title: SharedString,
    over_art: bool,
    /// In the action row it takes the row's button height.
    in_actions: bool,
}

impl RenderOnce for CopyTitleButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let copied = window.use_keyed_state("detail-copy-title-copied", cx, |_, _| false);
        let is_copied = *copied.read(cx);
        let (icon, label) = if is_copied {
            (IconName::Check, "Copied")
        } else {
            (IconName::Copy, "Copy title")
        };
        let title = self.title;
        let button = Button::icon_button("detail-copy-title", icon, label);
        let button = if self.in_actions {
            button.size(ButtonSize::Lg).square(true)
        } else {
            button
        };
        button
            .over_art(self.over_art)
            .on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(title.to_string()));
                copied.update(cx, |state, cx| {
                    *state = true;
                    cx.notify();
                });
                let copied = copied.clone();
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor()
                            .timer(crate::ui::theme::motion::timing::COPIED_FEEDBACK)
                            .await;
                        copied.update(cx, |state, cx| {
                            *state = false;
                            cx.notify();
                        });
                    })
                    .detach();
            })
    }
}
