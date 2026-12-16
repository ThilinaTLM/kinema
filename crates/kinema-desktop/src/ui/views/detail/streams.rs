//! Stream cards, the wide-window inspector and the narrow-window play dock.
//!
//! Selecting never plays. Play (the card's play disc, the inspector or dock
//! button, Enter, double-click or the card menu) starts an inline
//! [`PlaySession`](crate::controllers::play_session) whose progress replaces
//! the footer of the inspector or dock; there is no modal.
//!
//! Keyboard: the list is one tab stop (the selected card); Up/Down, Home/End
//! and PageUp/PageDown move the selection and scroll it into view, Enter plays.
use super::streams_page::{AccountPresence, StreamList, plural, service_name};
use super::*;
use crate::controllers::play_session::{button_slot, player_label};
use crate::ui::blocks::stream_card::{CardAccount, CardChip, HealthMeter, StreamCard, health_ink};
use crate::ui::theme::layout::detail::{
    STREAMS_BANNER_WIDTH, STREAMS_DOCK_CLEARANCE, STREAMS_DOCK_SESSION_WIDTH,
};
use crate::ui::theme::layout::streams::{CARD_GAP, CARDS_PAGE, FACT_KEY_WIDTH, PLATE_HEIGHT};
use crate::ui::theme::typography::{TextRole, TypeExt, Weight};
use crate::{ui::blocks::quality_tile::QualityTile, ui::primitives::segmented::Segmented};
use kinema_core::release::{ReleaseFacts, Tier};
use kinema_core::sources::{DebridKind, InfoHash};
use kinema_core::stream_choice::{Health, bitrate_mbps};

/// Placeholder cards (one loading animation for the region).
pub(super) fn stream_skeleton(compact: bool) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(CARD_GAP)
        .children((0..geometry::STREAM_SKELETON_ROWS).map(move |n| {
            div()
                .w_full()
                .px(s::S12)
                .py(s::S8)
                .flex()
                .items_center()
                .gap(s::S16)
                .child(
                    div()
                        .w(crate::ui::theme::layout::streams::PLATE_WIDTH)
                        .h(PLATE_HEIGHT)
                        .flex_none()
                        .child(Skeleton::block().size_full()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(s::S8)
                        .child(Skeleton::line().w(relative(0.3 + 0.05 * (n % 3) as f32)))
                        .when(!compact, |el| {
                            el.child(Skeleton::line().w(relative(0.6 + 0.05 * (n % 2) as f32)))
                        }),
                )
                .when(!compact, |el| {
                    el.child(
                        div()
                            .w(crate::ui::theme::layout::streams::SIZE_WIDTH)
                            .child(Skeleton::line()),
                    )
                    .child(
                        div()
                            .w(crate::ui::theme::layout::streams::HEALTH_WIDTH)
                            .child(Skeleton::line()),
                    )
                })
        }))
        .into_any_element()
}
/// First row of the filtered, sorted list unless the user's explicit pick is
/// still visible.
pub(super) fn default_selection(
    selected: Option<usize>,
    explicit: bool,
    visible: &[usize],
) -> Option<usize> {
    match selected {
        Some(i) if explicit && visible.contains(&i) => Some(i),
        _ => visible.first().copied(),
    }
}
/// Service to play with: the first account that holds the release, else the
/// first configured account, else `fallback` (the saved setting).
pub(super) fn preferred_service(
    accounts: &[(DebridKind, AccountPresence)],
    hash: Option<&InfoHash>,
    fallback: DebridKind,
) -> DebridKind {
    accounts
        .iter()
        .find(|(_, state)| hash.is_some_and(|h| state.contains(h)))
        .or_else(|| accounts.first())
        .map_or(fallback, |(kind, _)| *kind)
}
/// The selection after a navigation key: `None` for other keys.
pub(super) fn navigate(visible: &[usize], current: Option<usize>, key: &str) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    let at = current
        .and_then(|i| visible.iter().position(|v| *v == i))
        .unwrap_or(0);
    let last = visible.len() - 1;
    let page = 8;
    let next = match key {
        "up" => at.saturating_sub(1),
        "down" => (at + 1).min(last),
        "home" => 0,
        "end" => last,
        "pageup" => at.saturating_sub(page),
        "pagedown" => (at + page).min(last),
        _ => return None,
    };
    Some(visible[next])
}
fn size_label(size: Option<u64>) -> Option<String> {
    size.map(format_bytes)
}
/// "≈ 20 Mb/s", "Season pack", or nothing (unknown runtime or size).
fn size_note(facts: &ReleaseFacts, size: Option<u64>, runtime: Option<u32>) -> Option<String> {
    if facts.pack {
        return Some("Season pack".to_owned());
    }
    bitrate_mbps(size, runtime, false).map(|mbps| format!("\u{2248} {mbps:.0} Mb/s"))
}
/// Card title: the source, with the codec as quieter detail; the cleaned name
/// when the release states neither.
pub(super) fn card_title(facts: &ReleaseFacts) -> (String, Option<&'static str>) {
    match (facts.source_label(), facts.codec_label()) {
        (Some(source), codec) => (source.to_owned(), codec),
        (None, Some(codec)) => (codec.to_owned(), None),
        (None, None) => (facts.name.clone(), None),
    }
}
fn languages_label(facts: &ReleaseFacts) -> Option<String> {
    (!facts.languages.is_empty()).then(|| facts.languages.join(" \u{b7} "))
}

