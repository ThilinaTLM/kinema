//! Stream card: one release as a raised card. Left to right: the quality
//! plate, the parsed title (source · codec) with fact chips and the raw name in
//! mono, account presence, size with bitrate, seeder health, and a play disc
//! that appears on hover and selection.
//!
//! Lamp: cards are `surface_1` with a rim on the canvas, one tone up on hover;
//! the selected card is `surface_3` with `rim_strong`, a lift and the glowing
//! lamp marker, so selection never relies on color alone. Health pairs the
//! meter with a word, and warnings (cam copies) with a glyph.
//!
//! Compact (narrow lists) stacks size, bitrate and health under the title and
//! drops the raw name, the account column and the play disc (the dock plays).
//!
//! The card is presentation only. [`StreamCard::build`] returns the styled
//! [`Pressable`] so the screen attaches focus, click, keys and the context
//! menu; the play disc calls [`StreamCard::on_play`].
use std::rc::Rc;

use crate::ui::theme::layout::controls::{LIST_MARKER, LIST_MARKER_INSET};
use crate::ui::theme::layout::streams::{
    ACCOUNT_WIDTH, HEALTH_BAR_GAP, HEALTH_BAR_HEIGHTS, HEALTH_BAR_WIDTH, HEALTH_WIDTH, PLAY_DISC,
    SIZE_WIDTH,
};
use gpui::{prelude::*, *};
use kinema_core::stream_choice::Health;

use super::quality_tile::QualityTile;
use crate::{
    ui::motion::interaction::StateFill,
    ui::primitives::{Badge, BadgeTone, Icon, IconName, Pressable, Spinner},
    ui::theme::typography::{TextRole, TypeExt, Weight},
    ui::theme::{lighting, palette, radius, space},
};

type PlayHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Account presence as the card shows it: the first service holding the
/// release, a pending check, or nothing (absence and failed checks are
/// explained in the inspector, never implied on the card).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum CardAccount {
    #[default]
    None,
    In(SharedString),
    Checking,
}

/// A fact chip after the title (audio, languages, season pack, cam copy).
#[derive(Clone, Debug)]
pub struct CardChip {
    icon: Option<IconName>,
    label: SharedString,
    warning: bool,
    tooltip: Option<SharedString>,
}
impl CardChip {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            icon: None,
            label: label.into(),
            warning: false,
            tooltip: None,
        }
    }
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Warning wash and ink (always with a glyph).
    pub fn warning(mut self) -> Self {
        self.warning = true;
        self
    }
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}

/// Four bars for seeder health; the caller pairs it with the count and the
/// [`Health`] word.
#[derive(IntoElement)]
pub struct HealthMeter {
    seeders: Option<u32>,
}
impl HealthMeter {
    pub fn new(seeders: Option<u32>) -> Self {
        Self { seeders }
    }
}
impl RenderOnce for HealthMeter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *palette(cx);
        let lit = usize::from(Health::bars(self.seeders));
        let on = match Health::of(self.seeders) {
            Health::Healthy => p.ok,
            Health::Fair => p.ink_2,
            _ => p.warn,
        };
        div()
            .flex_none()
            .flex()
            .items_end()
            .gap(HEALTH_BAR_GAP)
            .h(HEALTH_BAR_HEIGHTS[3])
            .children(HEALTH_BAR_HEIGHTS.iter().enumerate().map(|(i, h)| {
                div()
                    .w(HEALTH_BAR_WIDTH)
                    .h(*h)
                    .rounded(radius::PILL)
                    .bg(if i < lit { on } else { p.surface_5 })
            }))
    }
}

/// The health word's ink: status tones for good and bad, quiet otherwise.
pub fn health_ink(health: Health, cx: &App) -> Hsla {
    let p = palette(cx);
    match health {
        Health::Healthy => p.ok,
        Health::Few => p.warn,
        Health::Dead => p.err,
        Health::Fair | Health::Unknown => p.ink_3,
    }
}

pub struct StreamCard {
    id: ElementId,
    name: SharedString,
    resolution: Option<SharedString>,
    range: Option<SharedString>,
    emphasized: bool,
    title: SharedString,
    title_detail: Option<SharedString>,
    chips: Vec<CardChip>,
    marks: Vec<AnyElement>,
    raw: Option<SharedString>,
    account: CardAccount,
    size: Option<SharedString>,
    size_note: Option<SharedString>,
    seeders: Option<u32>,
    selected: bool,
    hovered: bool,
    dimmed: bool,
    compact: bool,
    tab_stop: bool,
    on_play: Option<PlayHandler>,
}

