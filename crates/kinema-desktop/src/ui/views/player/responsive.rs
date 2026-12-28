//! Chrome layout decisions per window size and density.
use super::*;
use crate::ui::theme::layout::SizeClass;
use crate::ui::theme::{ControlSize, Density, Metrics};

/// Fixed control slot widths; the pointer values are the desktop dock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slots {
    pub play: Pixels,
    /// Square glyph buttons: skip, episodes, chapters, help, full screen, More.
    pub icon: Pixels,
    pub subtitles: Pixels,
    pub audio: Pixels,
    pub speed: Pixels,
}

pub(super) fn slots(density: Density) -> Slots {
    let m = Metrics::for_density(density);
    let tv = density == Density::Tv;
    Slots {
        play: m.control(ControlSize::Lg),
        icon: m.control(ControlSize::Md).max(s::S32),
        subtitles: m.control(ControlSize::Md).max(s::S48),
        // TV text is one type step up.
        audio: if tv { s::S48 + s::S32 } else { s::S48 + s::S12 },
        speed: if tv { s::S48 + s::S24 } else { s::S48 + s::S4 },
    }
}

/// Space around the chrome. TV keeps the overscan inset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Insets {
    pub side: Pixels,
    /// End padding of the title row, whose last button carries its own.
    pub title_end: Pixels,
    pub top: Pixels,
    pub bottom: Pixels,
}

pub(super) fn insets(width: Pixels, density: Density) -> Insets {
    let page = Metrics::for_density(density).page_inset;
    if density == Density::Tv {
        let side = DOCK_SIDE_INSET.max(page.x);
        return Insets {
            side,
            title_end: side,
            top: s::S12.max(page.y),
            bottom: DOCK_BOTTOM_INSET.max(page.y),
        };
    }
    let side = if SizeClass::for_width(width).is_compact() {
        s::S12
    } else {
        DOCK_SIDE_INSET
    };
    Insets {
        side,
        title_end: side - s::S8,
        top: s::S12,
        bottom: DOCK_BOTTOM_INSET,
    }
}

/// Which controls the dock row draws; the rest are in its **More** menu.
/// Play and the two skips are always drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DockFit {
    pub previous: bool,
    pub next: bool,
    pub chapters: bool,
    pub subtitles: bool,
    pub audio: bool,
    pub speed: bool,
    pub fullscreen: bool,
    pub help: bool,
    pub more: bool,
    /// The status sits in the control row; otherwise a notice takes the
    /// chapter's place in the timeline row.
    pub status_in_row: bool,
}

/// `episodes` is whether Previous and Next exist. A folded volume panel
/// always needs the menu. Controls fold from the least used: help, chapters,
/// speed, previous, audio, full screen, subtitles, next.
pub(super) fn dock_fit(
    width: Pixels,
    density: Density,
    episodes: [bool; 2],
    volume_folded: bool,
) -> DockFit {
    let slots = slots(density);
    let available = width - insets(width, density).side * 2.;
    let gap = s::S4;
    let core = slots.play + slots.icon * 2. + gap * 2.;
    let [previous, next] = episodes;
    let optional = [
        (next, slots.icon),
        (true, slots.subtitles),
        (true, slots.icon),
        (true, slots.audio),
        (previous, slots.icon),
        (true, slots.speed),
        (true, slots.icon),
        (true, slots.icon),
    ];
    let everything = optional
        .iter()
        .filter(|(present, _)| *present)
        .fold(core, |used, (_, width)| used + gap + *width);
    let more = volume_folded || everything > available;
    let mut used = if more { core + gap + slots.icon } else { core };
    let mut full = false;
    let shown = optional.map(|(present, width)| {
        full |= present && used + gap + width > available;
        let shown = present && !full;
        if shown {
            used += gap + width;
        }
        shown
    });
    let [
        next,
        subtitles,
        fullscreen,
        audio,
        previous,
        speed,
        chapters,
        help,
    ] = shown;
    DockFit {
        previous,
        next,
        chapters,
        subtitles,
        audio,
        speed,
        fullscreen,
        help,
        more,
        status_in_row: available - used >= player::STATUS_MIN_WIDTH,
    }
}

/// Top of the floating volume panel, or `None` when it does not fit beside
/// the chrome and volume moves into the **More** menu. `dock` is the measured
/// dock height; `up_next` is whether that card is above it.
pub(super) fn volume_top(
    size: Size<Pixels>,
    density: Density,
    dock: Pixels,
    up_next: bool,
) -> Option<Pixels> {
    if SizeClass::for_width(size.width).is_compact() {
        return None;
    }
    let m = Metrics::for_density(density);
    let insets = insets(size.width, density);
    let panel = px_height(size.height) + VOLUME_PANEL_EXTRA + (m.control(ControlSize::Md) - s::S32);
    let top_min = TOP_BAR_HEIGHT + s::S8 + (insets.top - s::S12);
    let dock_top = size.height - dock - s::S8;
    let mut top = Pixels::from(controls::centered_top(
        f32::from(top_min),
        f32::from(dock_top),
        f32::from(panel),
    ));
    let limit = if up_next {
        size.height - (dock + insets.bottom + s::S16 + player::UP_NEXT_ESTIMATE) - s::S8
    } else {
        dock_top
    };
    top = top.min(limit - panel);
    (top >= top_min).then_some(top)
}