impl Detail {
    /// Explicit user pick (click, Enter, Play): survives re-sorting while visible.
    fn select_stream_row(&mut self, i: usize, cx: &mut Context<Self>) {
        self.stream_page.explicit_selection = true;
        self.apply_stream_selection(i, cx);
        cx.notify();
    }
    /// Keep a valid default selection for the visible rows. Selecting never plays.
    pub(super) fn reconcile_stream_selection(&mut self, visible: &[usize], cx: &mut Context<Self>) {
        let next = default_selection(self.selected, self.stream_page.explicit_selection, visible);
        if next == self.selected {
            if let Some(i) = next
                && self.stream_page.play_service.is_none()
            {
                self.apply_stream_selection(i, cx);
            }
            return;
        }
        self.stream_page.explicit_selection = false;
        match next {
            Some(i) => self.apply_stream_selection(i, cx),
            None => self.selected = None,
        }
    }
    pub(super) fn candidate_hash(&self, i: usize, cx: &App) -> Option<InfoHash> {
        self.coordinator
            .read(cx)
            .sources
            .value()
            .and_then(|s| s.candidates.get(i))
            .map(|c| c.torrent.hash.clone())
    }
    fn saved_service(&self, cx: &App) -> DebridKind {
        self.coordinator
            .read(cx)
            .settings
            .as_ref()
            .map_or(DebridKind::RealDebrid, |s| s.debrid)
    }
    fn apply_stream_selection(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.selected != Some(i) || self.stream_page.play_service.is_none() {
            let hash = self.candidate_hash(i, cx);
            self.stream_page.play_service = Some(preferred_service(
                &self.stream_page.accounts,
                hash.as_ref(),
                self.saved_service(cx),
            ));
            self.stream_page.service_chosen = false;
            self.stream_page.file_detail_open = false;
        }
        self.selected = Some(i);
    }
    pub(super) fn refresh_default_stream_service(&mut self, cx: &mut Context<Self>) {
        if self.stream_page.service_chosen || self.stream_page.play_service.is_none() {
            return;
        }
        let hash = self.selected.and_then(|i| self.candidate_hash(i, cx));
        self.stream_page.play_service = Some(preferred_service(
            &self.stream_page.accounts,
            hash.as_ref(),
            self.saved_service(cx),
        ));
    }
    fn choose_service(&mut self, kind: DebridKind, cx: &mut Context<Self>) {
        self.stream_page.play_service = Some(kind);
        self.stream_page.service_chosen = true;
        cx.notify();
    }
    /// Arrow, Home/End and Page keys on a card: select the next visible card,
    /// focus it and scroll it into view.
    fn navigate_streams(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(sources) = self.coordinator.read(cx).sources.value().cloned() else {
            return false;
        };
        let visible = self.stream_indices(&sources, cx);
        let Some(next) = navigate(&visible, self.selected, key) else {
            return false;
        };
        if let Some(position) = visible.iter().position(|v| *v == next)
            && position >= self.stream_page.limit
        {
            self.stream_page.limit = (position / CARDS_PAGE + 1) * CARDS_PAGE;
        }
        self.select_stream_row(next, cx);
        if let Some(focus) = self.stream_focus.get(next) {
            focus.focus(window, cx);
        }
        let weak = cx.entity().downgrade();
        // Item positions are known after the next layout.
        window.defer(cx, move |_, cx| {
            let _ = weak.update(cx, |this, _| {
                if let Some(item) = this.stream_page.card_items.get(&next) {
                    this.streams_scroll.scroll_to_item(*item);
                }
            });
        });
        true
    }
    /// `from_beginning`: `Some` is an explicit button choice; `None` follows the
    /// default (resume a shown checkpoint unless Play from beginning is pending).
    pub(super) fn play_stream_row(
        &mut self,
        i: usize,
        from_beginning: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        self.select_stream_row(i, cx);
        let switch = self
            .stream_page
            .play_service
            .and_then(|kind| self.activate_debrid(kind, cx));
        let intent = self.play_intent(from_beginning, cx);
        self.start_over_requested = false;
        self.open_stream(i, intent, switch, cx);
    }
    /// Makes `kind` the worker's active debrid account, which preparation reads.
    /// Returns the admitted save generation the play session must outlast; a
    /// UI-only settings edit would leave the worker preparing with the old account.
    pub(super) fn activate_debrid(
        &mut self,
        kind: DebridKind,
        cx: &mut Context<Self>,
    ) -> Option<u64> {
        let mut settings = self.coordinator.read(cx).settings.clone()?;
        if settings.debrid == kind {
            return None;
        }
        settings.debrid = kind;
        self.coordinator.update(cx, |c, cx| {
            let generation =
                c.command(crate::app::AppAction::SaveSettings(settings.clone()), cx)?;
            c.settings = Some(settings);
            Some(generation)
        })
    }
    /// The session currently preparing/launching row `i`, if any.
    fn busy_session_for(&self, i: usize, cx: &App) -> bool {
        self.play
            .as_ref()
            .is_some_and(|(index, session)| *index == i && session.read(cx).busy())
    }
    /// What the card says about account presence: the first service holding
    /// the release, "Checking" while a check runs, otherwise nothing.
    fn card_account(&self, hash: &InfoHash) -> CardAccount {
        if let Some((kind, _)) = self
            .stream_page
            .accounts
            .iter()
            .find(|(_, state)| state.contains(hash))
        {
            return CardAccount::In(format!("In {}", service_name(*kind)).into());
        }
        if self
            .stream_page
            .accounts
            .iter()
            .any(|(_, state)| matches!(state, AccountPresence::Checking))
        {
            return CardAccount::Checking;
        }
        CardAccount::None
    }
    /// The card's accessible name: every fact it shows, in reading order.
    fn card_name(
        &self,
        facts: &ReleaseFacts,
        candidate: &SourceCandidate,
        account: &CardAccount,
        mark: Option<&str>,
        suggested: bool,
    ) -> String {
        let mut parts: Vec<String> = Vec::new();
        let quality: Vec<&str> = facts
            .resolution_label()
            .into_iter()
            .chain(facts.range_names())
            .collect();
        if !quality.is_empty() {
            parts.push(quality.join(" "));
        }
        let (title, detail) = card_title(facts);
        parts.push(detail.map_or(title.clone(), |d| format!("{title} {d}")));
        if facts.cam {
            parts.push("cam copy".into());
        }
        parts.extend(facts.audio_label());
        if let Some(languages) = languages_label(facts) {
            parts.push(format!("names {languages}"));
        }
        if facts.pack {
            parts.push("season pack".into());
        }
        parts.push(size_label(candidate.size).unwrap_or_else(|| "size unknown".into()));
        parts.push(match candidate.seeders {
            Some(n) => format!(
                "{n} {}, {}",
                plural(n as usize, "seeder", "seeders"),
                Health::of(Some(n)).label().to_lowercase()
            ),
            None => "seeders unknown".into(),
        });
        match account {
            CardAccount::In(label) => parts.push(label.to_string()),
            CardAccount::Checking => parts.push("account check pending".into()),
            CardAccount::None => {}
        }
        parts.extend(mark.map(str::to_owned));
        if suggested {
            parts.push("suggested".into());
        }
        parts.join(", ")
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stream_card(
        &self,
        i: usize,
        candidate: &SourceCandidate,
        list: &StreamList,
        _provider: &'static str,
        mark: Option<&'static str>,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let facts = &list.facts[i];
        let focus = self.stream_focus[i].clone();
        let click_focus = focus.clone();
        let account = self.card_account(&candidate.torrent.hash);
        let suggested = list.suggestion.is_some_and(|s| s.index == i);
        let name = self.card_name(facts, candidate, &account, mark, suggested);
        let (title, detail) = card_title(facts);
        let selected = self.selected == Some(i);
        let tab_stop = selected || (self.selected.is_none() && list.visible.first() == Some(&i));
        let runtime = self.stream_runtime(cx);
        let mut card = StreamCard::new(("stream", i), title, name)
            .plate(
                facts.resolution_label(),
                facts.range_label(),
                facts.tier() == Tier::Uhd,
            )
            .title_detail(detail)
            .raw(
                (facts.source_label().is_some() || facts.codec_label().is_some())
                    .then(|| facts.name.clone()),
            )
            .account(account)
            .size(
                size_label(candidate.size),
                size_note(facts, candidate.size, runtime),
            )
            .seeders(candidate.seeders)
            .selected(selected)
            .hovered(self.stream_page.hovered == Some(i))
            .dimmed(facts.cam)
            .compact(compact)
            .tab_stop(tab_stop);
        if facts.cam {
            card = card.chip(
                CardChip::new("Cam copy")
                    .icon(IconName::Warning)
                    .warning()
                    .tooltip("Recorded in a cinema: poor picture and sound"),
            );
        }
        if let Some(audio) = facts.audio_label() {
            card = card.chip(CardChip::new(audio).icon(IconName::Volume));
        }
        if let Some(languages) = languages_label(facts) {
            card = card.chip(CardChip::new(languages).tooltip("Languages named in the release"));
        }
        if facts.pack {
            card = card.chip(
                CardChip::new("Season pack")
                    .icon(IconName::Layers)
                    .tooltip("The whole season: the episode is picked from it"),
            );
        }
        if let Some(mark) = mark {
            card = card.mark(Badge::new(mark).tone(BadgeTone::Primary));
        }
        if self.busy_session_for(i, cx) {
            card = card.mark(Badge::new("Preparing\u{2026}").tone(BadgeTone::Primary));
        }
        let play = cx.entity().downgrade();
        card = card.on_play(move |_, cx| {
            let _ = play.update(cx, |this, cx| this.play_stream_row(i, None, cx));
        });
        let play = cx.entity().downgrade();
        let release = facts.name.clone();
        let hover = cx.entity().downgrade();
        let built = card
            .build(cx)
            .focus_handle(focus)
            .debug_selector(move || format!("stream-row-{i}"))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                click_focus.focus(window, cx)
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if event.click_count() >= 2 {
                    this.play_stream_row(i, None, cx);
                } else {
                    this.select_stream_row(i, cx);
                }
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if key == "enter" {
                    this.play_stream_row(i, None, cx);
                    cx.stop_propagation();
                } else if this.navigate_streams(key, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .context_menu(("stream-menu", i), move |_, _| {
                vec![
                    menu_item("Play", {
                        let play = play.clone();
                        move |_, cx| {
                            let _ = play.update(cx, |s, cx| s.play_stream_row(i, None, cx));
                        }
                    }),
                    menu_item("Copy release name", {
                        let release = release.clone();
                        move |_, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(release.clone()))
                        }
                    }),
                ]
            });
        div()
            .id(("stream-hover", i))
            .w_full()
            .on_hover(move |hovered, _, cx| {
                let _ = hover.update(cx, |this, cx| {
                    let next = if *hovered {
                        Some(i)
                    } else if this.stream_page.hovered == Some(i) {
                        None
                    } else {
                        return;
                    };
                    if this.stream_page.hovered != next {
                        this.stream_page.hovered = next;
                        cx.notify();
                    }
                });
            })
            .child(built)
            .into_any_element()
    }