impl StreamCard {
    /// `title` is the parsed title (source, or the cleaned name when nothing
    /// was parsed); `name` the accessible summary of every fact.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        name: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            resolution: None,
            range: None,
            emphasized: false,
            title: title.into(),
            title_detail: None,
            chips: Vec::new(),
            marks: Vec::new(),
            raw: None,
            account: CardAccount::None,
            size: None,
            size_note: None,
            seeders: None,
            selected: false,
            hovered: false,
            dimmed: false,
            compact: false,
            tab_stop: true,
            on_play: None,
        }
    }
    /// Quality plate: resolution label and dynamic-range flag; `emphasized`
    /// brightens 4K.
    pub fn plate(
        mut self,
        resolution: Option<impl Into<SharedString>>,
        range: Option<impl Into<SharedString>>,
        emphasized: bool,
    ) -> Self {
        self.resolution = resolution.map(Into::into);
        self.range = range.map(Into::into);
        self.emphasized = emphasized;
        self
    }
    /// Quieter text after the title (the codec).
    pub fn title_detail(mut self, detail: Option<impl Into<SharedString>>) -> Self {
        self.title_detail = detail.map(Into::into);
        self
    }
    pub fn chip(mut self, chip: CardChip) -> Self {
        self.chips.push(chip);
        self
    }
    /// A badge before the chips (Best match, Preparing…).
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.marks.push(mark.into_any_element());
        self
    }
    /// The raw release name, one mono line.
    pub fn raw(mut self, raw: Option<impl Into<SharedString>>) -> Self {
        self.raw = raw.map(Into::into);
        self
    }
    pub fn account(mut self, account: CardAccount) -> Self {
        self.account = account;
        self
    }
    /// Size label and the line under it (bitrate, "season pack").
    pub fn size(
        mut self,
        size: Option<impl Into<SharedString>>,
        note: Option<impl Into<SharedString>>,
    ) -> Self {
        self.size = size.map(Into::into);
        self.size_note = note.map(Into::into);
        self
    }
    pub fn seeders(mut self, seeders: Option<u32>) -> Self {
        self.seeders = seeders;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    /// Shows the play disc (the view tracks the pointer).
    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }
    /// Quieter card for releases the page warns about (cam copies).
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
    /// Roving focus: only the current card of the list is a tab stop.
    pub fn tab_stop(mut self, tab_stop: bool) -> Self {
        self.tab_stop = tab_stop;
        self
    }
    pub fn on_play(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_play = Some(Rc::new(handler));
        self
    }

    fn chip_element(chip: CardChip, raised: bool, cx: &App) -> AnyElement {
        let p = *palette(cx);
        let (fill, ink, glyph) = if chip.warning {
            (p.warn_wash, p.warn, p.warn)
        } else if raised {
            (p.surface_4, p.ink_2, p.ink_3)
        } else {
            (p.surface_3, p.ink_2, p.ink_3)
        };
        let id = SharedString::from(format!("chip-{}", chip.label));
        div()
            .id(id)
            .flex_none()
            .h(space::S20 - space::S2)
            .px(space::S6)
            .flex()
            .items_center()
            .gap(space::S4)
            .rounded(radius::CHIP)
            .bg(fill)
            .text(TextRole::Caption)
            .weight(Weight::Semibold)
            .text_color(ink)
            .children(
                chip.icon
                    .map(|icon| Icon::new(icon).size(space::S12).color(glyph)),
            )
            .child(chip.label)
            .when_some(chip.tooltip, |el, tip| {
                el.tooltip(crate::ui::primitives::tooltip::tooltip(tip))
            })
            .into_any_element()
    }

    /// The styled, focusable card; callers add the focus handle and listeners.
    pub fn build(self, cx: &App) -> Pressable {
        let p = *palette(cx);
        let selected = self.selected;
        let raised = selected || self.hovered;
        let health = Health::of(self.seeders);
        let count = self
            .seeders
            .map_or_else(|| "\u{2014}".to_owned(), group_thousands);
        let numeric = |top: AnyElement, bottom: Option<(SharedString, Hsla)>, width: Pixels| {
            div()
                .w(width)
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(top)
                .children(bottom.map(|(text, ink)| {
                    div()
                        .text(TextRole::Caption)
                        .tabular()
                        .text_color(ink)
                        .child(text)
                }))
        };
        let size_top = div()
            .text(TextRole::Body)
            .weight(Weight::Semibold)
            .tabular()
            .text_color(p.ink_1)
            .child(self.size.clone().unwrap_or_else(|| "\u{2014}".into()))
            .into_any_element();
        let health_top = div()
            .flex()
            .items_center()
            .gap(space::S6)
            .text(TextRole::Body)
            .weight(Weight::Semibold)
            .tabular()
            .text_color(p.ink_1)
            .child(HealthMeter::new(self.seeders))
            .child(count.clone())
            .into_any_element();

        let mut headline = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::S8)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(space::S4)
                    .text(TextRole::Body)
                    .weight(Weight::Semibold)
                    .text_color(p.ink_1)
                    .whitespace_nowrap()
                    .child(self.title)
                    .children(self.title_detail.map(|detail| {
                        div()
                            .weight(Weight::Medium)
                            .text_color(p.ink_3)
                            .child(format!("\u{b7} {detail}"))
                    })),
            )
            .children(self.marks);
        let mut chips_row = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(space::S6)
            .overflow_hidden();
        for chip in self.chips {
            chips_row = chips_row.child(Self::chip_element(chip, raised, cx));
        }
        headline = headline.child(chips_row);

        let mut main = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(headline);
        if self.compact {
            let mut facts = div()
                .flex()
                .items_center()
                .gap(space::S6)
                .text(TextRole::Caption)
                .tabular()
                .text_color(p.ink_3);
            if let CardAccount::In(service) = &self.account {
                facts = facts.child(
                    Badge::new(service.clone())
                        .tone(BadgeTone::Success)
                        .icon(IconName::Zap),
                );
            }
            let mut parts = Vec::new();
            parts.extend(self.size.clone());
            parts.extend(self.size_note.clone());
            for (i, part) in parts.into_iter().enumerate() {
                if i > 0 {
                    facts = facts.child("\u{b7}");
                }
                facts = facts.child(part);
            }
            facts = facts
                .child("\u{b7}")
                .child(HealthMeter::new(self.seeders))
                .child(format!("{count} \u{b7} {}", health.label()));
            main = main.child(facts);
        } else if let Some(raw) = self.raw {
            main = main.child(
                div()
                    .text(TextRole::Mono)
                    .text_color(p.ink_3)
                    .clamp_lines(1)
                    .child(raw),
            );
        }

        let fill = if selected {
            StateFill::fixed(p.surface_3)
        } else {
            StateFill::new(p.surface_1, p.surface_2, p.surface_3)
        };
        let light = if selected {
            lighting::stack([lighting::rim_strong(&p), lighting::lift_1(&p)])
        } else {
            lighting::rim(&p)
        };
        let mut card = Pressable::new(self.id, Role::ListItem)
            .name(self.name)
            .selected(selected)
            .tab_stop(self.tab_stop)
            .fill(fill)
            .w_full()
            .px(space::S12)
            .py(space::S8)
            .flex()
            .items_center()
            .gap(if self.compact { space::S12 } else { space::S16 })
            .rounded(radius::POSTER)
            .shadow(light)
            .when(self.dimmed && !selected, |el| {
                el.opacity(crate::ui::theme::opacity::INK_SOFT)
            })
            .when(selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(LIST_MARKER_INSET)
                        .bottom(LIST_MARKER_INSET)
                        .w(LIST_MARKER)
                        .rounded(radius::PILL)
                        .bg(p.accent)
                        .shadow(lighting::marker(&p)),
                )
            })
            .child(
                QualityTile::new(self.resolution)
                    .dynamic_range(self.range)
                    .emphasized(self.emphasized)
                    .raised(raised)
                    .compact(self.compact),
            )
            .child(main);
        if self.compact {
            return card;
        }
        let account = match self.account {
            CardAccount::In(service) => Badge::new(service)
                .tone(BadgeTone::Success)
                .icon(IconName::Zap)
                .into_any_element(),
            CardAccount::Checking => div()
                .flex()
                .items_center()
                .gap(space::S6)
                .text(TextRole::Caption)
                .text_color(p.ink_3)
                .child(
                    Spinner::new("account-check")
                        .size(space::S12)
                        .color(p.ink_3)
                        .decorative(true),
                )
                .child("Checking")
                .into_any_element(),
            CardAccount::None => div().into_any_element(),
        };
        let play = (raised && self.on_play.is_some()).then(|| {
            let handler = self.on_play.clone();
            Pressable::new("card-play", Role::Button)
                .name("Play")
                .tooltip("Play")
                .focusable(false)
                .fill(StateFill::new(
                    p.surface_5,
                    p.hover(p.surface_5),
                    p.pressed(p.surface_5),
                ))
                .size(PLAY_DISC)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius::PILL)
                .shadow(lighting::rim_strong(&p))
                .child(Icon::new(IconName::Play).size(space::S12).color(p.ink_1))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    if let Some(handler) = &handler {
                        handler(window, cx);
                    }
                })
        });
        card = card
            .child(div().w(ACCOUNT_WIDTH).flex_none().flex().child(account))
            .child(numeric(
                size_top,
                self.size_note.map(|note| (note, p.ink_3)),
                SIZE_WIDTH,
            ))
            .child(numeric(
                health_top,
                Some((health.label().into(), health_ink(health, cx))),
                HEALTH_WIDTH,
            ))
            .child(div().w(PLAY_DISC).h(PLAY_DISC).flex_none().children(play));
        card
    }
}

/// `1284` → `1,284` (seeder counts).
pub fn group_thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::group_thousands;
    #[test]
    fn thousands_are_grouped() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1284), "1,284");
        assert_eq!(group_thousands(4_294_967_295), "4,294,967,295");
    }
}
