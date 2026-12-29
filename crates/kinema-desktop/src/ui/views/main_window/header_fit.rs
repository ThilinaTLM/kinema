//! What the main-window header shows at a width: a pure decision, so every
//! density, frame and window size is a unit test.
//!
//! The header stays one row. As the width shrinks, it first drops labels,
//! then folds the global tools into the ⋯ menu, then turns search into a
//! button, and at phone width shows the page and the kind as menu chips. A
//! phone row that still doesn't fit (large targets beside the frame's own
//! buttons) is drawn tight: the page chip is a glyph and the gaps shrink.
use crate::ui::theme::{
    ControlSize, Metrics,
    layout::{
        WidthClass,
        browse::{SEARCH_MIN_WIDTH, SEARCH_MIN_WIDTH_FRAMED},
        header, thresholds,
    },
    size, space,
};
use gpui::Pixels;

/// What the window frame adds to the header row.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Chrome {
    /// Width the frame takes beyond the page inset (window controls and their
    /// rule, or the macOS traffic lights).
    pub width: Pixels,
    /// The header draws window controls, so search may shrink further.
    pub controls: bool,
    /// Space at the start kept clear for native controls (traffic lights).
    pub leading: Pixels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HeaderFit {
    /// The logo, and the labels of the kind control and the chips.
    pub labels: bool,
    /// Transfers, notifications and Settings live in the ⋯ menu.
    pub folded: bool,
    /// Search is a button that opens the field over the row.
    pub search_button: bool,
    /// Page and kind are menu chips.
    pub phone: bool,
    /// The page chip is a glyph too, and the gaps are the smallest.
    pub tight: bool,
}

/// Width of the labelled phone row with every control it can hold: page,
/// kind, search, filters, ⋯ and, where the header draws it, Close.
fn phone_row(m: &Metrics, chrome: Chrome, filtered: bool) -> Pixels {
    let small = m.control(ControlSize::Sm);
    let filters = if filtered {
        small.max(m.icon_sm + space::S6 * 2. + header::FILTERS_BADGE_BUDGET)
    } else {
        small
    };
    let close = if chrome.controls {
        space::S8 * 2. + header::CONTROLS_RULE_MARGIN * 2. + size::HAIRLINE + m.icon_target
    } else {
        Pixels::ZERO
    };
    chrome.leading.max(header::COMPACT_INSET)
        + header::SCOPE_CHIP_BUDGET
        + header::LEADING_GAP
        + small
        + space::S16
        + m.toolbar_control() * 2.
        + filters
        + space::S8 * 2.
        + close
        + header::COMPACT_INSET
}