    /// "Play with": a segmented choice between connected services, or a
    /// caption naming the single (or saved) service.
    fn service_choice(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = *theme::palette(cx);
        let current = self
            .stream_page
            .play_service
            .unwrap_or_else(|| self.saved_service(cx));
        if self.stream_page.accounts.len() < 2 {
            return div()
                .text(TextRole::BodySm)
                .weight(Weight::Medium)
                .text_color(p.ink_2)
                .child(service_name(current))
                .into_any_element();
        }
        let weak = cx.entity().downgrade();
        Segmented::new(
            "streams-play-service",
            self.stream_page
                .accounts
                .iter()
                .map(|(kind, _)| (*kind, SharedString::from(service_name(*kind)))),
            current,
        )
        .label("Play with")
        .on_change(move |kind, _, cx| {
            let _ = weak.update(cx, |this, cx| this.choose_service(*kind, cx));
        })
        .into_any_element()
    }

    /// Ready-state footer: service, primary Play/Resume, quiet restart.
    fn ready_actions(&self, i: usize, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let episode = self.episode.as_ref().map(|e| (e.season, e.number));
        let saved = self.visible_progress(episode, cx);
        let resume = self.resume_offered(episode, cx);
        let mut actions = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(s::S8)
            .child(button_slot(
                m.control(theme::ControlSize::Lg),
                Button::new(
                    "streams-drawer-play",
                    match resume {
                        Some(point) => format!("Resume \u{b7} {}", point.timestamp()),
                        None => "Play".to_owned(),
                    },
                )
                .variant(ButtonVariant::Primary)
                .size(ButtonSize::Lg)
                .icon(IconName::Play)
                .on_click(
                    cx.listener(move |this, _, _, cx| this.play_stream_row(i, Some(false), cx)),
                ),
            ));
        if resume.is_some() {
            actions = actions.child(button_slot(
                m.control(theme::ControlSize::Sm),
                Button::new("streams-drawer-restart", "Play from beginning")
                    .variant(ButtonVariant::Ghost)
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.play_stream_row(i, Some(true), cx)),
                    ),
            ));
        }
        if let (Some(point), None) = (saved, resume) {
            actions = actions.child(
                div()
                    .text(TextRole::Caption)
                    .weight(Weight::Semibold)
                    .text_color(p.ink_3)
                    .child(format!(
                        "Saved at {}. External players start from the beginning.",
                        point.timestamp()
                    )),
            );
        }
        actions
    }

    /// One-line notice that a different row is still preparing.
    fn other_session_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = *theme::palette(cx);
        let (index, session) = self.play.as_ref()?;
        if Some(*index) == self.selected || !session.read(cx).busy() {
            return None;
        }
        Some(
            div()
                .w_full()
                .pl(s::S12)
                .pr(s::S4)
                .py(s::S4)
                .rounded(radius::POSTER)
                .bg(p.surface_2)
                .flex()
                .items_center()
                .gap(s::S8)
                .text(TextRole::BodySm)
                .text_color(p.ink_2)
                .child(Icon::new(IconName::Info).color(p.ink_3))
                .child(div().flex_1().child("Preparing another stream"))
                .child(
                    Button::new("streams-other-cancel", "Cancel")
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| this.stop_play(cx))),
                ),
        )
    }

    /// Inline session for the selected row, if one is showing.
    fn selected_session(&self) -> Option<Entity<crate::controllers::play_session::PlaySession>> {
        self.play
            .as_ref()
            .filter(|(index, _)| Some(*index) == self.selected)
            .map(|(_, session)| session.clone())
    }

    /// Pinned footer content: the live session for this row, or Ready.
    fn play_footer(&self, cx: &mut Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let mut footer = div().w_full().flex().flex_col().gap(s::S12);
        if let Some(session) = self.selected_session() {
            return footer.child(session);
        }
        let Some(i) = self.selected else {
            return footer;
        };
        footer = footer.children(self.other_session_banner(cx)).child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(s::S12)
                .child(
                    div()
                        .text(TextRole::Caption)
                        .weight(Weight::Semibold)
                        .text_color(p.ink_3)
                        .child("Play with"),
                )
                .child(self.service_choice(cx)),
        );
        footer = footer.child(self.ready_actions(i, cx));
        if let Some(player) = player_label(self.coordinator.read(cx).settings.as_ref()) {
            footer = footer.child(
                div()
                    .text(TextRole::Caption)
                    .weight(Weight::Semibold)
                    .text_color(p.ink_3)
                    .child(format!("Opens in {player}")),
            );
        }
        footer
    }

    /// Wide-window inspector: identity, the suggestion's reasons, the facts
    /// list, account presence, the release name, then the play footer.
    pub(super) fn stream_inspector(
        &self,
        i: usize,
        candidate: &SourceCandidate,
        list: &StreamList,
        provider: &'static str,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let facts = &list.facts[i];
        let section = |title: &'static str| {
            div()
                .text(TextRole::Overline)
                .text_color(p.ink_3)
                .child(crate::ui::theme::typography::caps(title))
        };
        let (title, detail) = card_title(facts);
        let subtitle: Vec<String> = facts
            .range_names()
            .iter()
            .map(|s| (*s).to_owned())
            .chain(facts.audio_label())
            .collect();
        let identity = div()
            .flex()
            .items_center()
            .gap(s::S12)
            .child(
                QualityTile::new(facts.resolution_label())
                    .dynamic_range(facts.range_label())
                    .emphasized(facts.tier() == Tier::Uhd),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(s::S2)
                    .child(
                        div()
                            .text(TextRole::Title)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .clamp_lines(2)
                            .child(detail.map_or(title.clone(), |d| format!("{title} \u{b7} {d}"))),
                    )
                    .child(div().text(TextRole::BodySm).text_color(p.ink_3).child(
                        if subtitle.is_empty() {
                            "No HDR or audio stated".to_owned()
                        } else {
                            subtitle.join(" \u{b7} ")
                        },
                    )),
            );
        let mut details = div()
            .w_full()
            .p(s::S20)
            .flex()
            .flex_col()
            .gap(s::S16)
            .child(identity);
        if facts.cam {
            details = details.child(
                crate::ui::primitives::alert::Alert::new(
                    crate::ui::primitives::alert::AlertTone::Warning,
                    "Cam copy",
                )
                .body("Recorded in a cinema; picture and sound are usually poor."),
            );
        }
        if let Some(suggestion) = list.suggestion.filter(|s| s.index == i) {
            details = details.child(
                div()
                    .px(s::S12 - s::S2)
                    .py(s::S8)
                    .rounded(radius::CONTROL)
                    .bg(p.surface_2)
                    .flex()
                    .items_start()
                    .gap(s::S8)
                    .text(TextRole::BodySm)
                    .text_color(p.ink_2)
                    .child(
                        Icon::new(IconName::Sparkle)
                            .size(s::S16)
                            .filled(true)
                            .color(p.accent_text),
                    )
                    .child(div().flex_1().min_w_0().child(format!(
                        "Suggested: {}",
                        self.suggestion_reason(&suggestion, list, cx)
                    ))),
            );
        }

        // Facts list: key and value; unknown values say so.
        let unknown = |text: &str| {
            div()
                .text_color(p.ink_3)
                .child(text.to_owned())
                .into_any_element()
        };
        let runtime = self.stream_runtime(cx);
        let mut rows: Vec<(&'static str, AnyElement)> = Vec::new();
        rows.push((
            "Size",
            match size_label(candidate.size) {
                Some(size) => div()
                    .flex()
                    .gap(s::S6)
                    .child(size)
                    .children(
                        size_note(facts, candidate.size, runtime)
                            .map(|note| div().text_color(p.ink_3).child(note)),
                    )
                    .into_any_element(),
                None => unknown("Not stated"),
            },
        ));
        let health = Health::of(candidate.seeders);
        rows.push((
            "Health",
            div()
                .flex()
                .items_center()
                .gap(s::S6)
                .child(HealthMeter::new(candidate.seeders))
                .child(match candidate.seeders {
                    Some(n) => format!(
                        "{} {}",
                        crate::ui::blocks::stream_card::group_thousands(n),
                        plural(n as usize, "seeder", "seeders")
                    ),
                    None => "Unknown".to_owned(),
                })
                .child(
                    div()
                        .text_color(health_ink(health, cx))
                        .child(format!("\u{b7} {}", health.label())),
                )
                .into_any_element(),
        ));
        let video: Vec<String> = facts
            .traits
            .resolution
            .map(|r| r.label().to_owned())
            .into_iter()
            .chain(facts.codec_label().map(str::to_owned))
            .chain((!facts.range_names().is_empty()).then(|| facts.range_names().join(", ")))
            .collect();
        rows.push((
            "Video",
            if video.is_empty() {
                unknown("Not stated")
            } else {
                div().child(video.join(" \u{b7} ")).into_any_element()
            },
        ));
        rows.push((
            "Audio",
            match facts.audio_name() {
                Some(audio) => div().child(audio).into_any_element(),
                None => unknown("Not stated"),
            },
        ));
        if !facts.languages.is_empty() {
            rows.push((
                "Languages",
                div()
                    .child(format!(
                        "{} (named in the release)",
                        facts.languages.join(", ")
                    ))
                    .into_any_element(),
            ));
        }
        if let Some(source) = facts.source_label() {
            rows.push(("Source", div().child(source).into_any_element()));
        }
        if let Some(group) = facts.group_label() {
            rows.push(("Group", div().child(group).into_any_element()));
        }
        rows.push((
            "Found on",
            div()
                .flex()
                .gap(s::S6)
                .child(provider)
                .children(
                    facts
                        .tracker
                        .clone()
                        .map(|t| div().text_color(p.ink_3).child(format!("\u{b7} {t}"))),
                )
                .into_any_element(),
        ));
        let mut facts_list = div().w_full().flex().flex_col().gap(s::S8);
        for (key, value) in rows {
            facts_list = facts_list.child(
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .gap(s::S8)
                    .text(TextRole::BodySm)
                    .child(
                        div()
                            .w(FACT_KEY_WIDTH)
                            .flex_none()
                            .text_color(p.ink_3)
                            .child(key),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(p.ink_1)
                            .tabular()
                            .child(value),
                    ),
            );
        }
        details = details.child(facts_list);

        // Account presence only; never readiness or availability.
        if !self.stream_page.accounts.is_empty() {
            let mut accounts = div()
                .flex()
                .flex_col()
                .gap(s::S4)
                .child(section("Debrid accounts"));
            for (kind, state) in &self.stream_page.accounts {
                let hash = &candidate.torrent.hash;
                let mark = match state {
                    AccountPresence::Known(_) if state.contains(hash) => {
                        Badge::new(state.label(hash))
                            .tone(BadgeTone::Success)
                            .icon(IconName::Zap)
                            .into_any_element()
                    }
                    AccountPresence::Checking => div()
                        .flex()
                        .items_center()
                        .gap(s::S6)
                        .text(TextRole::BodySm)
                        .text_color(p.ink_3)
                        .child(
                            crate::ui::primitives::Spinner::new(("account-check", *kind as usize))
                                .size(s::S12)
                                .decorative(true),
                        )
                        .child("Checking")
                        .into_any_element(),
                    _ => div()
                        .text(TextRole::BodySm)
                        .text_color(p.ink_3)
                        .child(state.label(hash))
                        .into_any_element(),
                };
                accounts = accounts.child(
                    div()
                        .h(m.control(theme::ControlSize::Sm))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s::S8)
                        .text(TextRole::Body)
                        .text_color(p.ink_1)
                        .child(service_name(*kind))
                        .child(mark),
                );
            }
            details = details.child(
                accounts.child(
                    div()
                        .text(TextRole::Caption)
                        .text_color(p.ink_3)
                        .child("Presence only, not a readiness check."),
                ),
            );
        }

        // The release name (copyable), then the file name on demand.
        let release = facts.name.clone();
        let mut release_block = div()
            .flex()
            .flex_col()
            .gap(s::S6)
            .child(section("Release"))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .gap(s::S6)
                    .pl(s::S12 - s::S2)
                    .pr(s::S4)
                    .py(s::S6)
                    .rounded(radius::CONTROL)
                    .bg(p.well)
                    .shadow(theme::lighting::field(&p))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pt(s::S2)
                            .text(TextRole::Mono)
                            .text_color(p.ink_2)
                            .child(release.clone()),
                    )
                    .child(CopyButton::new("streams-copy-release", release)),
            );
        if let Some(file) = &candidate.torrent.filename {
            let open = self.stream_page.file_detail_open;
            release_block = release_block.child(
                div()
                    .h(m.control(theme::ControlSize::Sm))
                    .flex_none()
                    .flex()
                    .child(
                        Button::new(
                            "streams-drawer-file",
                            if open { "Hide file" } else { "Show file" },
                        )
                        .variant(ButtonVariant::Ghost)
                        .icon(if open {
                            IconName::ChevronUp
                        } else {
                            IconName::ChevronDown
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.stream_page.file_detail_open = !this.stream_page.file_detail_open;
                            cx.notify();
                        })),
                    ),
            );
            if open {
                release_block = release_block.child(
                    div()
                        .px(s::S12 - s::S2)
                        .py(s::S8)
                        .rounded(radius::CONTROL)
                        .bg(p.surface_2)
                        .text(TextRole::Mono)
                        .text_color(p.ink_2)
                        .child(file.clone()),
                );
            }
        }
        details = details.child(release_block);

        div()
            .debug_selector(|| "streams-drawer".into())
            .w(width)
            .flex_none()
            .flex()
            .flex_col()
            .rounded(radius::PANEL)
            .bg(p.surface_1)
            .shadow(theme::lighting::stack([
                theme::lighting::rim(&p),
                theme::lighting::lift_1(&p),
            ]))
            .overflow_hidden()
            .child(details)
            .child(
                // The play footer is one tone up instead of a rule above it.
                div()
                    .w_full()
                    .px(s::S20)
                    .pt(s::S16)
                    .pb(s::S20)
                    .bg(p.surface_2)
                    .child(self.play_footer(cx)),
            )
    }

    /// Narrow-window dock: the selected release on the left, the same play
    /// footer (service + Play, or the live session) on the right.
    pub(super) fn play_dock(
        &self,
        candidate: &SourceCandidate,
        list: &StreamList,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *theme::palette(cx);
        let Some(i) = self.selected else {
            return div().into_any_element();
        };
        let facts = &list.facts[i];
        let (title, detail) = card_title(facts);
        let mut summary = Vec::new();
        summary.extend(size_label(candidate.size));
        summary.push(match candidate.seeders {
            Some(n) => format!("{n} {}", plural(n as usize, "seeder", "seeders")),
            None => "Seeders unknown".to_owned(),
        });
        let account = self.card_account(&candidate.torrent.hash);
        let facts_line = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(s::S8)
            .child(
                div()
                    .clamp_lines(1)
                    .text(TextRole::BodySm)
                    .tabular()
                    .text_color(p.ink_3)
                    .child(summary.join(" \u{b7} ")),
            )
            .children(match account {
                CardAccount::In(label) => Some(
                    Badge::new(label)
                        .tone(BadgeTone::Success)
                        .icon(IconName::Zap),
                ),
                _ => None,
            });
        // Trailing items sit directly in the dock row: a content-sized wrapper
        // would be measured before its children and collapse.
        let mut trailing: Vec<AnyElement> = Vec::new();
        if let Some(session) = self.selected_session() {
            trailing.push(
                div()
                    .w(STREAMS_DOCK_SESSION_WIDTH)
                    .flex_none()
                    .child(session)
                    .into_any_element(),
            );
        } else {
            let resume =
                self.resume_offered(self.episode.as_ref().map(|e| (e.season, e.number)), cx);
            if let Some(banner) = self.other_session_banner(cx) {
                trailing.push(
                    banner
                        .w(STREAMS_BANNER_WIDTH)
                        .flex_none()
                        .into_any_element(),
                );
            }
            trailing.push(
                div()
                    .flex_none()
                    .child(self.service_choice(cx))
                    .into_any_element(),
            );
            trailing.push(
                div()
                    .debug_selector(|| "streams-dock-actions".into())
                    .flex_none()
                    .child(
                        Button::new(
                            "streams-dock-play",
                            match resume {
                                Some(point) => format!("Resume \u{b7} {}", point.timestamp()),
                                None => "Play".to_owned(),
                            },
                        )
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Md)
                        .icon(IconName::Play)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.play_stream_row(i, Some(false), cx)
                        })),
                    )
                    .into_any_element(),
            );
        }
        div()
            .debug_selector(|| "streams-dock".into())
            .w_full()
            .pl(s::S12)
            .pr(s::S12)
            .py(s::S12 - s::S2)
            .flex()
            .items_center()
            .gap(s::S12)
            .rounded(radius::POPOVER)
            .bg(p.surface_3)
            .shadow(theme::lighting::stack([
                theme::lighting::rim_strong(&p),
                theme::lighting::lift_3(&p),
            ]))
            .child(
                QualityTile::new(facts.resolution_label())
                    .dynamic_range(facts.range_label())
                    .emphasized(facts.tier() == Tier::Uhd)
                    .raised(true)
                    .compact(true),
            )
            .child(
                div()
                    .flex_1()
                    .w(Pixels::ZERO)
                    .min_w_0()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .gap(s::S2)
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text(TextRole::Body)
                            .weight(Weight::Semibold)
                            .text_color(p.ink_1)
                            .clamp_lines(1)
                            .child(detail.map_or(title.clone(), |d| format!("{title} \u{b7} {d}"))),
                    )
                    .child(facts_line),
            )
            .children(trailing)
            .into_any_element()
    }
}