pub(super) fn px_height(viewport_height: Pixels) -> Pixels {
    Pixels::from(volume_rail_height(f32::from(viewport_height)))
}

/// Hit height of the timeline; its rail is drawn thinner.
pub(super) fn timeline_height(m: &Metrics) -> Pixels {
    s::S32.max(m.min_target)
}

impl PlayerWindow {
    /// The dock row and volume panel for the current window.
    pub(super) fn dock_layout(&self, window: &Window, cx: &App) -> (DockFit, Option<Pixels>) {
        let size = crate::ui::blocks::window_frame::content_size(window, cx);
        let density = metrics(cx).density;
        let dock = if self.dock_height > Pixels::default() {
            self.dock_height
        } else {
            DOCK_ESTIMATE
        };
        let volume = volume_top(size, density, dock, self.up_next.is_some());
        let episodes = [
            neighbour_visible(self.neighbour_state(NeighbourDirection::Previous)),
            neighbour_visible(self.neighbour_state(NeighbourDirection::Next)),
        ];
        (
            dock_fit(size.width, density, episodes, volume.is_none()),
            volume,
        )
    }
}

/// Whether the control at `index` is on screen (and so in the focus order).
pub(super) fn control_drawn(index: usize, fit: DockFit, volume: bool) -> bool {
    match index {
        PREVIOUS_EPISODE => fit.previous,
        NEXT_EPISODE => fit.next,
        CHAPTERS => fit.chapters,
        SUBTITLES => fit.subtitles,
        AUDIO => fit.audio,
        SPEED => fit.speed,
        FULLSCREEN => fit.fullscreen,
        HELP => fit.help,
        MORE => fit.more,
        MUTE | VOLUME => volume,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use gpui::{px, size};

    #[test]
    fn a_wide_dock_folds_nothing() {
        for (width, density) in [
            (1100., Density::Pointer),
            (720., Density::Pointer),
            (1280., Density::Touch),
            (960., Density::Tv),
        ] {
            let fit = dock_fit(px(width), density, [true, true], false);
            assert!(!fit.more && fit.help && fit.previous, "{width} {density:?}");
        }
        assert!(dock_fit(px(1100.), Density::Pointer, [true, true], false).status_in_row);
    }

    #[test]
    fn a_phone_row_fits_and_offers_more() {
        for density in Density::ALL {
            let fit = dock_fit(px(360.), density, [true, true], true);
            assert!(fit.more && !fit.help && !fit.status_in_row, "{density:?}");
            let slots = slots(density);
            let widths = [
                (true, slots.play),
                (true, slots.icon),
                (true, slots.icon),
                (true, slots.icon),
                (fit.previous, slots.icon),
                (fit.next, slots.icon),
                (fit.chapters, slots.icon),
                (fit.subtitles, slots.subtitles),
                (fit.audio, slots.audio),
                (fit.speed, slots.speed),
                (fit.fullscreen, slots.icon),
            ];
            let used = widths
                .into_iter()
                .filter(|(shown, _)| *shown)
                .fold(-s::S4, |used, (_, width)| used + s::S4 + width);
            assert!(used <= px(360.) - s::S24, "{density:?} {used:?}");
        }
        // Next is the last to fold.
        assert!(dock_fit(px(360.), Density::Touch, [true, true], true).next);
    }

    #[test]
    fn a_folded_volume_panel_always_has_the_menu() {
        assert!(dock_fit(px(1100.), Density::Pointer, [false, false], true).more);
    }

    #[test]
    fn volume_panel_folds_when_short_or_narrow_and_avoids_the_up_next_card() {
        let dock = DOCK_ESTIMATE;
        let pointer = Density::Pointer;
        assert!(volume_top(size(px(360.), px(780.)), Density::Touch, dock, false).is_none());
        assert!(volume_top(size(px(780.), px(360.)), Density::Touch, dock, false).is_none());
        assert!(volume_top(size(px(720.), px(440.)), pointer, dock, false).is_some());
        let desktop = size(px(1440.), px(900.));
        assert_eq!(
            volume_top(desktop, pointer, dock, false),
            volume_top(desktop, pointer, dock, true)
        );
        let small = size(px(1100.), px(680.));
        assert!(volume_top(small, pointer, dock, true) < volume_top(small, pointer, dock, false));
    }

    #[test]
    fn tv_chrome_is_overscan_safe() {
        let tv = insets(px(960.), Density::Tv);
        assert_eq!((tv.side, tv.title_end), (px(48.), px(48.)));
        assert!(tv.bottom >= px(27.) && tv.top >= px(27.));
        let desktop = insets(px(1100.), Density::Pointer);
        assert_eq!(
            (desktop.side, desktop.bottom, desktop.top),
            (DOCK_SIDE_INSET, DOCK_BOTTOM_INSET, s::S12)
        );
    }
}