/// `width` is the header's width; the row is `labels`, else the first of the
/// smaller forms whose groups fit beside each other. `filtered`: the Filters
/// chip shows a count.
pub(super) fn header_fit(width: Pixels, m: &Metrics, chrome: Chrome, filtered: bool) -> HeaderFit {
    let control = m.toolbar_control();
    let tools = |count: f32| control * count + header::TRAILING_GAP * (count - 1.);
    let gap = header::LEADING_GAP;
    let search = if chrome.controls {
        SEARCH_MIN_WIDTH_FRAMED
    } else {
        SEARCH_MIN_WIDTH
    };
    // Page insets, the frame, and the gaps around the center.
    let base = m.page_inset.x * 2. + chrome.width + space::S16 * 2.;
    let kind_glyphs = control * 3. + space::S2 * 2.;
    let filters = m.control(ControlSize::Sm);
    let all_tools = tools(4.) + header::TRANSFER_RATE_BUDGET;

    let labelled = header::LOGO
        + gap
        + header::SCOPE_TABS_BUDGET
        + gap
        + header::KIND_LABELS_BUDGET
        + search
        + header::FILTERS_LABEL_BUDGET
        + space::S8
        // The rate shows only while downloading; search yields to it then.
        + tools(4.)
        + base;
    let sides = header::SCOPE_TABS_BUDGET + gap + kind_glyphs + filters + space::S8 + base;
    let fit = HeaderFit {
        labels: false,
        folded: false,
        search_button: false,
        phone: false,
        tight: false,
    };
    if WidthClass::for_width(width) == WidthClass::Compact {
        HeaderFit {
            folded: true,
            search_button: true,
            phone: true,
            tight: phone_row(m, chrome, filtered) > width,
            ..fit
        }
    } else if width >= thresholds::HEADER_COMPACT_BELOW && labelled <= width {
        HeaderFit {
            labels: true,
            ..fit
        }
    } else if sides + search + all_tools <= width {
        fit
    } else if sides + search + tools(1.) <= width {
        HeaderFit {
            folded: true,
            ..fit
        }
    } else {
        HeaderFit {
            folded: true,
            search_button: true,
            phone: sides + tools(1.) + control + space::S8 > width,
            ..fit
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use gpui::px;

    const NATIVE: Chrome = Chrome {
        width: px(0.),
        controls: false,
        leading: px(0.),
    };
    const FRAMED: Chrome = Chrome {
        width: px(110.),
        controls: true,
        leading: px(0.),
    };
    const LIGHTS: Chrome = Chrome {
        width: px(56.),
        controls: false,
        leading: px(76.),
    };
    const FULL: HeaderFit = HeaderFit {
        labels: true,
        folded: false,
        search_button: false,
        phone: false,
        tight: false,
    };
    const GLYPHS: HeaderFit = HeaderFit {
        labels: false,
        ..FULL
    };
    const FOLDED: HeaderFit = HeaderFit {
        folded: true,
        ..GLYPHS
    };
    const PHONE: HeaderFit = HeaderFit {
        search_button: true,
        phone: true,
        ..FOLDED
    };

    #[test]
    fn desktop_widths_keep_their_header() {
        let m = Metrics::pointer();
        for chrome in [NATIVE, FRAMED] {
            assert_eq!(header_fit(px(1440.), &m, chrome, false), FULL);
            assert_eq!(header_fit(px(1100.), &m, chrome, false), FULL);
            assert_eq!(header_fit(px(1099.), &m, chrome, false), GLYPHS);
            // The former window minimum, inside a client frame.
            assert_eq!(header_fit(px(940.), &m, chrome, false), GLYPHS);
        }
    }

    #[test]
    fn each_device_profile_gets_a_row_that_fits() {
        let (touch, tv) = (Metrics::touch(), Metrics::tv());
        for (width, m, expected) in [
            (360., &touch, PHONE),
            (780., &touch, FOLDED),
            (800., &touch, FOLDED),
            (1280., &touch, FULL),
            (960., &tv, FOLDED),
            (1280., &tv, FULL),
        ] {
            assert_eq!(header_fit(px(width), m, NATIVE, false), expected, "{width}");
        }
    }

    #[test]
    fn a_phone_row_that_cannot_fit_is_tight() {
        let (pointer, touch, tv) = (Metrics::pointer(), Metrics::touch(), Metrics::tv());
        for (m, chrome, filtered, tight) in [
            // A mouse has room, unless the frame and a filter count add up.
            (&pointer, NATIVE, true, false),
            (&pointer, FRAMED, false, false),
            (&pointer, LIGHTS, false, false),
            (&pointer, LIGHTS, true, true),
            // Touch targets fit only without the frame's own buttons.
            (&touch, NATIVE, false, false),
            (&touch, FRAMED, false, true),
            (&touch, LIGHTS, false, true),
            (&tv, FRAMED, false, true),
            (&tv, LIGHTS, false, true),
        ] {
            let fit = header_fit(px(360.), m, chrome, filtered);
            assert_eq!(fit, HeaderFit { tight, ..PHONE }, "{chrome:?} {filtered}");
            // Room comes back before the row stops being a phone's.
            assert_eq!(header_fit(px(560.), m, chrome, filtered), PHONE);
        }
    }

    #[test]
    fn shrinking_only_ever_folds_more() {
        let rank = |fit: HeaderFit| {
            u8::from(!fit.labels)
                + u8::from(fit.folded)
                + u8::from(fit.search_button)
                + u8::from(fit.phone)
                + u8::from(fit.tight)
        };
        for m in [Metrics::pointer(), Metrics::touch(), Metrics::tv()] {
            for chrome in [NATIVE, FRAMED, LIGHTS] {
                let ranks: Vec<_> = (320..1600)
                    .map(|w| rank(header_fit(px(w as f32), &m, chrome, false)))
                    .collect();
                assert!(ranks.windows(2).all(|pair| pair[0] >= pair[1]));
            }
        }
    }
}