/// Copies a release name (never a link or credential) with brief "Copied"
/// feedback.
#[derive(IntoElement)]
struct CopyButton {
    id: &'static str,
    text: String,
}
impl CopyButton {
    fn new(id: &'static str, text: String) -> Self {
        Self { id, text }
    }
}
impl RenderOnce for CopyButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let copied = window.use_keyed_state(self.id, cx, |_, _| false);
        let (icon, label) = if *copied.read(cx) {
            (IconName::Check, "Copied")
        } else {
            (IconName::Copy, "Copy release name")
        };
        let text = self.text;
        Button::icon_button(self.id, icon, label).on_click(move |_, window, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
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

/// Bottom padding for the list when the dock floats over it.
pub(super) fn dock_clearance(narrow: bool) -> Pixels {
    if narrow {
        STREAMS_DOCK_CLEARANCE
    } else {
        s::S24
    }
}

#[cfg(test)]
mod selection_tests {
    use super::{
        AccountPresence, card_title, default_selection, navigate, preferred_service, size_note,
    };
    use kinema_core::release::ReleaseFacts;
    use kinema_core::sources::{DebridKind, InfoHash};
    use std::collections::HashSet;
    #[test]
    fn first_visible_row_is_selected_by_default() {
        assert_eq!(default_selection(None, false, &[4, 1, 2]), Some(4));
        assert_eq!(default_selection(None, false, &[]), None);
    }
    #[test]
    fn auto_selection_follows_the_new_first_row() {
        assert_eq!(default_selection(Some(4), false, &[1, 4]), Some(1));
    }
    #[test]
    fn explicit_pick_stays_while_visible_and_falls_back_when_hidden() {
        assert_eq!(default_selection(Some(2), true, &[4, 2]), Some(2));
        assert_eq!(default_selection(Some(2), true, &[4, 1]), Some(4));
        assert_eq!(default_selection(Some(2), true, &[]), None);
    }
    #[test]
    fn keys_move_through_the_visible_order() {
        let visible = [7, 3, 9, 1];
        assert_eq!(navigate(&visible, Some(3), "down"), Some(9));
        assert_eq!(navigate(&visible, Some(3), "up"), Some(7));
        assert_eq!(navigate(&visible, Some(7), "up"), Some(7));
        assert_eq!(navigate(&visible, Some(1), "down"), Some(1));
        assert_eq!(navigate(&visible, Some(9), "home"), Some(7));
        assert_eq!(navigate(&visible, None, "end"), Some(1));
        assert_eq!(navigate(&visible, Some(42), "down"), Some(3));
        assert_eq!(navigate(&visible, Some(3), "pagedown"), Some(1));
        assert_eq!(navigate(&visible, Some(3), "x"), None);
        assert_eq!(navigate(&[], None, "down"), None);
    }
    #[test]
    fn titles_and_notes_never_guess() {
        let f = ReleaseFacts::parse("Film.2160p.WEB-DL.x265", None, None);
        assert_eq!(card_title(&f), ("WEB-DL".to_owned(), Some("HEVC")));
        let f = ReleaseFacts::parse("Film x265", None, None);
        assert_eq!(card_title(&f), ("HEVC".to_owned(), None));
        let f = ReleaseFacts::parse("Some Film", None, None);
        assert_eq!(card_title(&f), ("Some Film".to_owned(), None));
        let f = ReleaseFacts::parse("Film.1080p", None, None);
        assert_eq!(
            size_note(&f, Some(7_800_000_000), Some(52)).as_deref(),
            Some("\u{2248} 20 Mb/s")
        );
        assert_eq!(size_note(&f, Some(7_800_000_000), None), None);
        assert_eq!(size_note(&f, None, Some(52)), None);
    }
    #[test]
    fn play_service_prefers_the_account_holding_the_release()
    -> Result<(), Box<dyn std::error::Error>> {
        let hash = InfoHash::new("a".repeat(40))?;
        let accounts = vec![
            (DebridKind::RealDebrid, AccountPresence::Checking),
            (
                DebridKind::AllDebrid,
                AccountPresence::Known(HashSet::from([hash.clone()])),
            ),
        ];
        assert_eq!(
            preferred_service(&accounts, Some(&hash), DebridKind::RealDebrid),
            DebridKind::AllDebrid
        );
        // Unknown presence never wins; the first configured account does.
        let other = InfoHash::new("b".repeat(40))?;
        assert_eq!(
            preferred_service(&accounts, Some(&other), DebridKind::AllDebrid),
            DebridKind::RealDebrid
        );
        // No configured account: the saved setting.
        assert_eq!(
            preferred_service(&[], Some(&hash), DebridKind::AllDebrid),
            DebridKind::AllDebrid
        );
        Ok(())
    }
}
