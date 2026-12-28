//! View metrics grouped per view. Values are the former module-local constants of
//! `ui/views/**`, `ui/blocks/**` and `ui/primitives/**`, unchanged, plus the
//! [`SizeClass`] policy that adaptive layouts read.

use gpui::{Pixels, Size, Window};

/// Gap of poster grids and carousels.
pub const GRID_GAP: Pixels = super::space::S12;

/// Size-class boundaries (logical px), following the Android window size
/// classes. [`SizeClass`] is the only reader; views ask for a class, not a width.
pub mod breakpoints {
    use gpui::{Pixels, px};
    /// Widths from here up are [`super::WidthClass::Medium`] (below: `Compact`).
    pub const MEDIUM: Pixels = px(600.);
    /// Widths from here up are [`super::WidthClass::Expanded`].
    pub const EXPANDED: Pixels = px(840.);
    /// Heights below this are compact (landscape phones, short panes).
    pub const COMPACT_HEIGHT: Pixels = px(480.);
}

/// Desktop-tuned width thresholds of single views. They predate
/// [`SizeClass`] and keep the desktop layout unchanged until each view moves
/// onto size classes.
pub mod thresholds {
    use gpui::{Pixels, px};
    /// Window width below which the Detail action row collapses its Watched
    /// and Library toggles to icons (`detail/layout.rs` `compact_actions`).
    pub const DETAIL_ACTIONS_COMPACT_BELOW: Pixels = px(900.);
    /// Window width below which the main-window header compacts: the scope and
    /// filter chips drop their labels and the Transfers status its detail text
    /// (`main_window/mod.rs`, `main_window/header.rs`).
    pub const HEADER_COMPACT_BELOW: Pixels = px(1100.);
    /// Content-frame width from which the Streams inspector sits beside the
    /// list; narrower frames show the play dock instead (`detail/streams_page.rs`).
    pub const STREAMS_INSPECTOR_MIN_FRAME: Pixels = px(1040.);
    /// Content-frame width from which the Streams quality tabs sit in the
    /// filter row; narrower frames move quality into Filters.
    pub const STREAMS_QUALITY_TABS_MIN_FRAME: Pixels = px(720.);
}

/// Width class of a window or container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WidthClass {
    /// Below [`breakpoints::MEDIUM`]: phones in portrait, narrow panes.
    Compact,
    /// From [`breakpoints::MEDIUM`] to below [`breakpoints::EXPANDED`]:
    /// tablets in portrait, phones in landscape, half-width panes.
    Medium,
    /// From [`breakpoints::EXPANDED`] up: desktop windows, tablets in landscape, TV.
    Expanded,
}

impl WidthClass {
    /// The class of `width` logical px.
    pub fn for_width(width: Pixels) -> Self {
        if width < breakpoints::MEDIUM {
            Self::Compact
        } else if width < breakpoints::EXPANDED {
            Self::Medium
        } else {
            Self::Expanded
        }
    }
}

/// Size class of a window ([`window_class`]) or a container
/// (`ui::primitives::adaptive`). Page structure follows the window class; pane
/// structure follows the container class. Pure, so layout policy built on it is
/// unit-testable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SizeClass {
    pub width: WidthClass,
    /// Height below [`breakpoints::COMPACT_HEIGHT`].
    pub compact_height: bool,
}

impl SizeClass {
    /// The class of a window or container of `size`.
    pub fn for_size(size: Size<Pixels>) -> Self {
        Self {
            width: WidthClass::for_width(size.width),
            compact_height: size.height < breakpoints::COMPACT_HEIGHT,
        }
    }
    /// The class of a width alone, for decisions that ignore height
    /// (`compact_height` is false).
    pub fn for_width(width: Pixels) -> Self {
        Self {
            width: WidthClass::for_width(width),
            compact_height: false,
        }
    }
    pub fn is_compact(self) -> bool {
        self.width == WidthClass::Compact
    }
    pub fn is_medium(self) -> bool {
        self.width == WidthClass::Medium
    }
    pub fn is_expanded(self) -> bool {
        self.width == WidthClass::Expanded
    }
}

/// The size class of `window` from its viewport (logical px). Use this for
/// page structure; panes use a container class instead. Not
/// `visual_viewport_bounds()`, which shrinks with a soft keyboard.
pub fn window_class(window: &Window) -> SizeClass {
    SizeClass::for_size(window.viewport_size())
}

pub mod detail {
    use gpui::{Pixels, px};
    pub const PAGE_MAX_WIDTH: Pixels = px(2400.);
    /// Tallest list of collections; longer ones scroll.
    pub const COLLECTIONS_MAX_HEIGHT: Pixels = px(320.);
    pub const EPISODE_CARD_MIN: Pixels = px(280.);
    pub const EPISODE_CARD_MAX: Pixels = px(360.);
    pub const EPISODE_GRID_GAP: Pixels = px(16.);
    pub const SIMILAR_MIN: Pixels = px(140.);
    pub const SIMILAR_MAX: Pixels = px(200.);
    pub const SIMILAR_GAP: Pixels = px(14.);
    pub const CAST_MIN: Pixels = px(112.);
    pub const CAST_MAX: Pixels = px(160.);
    pub const FACT_LABEL_WIDTH: Pixels = px(120.);
    /// Column width bounds of the borderless "Details" facts below the hero.
    pub const DETAIL_FACT_MIN: Pixels = px(200.);
    pub const DETAIL_FACT_MAX: Pixels = px(340.);
    pub const SEASON_TILE_MIN: Pixels = px(184.);
    pub const SEASON_TILE_MAX: Pixels = px(300.);
    pub const SEASON_TILE_GAP: Pixels = px(12.);
    pub const SEASON_POSTER_W: Pixels = px(40.);
    /// Width budget of one season tab ("Season 12" plus padding); seasons
    /// fall back to the tile grid when the tabs would not fit on one line.
    pub const SEASON_TAB_ESTIMATE: Pixels = px(92.);
    pub const STREAMS_POSTER_WIDTH: Pixels = px(104.);
    pub const STREAMS_POSTER_WIDTH_NARROW: Pixels = px(80.);
    pub const STREAMS_DOCK_CLEARANCE: Pixels = px(96.);
    pub const STREAMS_DOCK_SESSION_WIDTH: Pixels = px(340.);
    // Hero and rows (blocks).
    pub const HERO_MIN_HEIGHT: Pixels = px(340.);
    pub const HERO_OVERVIEW_SKELETON_WIDTH: Pixels = px(480.);
    pub const HERO_POSTER_WIDTH: Pixels = px(168.);
    pub const HERO_TEXT_MAX_WIDTH: Pixels = px(640.);
    pub const STREAM_SIZE_WIDTH: Pixels = px(84.);
    pub const STREAM_SEEDERS_WIDTH: Pixels = px(72.);
    pub const QUALITY_TILE_WIDTH: Pixels = px(56.);
    pub const QUALITY_TILE_HEIGHT: Pixels = px(40.);
    pub const OVERVIEW_MAX_WIDTH: Pixels = px(880.);
    /// Inline play panel under the Detail hero (Continue/Resume progress).
    pub const PLAY_PANEL_MAX_WIDTH: Pixels = px(560.);
    /// Fraction of the hero height the backdrop fade covers.
    pub const HERO_FADE_HEIGHT: f32 = 0.45;
    /// Fraction of the hero width the side scrim takes to reach its floor.
    pub const HERO_SIDE_SCRIM_REACH: f32 = 0.7;
    /// Fraction of the hero width the end-edge shade covers.
    pub const HERO_END_SCRIM_REACH: f32 = 0.3;
    /// The dot between facts on the hero meta line.
    pub const META_DOT: Pixels = px(3.);
    /// Below this window width the hero title drops from `Hero` to `Display`.
    pub const HERO_TITLE_COMPACT_BELOW: Pixels = px(900.);
    /// Longest title (characters) set in `Hero` capitals; longer titles step
    /// down to `Display`, and past `HERO_TITLE_DISPLAY_MAX_CHARS` to
    /// `Headline`, so long titles wrap in at most a few lines.
    pub const HERO_TITLE_HERO_MAX_CHARS: usize = 24;
    pub const HERO_TITLE_DISPLAY_MAX_CHARS: usize = 60;
    /// The poster scales with the window, within these bounds.
    pub const HERO_POSTER_FRACTION: f32 = 0.14;
    /// Phone widths: the poster is ~28 % of the window, at least this wide.
    pub const HERO_POSTER_PHONE_FRACTION: f32 = 0.28;
    pub const HERO_POSTER_PHONE_MIN: Pixels = px(80.);
    /// Short windows (landscape phones): a small poster so the primary
    /// action stays above the fold.
    pub const HERO_POSTER_SHORT: Pixels = px(112.);
    /// Overview lines in the hero of a short window and on TV (lines, not
    /// pixels), so the actions are not pushed down.
    pub const HERO_OVERVIEW_LINES_SHORT: usize = 2;
    pub const HERO_OVERVIEW_LINES_TV: usize = 3;
    /// Clearance under the list for the phone dock, which has two rows.
    pub const STREAMS_DOCK_CLEARANCE_STACKED: Pixels = px(152.);
    pub const HERO_POSTER_MIN: Pixels = px(160.);
    pub const HERO_POSTER_MAX: Pixels = px(240.);
    /// Streams inspector: a fraction of the frame within bounds.
    pub const STREAMS_INSPECTOR_FRACTION: f32 = 0.27;
    pub const STREAMS_INSPECTOR_MIN: Pixels = px(340.);
    pub const STREAMS_INSPECTOR_MAX: Pixels = px(400.);
    pub const STREAMS_OVERVIEW_MAX_WIDTH: Pixels = px(920.);
    pub const STREAMS_SEARCH_WIDTH: Pixels = px(240.);
    pub const STREAMS_SEARCH_WIDTH_NARROW: Pixels = px(180.);
    pub const STREAMS_BANNER_WIDTH: Pixels = px(260.);
    /// Cast rows shown before "show all" (count, not pixels).
    pub const CAST_ROWS_COLLAPSED: usize = 2;
}

pub mod browse {
    use gpui::{Pixels, px};
    pub const SEARCH_WIDTH: Pixels = px(440.);
    pub const SEARCH_MIN_WIDTH: Pixels = px(180.);
    /// The search's minimum when the header also holds the window controls.
    pub const SEARCH_MIN_WIDTH_FRAMED: Pixels = px(112.);
    /// Widest inline notice (failure, load more) inside a search group.
    pub const SEARCH_NOTICE_MAX_WIDTH: Pixels = px(560.);
    /// Space above every search group header after the first.
    pub const SEARCH_GROUP_GAP: Pixels = super::super::space::S24;
    /// Child rows rendered beyond the visible ones in grouped search, for
    /// artwork prefetch (count, not pixels).
    pub const SEARCH_OVERSCAN_ROWS: usize = 2;
}

/// Poster cards (`ui::blocks::poster_card`, skeletons).
pub mod poster {
    use gpui::Pixels;
    /// Inset of the rating chip and the Watchlist toggle from the poster edge.
    pub const POSTER_CHIP_INSET: Pixels = super::super::space::S8;
    /// The play button of a Continue watching card.
    pub const POSTER_PLAY: Pixels = super::super::space::S48;
    /// Thickness of its progress line.
    pub const POSTER_PROGRESS: Pixels = super::super::space::S4;
    /// How far down the hover sheen reaches, as a fraction of the height.
    pub const POSTER_SHEEN_REACH: f32 = 0.4;
    /// Poster aspect: height over width (2:3).
    pub const POSTER_ASPECT: f32 = 1.5;
}

/// The main window itself.
pub mod main_window {
    use gpui::{Pixels, px};
    /// The phone layout's width: every layout can be reached by resizing.
    pub const MIN_WIDTH: Pixels = px(360.);
    pub const MIN_HEIGHT: Pixels = px(480.);
}

/// The main-window header (`ui::blocks::toolbar`).
pub mod header {
    use gpui::{Pixels, px};
    /// Width budgets of the header groups whose size comes from their text.
    /// `main_window::header_fit` adds them up to decide what folds; they are
    /// upper bounds, so a row that fits on paper fits on screen.
    pub const SCOPE_TABS_BUDGET: Pixels = px(250.);
    pub const KIND_LABELS_BUDGET: Pixels = px(196.);
    pub const FILTERS_LABEL_BUDGET: Pixels = px(100.);
    /// The transfer rate beside the Transfers glyph while downloading.
    pub const TRANSFER_RATE_BUDGET: Pixels = px(76.);
    /// Header inset at phone width. The end buttons pad their glyphs, so
    /// the glyphs still line up with the page.
    pub const COMPACT_INSET: Pixels = super::super::space::S8;
    /// Logo tile (the lit lamp mark at the start of the Browse header) and
    /// its glyph.
    pub const LOGO: Pixels = px(26.);
    pub const LOGO_GLYPH: Pixels = px(14.);
    /// The unread dot on the bell, its inset from the button's top-right
    /// corner, and the canvas-coloured ring that cuts it out of the glyph.
    pub const DOT: Pixels = px(7.);
    pub const DOT_INSET: Pixels = px(6.);
    pub const DOT_RING: Pixels = px(2.);
    /// The count badge on the Filters button.
    pub const COUNT_BADGE: Pixels = px(16.);
    /// Gap between the start-of-header groups (logo, scope tabs, kind).
    pub const LEADING_GAP: Pixels = super::super::space::S16;
    /// Gap between the quiet icon buttons at the end of the header.
    pub const TRAILING_GAP: Pixels = super::super::space::S2;
    /// Height of the vertical rule between the app actions and the window
    /// controls, and the extra space on each side of it (beyond the
    /// trailing gap).
    pub const CONTROLS_RULE: Pixels = px(20.);
    pub const CONTROLS_RULE_MARGIN: Pixels = super::super::space::S4;
    /// Scroll distance over which the title bar's bottom edge goes from the
    /// resting separator to the strong rim once content is beneath it.
    pub const SCROLL_EDGE_RAMP: Pixels = px(24.);
}

/// The client-side window frame (`blocks::window_frame`).
pub mod window_frame {
    use gpui::{Pixels, Point, point, px};
    /// Transparent border around an untiled client-decorated window: room
    /// for the lift shadow, and the resize hit area.
    pub const FRAME_INSET: Pixels = px(10.);
    /// Header space kept clear for the macOS traffic lights.
    pub const TRAFFIC_LIGHTS: Pixels = px(76.);
    /// Where the traffic lights sit, centred on the 44 px title-bar row.
    pub const TRAFFIC_LIGHTS_ORIGIN: Point<Pixels> = point(px(16.), px(15.));
}

pub mod settings {
    use gpui::{Pixels, px};
    pub const WINDOW_WIDTH: Pixels = px(920.);
    pub const WINDOW_HEIGHT: Pixels = px(640.);
    /// Narrow enough for the phone layout (sidebar as a list, Back).
    pub const MIN_WIDTH: Pixels = px(360.);
    pub const MIN_HEIGHT: Pixels = px(480.);
    /// Section sidebar width (desktop and tablet).
    pub const SIDEBAR_WIDTH: Pixels = px(200.);
    /// Sidebar entry height: pointer, and the phone list.
    pub const NAV_ROW: Pixels = px(38.);
    pub const NAV_ROW_COMPACT: Pixels = px(48.);
    /// Sidebar glyph.
    pub const NAV_ICON: Pixels = px(18.);
    /// Widest the page content grows (TV, wide desktop windows).
    pub const PAGE_MAX_WIDTH: Pixels = px(760.);
    /// Page padding below the content.
    pub const PAGE_PAD_BOTTOM: Pixels = px(40.);
    /// Row grid: the leading logo/icon slot, the glyph inside it, and the
    /// fixed name column that makes every status start at the same x.
    pub const LEAD_SLOT: Pixels = px(32.);
    pub const LEAD_ICON: Pixels = px(20.);
    pub const NAME_COLUMN: Pixels = px(170.);
    /// Gap between the grid columns.
    pub const COLUMN_GAP: Pixels = px(14.);
    /// Row padding before a leading slot (after the action: `space::S12`).
    pub const ROW_PAD_LEAD: Pixels = px(14.);
    /// The connect panel under a service row starts at the name column
    /// (`ROW_PAD_LEAD + LEAD_SLOT + COLUMN_GAP`); on phones at the row padding.
    pub const PANEL_INDENT: Pixels = px(60.);
    /// Space under the connect panel's last line.
    pub const PANEL_PAD_BOTTOM: Pixels = px(14.);
    /// The spinner that replaces the status dot while a check runs.
    pub const STATUS_SPINNER: Pixels = px(10.);
    /// Row heights: a list row and a service row (logo and status).
    pub const ROW_MIN_HEIGHT: Pixels = px(56.);
    pub const SERVICE_ROW_MIN_HEIGHT: Pixels = px(60.);
    /// The coloured status dot before a status word.
    pub const STATUS_DOT: Pixels = px(7.);
    /// The ⓘ affordance beside a name.
    pub const INFO_ICON: Pixels = px(16.);
    /// Space above a group label (none directly under the headline) and below it.
    pub const GROUP_TOP: Pixels = px(28.);
    pub const GROUP_BOTTOM: Pixels = px(10.);
    /// Accent edge of a selected choice card.
    pub const CARD_RING: Pixels = px(1.5);
    /// Theme card preview: height, its sidebar strip and inner tiles.
    pub const THEME_PREVIEW_HEIGHT: Pixels = px(76.);
    pub const THEME_PREVIEW_SIDEBAR: Pixels = px(24.);
    pub const THEME_PREVIEW_TILE_GAP: Pixels = px(5.);
    /// Poster-size preview strip height, and the scale from a poster's
    /// preferred width to its preview width.
    pub const POSTER_STRIP_HEIGHT: Pixels = px(118.);
    pub const POSTER_PREVIEW_SCALE: f32 = 0.45;
    /// Posters drawn in the preview strip (the strip clips the rest).
    pub const POSTER_PREVIEW_COUNT: usize = 12;
    /// Storage usage meter.
    pub const METER_HEIGHT: Pixels = px(10.);
    /// Fill strength of the reserved (not yet downloaded) part of the meter.
    pub const METER_RESERVED_OPACITY: f32 = 0.38;
    /// About: the app mark tile and its glyph.
    pub const ABOUT_MARK: Pixels = px(52.);
    pub const ABOUT_MARK_GLYPH: Pixels = px(28.);
    /// About: the TMDB logo in the attribution line.
    pub const TMDB_LOGO_WIDTH: Pixels = px(72.);
    pub const TMDB_LOGO_HEIGHT: Pixels = px(14.);
    /// Shortcut cards: two columns from this content width.
    pub const SHORTCUT_CARD_MIN: Pixels = px(280.);
    /// Height of one shortcut line.
    pub const SHORTCUT_ROW: Pixels = px(32.);
    /// Language list: the rank column.
    pub const RANK_COLUMN: Pixels = px(22.);
    /// Control column of a form row (selects, secret fields).
    pub const CONTROL_WIDTH: Pixels = px(280.);
    /// Reorderable priority list (metadata providers, subtitle languages).
    pub const LIST_WIDTH: Pixels = px(392.);
}

/// The startup dialog for data this build cannot use.
pub mod data_cleanup {
    use gpui::{Pixels, px};
    pub const WINDOW_WIDTH: Pixels = px(640.);
    pub const WINDOW_HEIGHT: Pixels = px(600.);
    /// Narrow enough for the phone layout.
    pub const MIN_WIDTH: Pixels = px(360.);
    pub const MIN_HEIGHT: Pixels = px(420.);
    /// The text column, like a sheet.
    pub const CONTENT_MAX_WIDTH: Pixels = super::super::size::SHEET_WIDTH;
}

pub mod transfers {
    use gpui::{Pixels, px};
    pub const PANEL_WIDTH: Pixels = px(352.);
    pub const LIST_MAX_HEIGHT: Pixels = px(336.);
    /// Window height the header and the Transfers panel's title, usage line
    /// and actions need around the session list.
    pub const PANEL_RESERVE: Pixels = px(262.);
    /// The same around the notification list, which has less below it.
    pub const NOTIFICATION_RESERVE: Pixels = px(172.);
    /// What the **Stop serving?** confirmation adds below the list.
    pub const STOP_CONFIRM_RESERVE: Pixels = px(120.);
    /// The shortest list still worth scrolling.
    pub const LIST_MIN_HEIGHT: Pixels = px(72.);

    /// A panel list's height in a window of `height` that needs `reserve` for
    /// everything else, so the actions around it stay in view.
    pub fn list_height(height: Pixels, reserve: Pixels, design_max: Pixels) -> Pixels {
        (height - reserve).max(LIST_MIN_HEIGHT).min(design_max)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn lists_shrink_only_in_short_windows() {
            let at = |height| list_height(px(height), PANEL_RESERVE, LIST_MAX_HEIGHT);
            assert_eq!(at(900.), LIST_MAX_HEIGHT);
            assert_eq!(at(680.), LIST_MAX_HEIGHT);
            assert_eq!(at(360.), px(98.));
            assert_eq!(at(240.), LIST_MIN_HEIGHT);
        }
    }
}

pub mod player {
    use gpui::{Pixels, px};
    pub const DOCK_SIDE_INSET: Pixels = px(28.);
    pub const DOCK_BOTTOM_INSET: Pixels = px(23.);
    pub const DOCK_FADE: Pixels = px(72.);
    pub const DOCK_ESTIMATE: Pixels = px(148.);
    pub const TOP_FADE: Pixels = px(48.);
    pub const TOP_BAR_HEIGHT: Pixels = px(48.);
    pub const HELP_COLUMN: Pixels = px(300.);
    /// Tallest results list in the subtitle search sheet.
    pub const SEARCH_LIST_MAX: Pixels = px(280.);
    /// Viewport height the sheet's title, controls and footer need besides the list.
    pub const SEARCH_SHEET_RESERVE: Pixels = px(330.);
    pub const VOLUME_PANEL_EXTRA: Pixels = px(84.);
    pub const VOLUME_TRACK: Pixels = px(4.);
    pub const VOLUME_THUMB: Pixels = px(13.);
    pub const WINDOW_WIDTH: Pixels = px(1100.);
    pub const WINDOW_HEIGHT: Pixels = px(680.);
    /// The smallest window the chrome fits: a phone's width, and title bar,
    /// timeline and one control row with video left between them.
    pub const MIN_WIDTH: Pixels = px(360.);
    pub const MIN_HEIGHT: Pixels = px(240.);
    /// Dock status narrower than this moves to the timeline row.
    pub const STATUS_MIN_WIDTH: Pixels = px(160.);
    /// Height of the **Up next** card, so the volume panel stays clear of it.
    pub const UP_NEXT_ESTIMATE: Pixels = px(140.);
    /// Scrub rail thickness and its knob, at rest / while hovered or dragged.
    pub const TIMELINE_TRACK: Pixels = px(4.);
    pub const TIMELINE_TRACK_ACTIVE: Pixels = px(6.);
    pub const TIMELINE_THUMB: Pixels = px(13.);
    pub const TIMELINE_THUMB_ACTIVE: Pixels = px(16.);
    /// The knob's halo ring.
    pub const TIMELINE_HALO: Pixels = px(4.);
    /// The white arc spinner over the video during a cache stall.
    pub const BUFFERING_SPINNER: Pixels = px(48.);
    /// Width of the scrub preview bubble (time and chapter).
    pub const SCRUB_BUBBLE: Pixels = px(132.);
    pub const HELP_HEADER_ICON: Pixels = px(18.);
    pub const HELP_ROW_MIN_HEIGHT: Pixels = px(24.);
    pub const HELP_MOUSE_LABEL_MAX: Pixels = px(132.);
    pub const DIAGNOSTICS_TOP: Pixels = px(72.);
    pub const DIAGNOSTICS_MAX_WIDTH: Pixels = px(360.);
    /// Width of the **Up next** card above the dock.
    pub const UP_NEXT_WIDTH: Pixels = px(320.);
}

/// Primitive-level metrics that are not component sizes.
pub mod controls {
    use gpui::{Pixels, px};
    /// Choice tile width (`choice_card.rs` TILE_WIDTH).
    pub const CHOICE_TILE_WIDTH: Pixels = px(196.);
    /// Carousel edge slop (`carousel.rs` EDGE_SLOP).
    pub const CAROUSEL_EDGE_SLOP: Pixels = px(1.0);
    /// Scrollbar hit area while hovered (rest is `space::S6`).
    pub const SCROLLBAR_HOVER_WIDTH: Pixels = px(10.);
    /// End gutter of a scroll column beside other content: the hovered
    /// scrollbar plus air, so the thumb never touches the content.
    pub const SCROLLBAR_LANE: Pixels = px(16.);
    /// Mouse-wheel travel per reported line: 100 px for a usual three-line
    /// notch, independent of the scroller's text line height.
    pub const WHEEL_LINE: Pixels = px(100. / 3.);
    /// Minimum width of a menu panel.
    pub const MENU_MIN_WIDTH: Pixels = px(236.);
    /// Active-tab underline: distance from the bottom edge and thickness.
    pub const INDICATOR_INSET: Pixels = px(3.);
    pub const INDICATOR_THICKNESS: Pixels = px(2.);
    /// Width of a toast card in the bottom-right toast region.
    pub const TOAST_WIDTH: Pixels = px(340.);
    /// Most toasts shown at once; older open toasts wait for a free slot.
    pub const TOAST_MAX_VISIBLE: usize = 3;
    /// Most entries the notification log keeps (oldest dropped first).
    pub const TOAST_LOG_LIMIT: usize = 50;
    /// Unread-count badge on a toolbar icon: height and minimum width.
    pub const COUNT_BADGE: Pixels = px(14.);
    /// Glyph in a badge (the rating star, a status mark).
    pub const BADGE_GLYPH: Pixels = px(11.);
    /// Switch track (34 × 20) and its knob (16). The knob sits
    /// `space::S2` inside the track and travels `SWITCH_WIDTH -
    /// SWITCH_HEIGHT`; fixed geometry rather than a density metric.
    pub const SWITCH_WIDTH: Pixels = px(34.);
    pub const SWITCH_HEIGHT: Pixels = px(20.);
    pub const SWITCH_KNOB: Pixels = px(16.);
    /// Checkbox box and its check glyph.
    pub const CHECK_BOX: Pixels = px(18.);
    pub const CHECK_GLYPH: Pixels = px(12.);
    /// Button side padding at `ControlSize::Md` / `Sm`, and the gap between
    /// glyph and label.
    pub const BUTTON_PAD_LG: Pixels = px(18.);
    pub const BUTTON_PAD_MD: Pixels = px(14.);
    pub const BUTTON_PAD_SM: Pixels = px(10.);
    pub const BUTTON_GAP_MD: Pixels = px(7.);
    pub const BUTTON_GAP_SM: Pixels = px(6.);
    /// Segmented option side padding.
    pub const SEGMENT_PAD_X: Pixels = px(12.);
    /// Text-tab padding: sides (the lamp underline is inset by the same
    /// amount) and the underline's gap to the bottom edge.
    pub const TAB_PAD_X: Pixels = px(10.);
    pub const TAB_UNDERLINE_BOTTOM: Pixels = px(1.);
    /// Field side padding.
    pub const FIELD_PAD_X: Pixels = px(10.);
    /// A field's leading glyph (search, unit).
    pub const FIELD_GLYPH: Pixels = px(15.);
    /// Menu: panel padding, row side padding, gap between glyph and label,
    /// and the separator's vertical and side inset.
    pub const MENU_PAD: Pixels = px(5.);
    pub const MENU_ROW_PAD_X: Pixels = px(9.);
    pub const MENU_ROW_GAP: Pixels = px(10.);
    pub const MENU_SEPARATOR_Y: Pixels = px(5.);
    /// A menu row's leading glyph.
    pub const MENU_GLYPH: Pixels = px(15.);
    /// Menu-header (overline) padding: top, bottom.
    pub const MENU_HEADER_TOP: Pixels = px(7.);
    pub const MENU_HEADER_BOTTOM: Pixels = px(5.);
    /// Keycap hint padding: sides and top/bottom.
    pub const KBD_PAD_X: Pixels = px(5.);
    pub const KBD_PAD_Y: Pixels = px(3.);
    /// Toast: icon tile, close button and the timer line.
    pub const TOAST_TILE: Pixels = px(28.);
    pub const TOAST_CLOSE: Pixels = px(24.);
    pub const TOAST_TIMER: Pixels = px(2.);
    pub const TOAST_GLYPH: Pixels = px(16.);
    /// Between a toast's tile, text and close button.
    pub const TOAST_GAP: Pixels = px(10.);
    pub const TOAST_CLOSE_GLYPH: Pixels = px(13.);
    /// Tooltip padding: sides and top/bottom.
    pub const TOOLTIP_PAD_X: Pixels = px(8.);
    pub const TOOLTIP_PAD_Y: Pixels = px(7.);
    /// Longer tooltips (explanations) wrap at this width.
    pub const TOOLTIP_MAX_WIDTH: Pixels = px(280.);
    /// List row padding (sides, top/bottom) and the selection marker:
    /// width and inset from the row's top and bottom.
    pub const LIST_ROW_PAD_X: Pixels = px(12.);
    pub const LIST_ROW_PAD_Y: Pixels = px(9.);
    pub const LIST_MARKER: Pixels = px(3.);
    pub const LIST_MARKER_INSET: Pixels = px(9.);
    /// Progress: bar thickness and the head bead; comet length as a
    /// fraction of the track.
    pub const PROGRESS_BAR: Pixels = px(3.);
    pub const PROGRESS_BEAD: Pixels = px(8.);
    pub const COMET_FRACTION: f32 = 0.34;
    /// Spinner stroke box sizes: inline (in buttons) and default.
    pub const SPINNER_INLINE: Pixels = px(14.);
    pub const SPINNER: Pixels = px(22.);
    /// Skeleton text line height.
    pub const SKELETON_LINE: Pixels = px(10.);
    /// The sheen band's width as a fraction of its region, and its tilt.
    pub const SHEEN_BAND: f32 = 0.4;
    pub const SHEEN_ANGLE: f32 = 100.;
    /// Scrollbar thumb: idle and hovered width, inset from the edge.
    pub const SCROLLBAR_THUMB: Pixels = px(4.);
    pub const SCROLLBAR_THUMB_HOVER: Pixels = px(6.);
    pub const SCROLLBAR_THUMB_MIN: Pixels = px(20.);
    /// Height of the notification list before it scrolls.
    pub const NOTIFICATION_LIST_MAX_HEIGHT: Pixels = px(420.);
}

/// Placement of floating overlays (`ui::primitives::overlay`).
pub mod overlay {
    use super::super::space;
    use gpui::Pixels;
    /// Smallest distance between an anchored overlay and the window edge; an
    /// overlay's largest size is the window minus this on each side.
    pub const MARGIN: Pixels = space::S8;
    /// Distance between a trigger and the overlay it opens (popover, menu,
    /// select, header panels): the same for every trigger.
    pub const GAP: Pixels = space::S6;
    /// An overlay longer than the room on its preferred side moves to the
    /// opposite side only when that side has at least this many times the
    /// room; otherwise it stays, capped to the room, and scrolls.
    pub const FLIP_ROOM_RATIO: f32 = 1.5;
    /// Space a bottom sheet always leaves above it, so the scrim stays
    /// visible and tappable on short windows.
    pub const SHEET_TOP_CLEARANCE: Pixels = space::S48;
}

/// The Streams page: stream cards, the health meter and the inspector.
pub mod streams {
    use super::super::space;
    use gpui::{Pixels, px};
    /// Windows shorter than this (landscape phones, TV) get a one-line
    /// Streams header, so the cards keep the height.
    pub const SHORT_HEADER_BELOW: Pixels = px(600.);
    /// Space between stream cards in the list.
    pub const CARD_GAP: Pixels = space::S6;
    /// Account column: "In AllDebrid" or "Checking".
    pub const ACCOUNT_WIDTH: Pixels = px(112.);
    /// Size and bitrate column.
    pub const SIZE_WIDTH: Pixels = px(76.);
    /// Health meter, seeder count and health word.
    pub const HEALTH_WIDTH: Pixels = px(92.);
    /// The round play button a card shows on hover and selection.
    pub const PLAY_DISC: Pixels = px(28.);
    /// Quality plate (resolution over the dynamic range).
    pub const PLATE_WIDTH: Pixels = px(56.);
    pub const PLATE_HEIGHT: Pixels = px(44.);
    pub const PLATE_WIDTH_COMPACT: Pixels = px(48.);
    pub const PLATE_HEIGHT_COMPACT: Pixels = px(40.);
    /// The four bars of the health meter: width, gap, and their heights.
    pub const HEALTH_BAR_WIDTH: Pixels = px(3.);
    pub const HEALTH_BAR_GAP: Pixels = space::S2;
    pub const HEALTH_BAR_HEIGHTS: [Pixels; 4] = [px(4.), px(7.), px(10.), px(12.)];
    /// Key column of the inspector's facts list.
    pub const FACT_KEY_WIDTH: Pixels = px(84.);
    /// Below this list width cards stack their facts under the title.
    pub const CARD_COMPACT_BELOW: Pixels = px(620.);
    /// Cards rendered before "Show more" (count, not pixels).
    pub const CARDS_PAGE: usize = 60;
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size};

    #[test]
    fn breakpoints_are_ordered_and_ranges_sane() {
        assert!(breakpoints::MEDIUM < breakpoints::EXPANDED);
        assert!(breakpoints::EXPANDED < thresholds::DETAIL_ACTIONS_COMPACT_BELOW);
        assert!(thresholds::DETAIL_ACTIONS_COMPACT_BELOW < thresholds::STREAMS_INSPECTOR_MIN_FRAME);
        assert!(thresholds::STREAMS_INSPECTOR_MIN_FRAME < thresholds::HEADER_COMPACT_BELOW);
        assert!(detail::EPISODE_CARD_MIN < detail::EPISODE_CARD_MAX);
        assert!(detail::SIMILAR_MIN < detail::SIMILAR_MAX);
        assert!(detail::CAST_MIN < detail::CAST_MAX);
        assert!(detail::DETAIL_FACT_MIN < detail::DETAIL_FACT_MAX);
        assert!(detail::SEASON_TILE_MIN < detail::SEASON_TILE_MAX);
        assert!(browse::SEARCH_MIN_WIDTH < browse::SEARCH_WIDTH);
        assert!(player::VOLUME_TRACK < player::VOLUME_THUMB);
    }

    #[test]
    fn view_thresholds_keep_their_desktop_values() {
        assert_eq!(thresholds::DETAIL_ACTIONS_COMPACT_BELOW, px(900.));
        assert_eq!(thresholds::STREAMS_INSPECTOR_MIN_FRAME, px(1040.));
        assert_eq!(thresholds::HEADER_COMPACT_BELOW, px(1100.));
    }

    #[test]
    fn width_class_boundaries() {
        for (width, class) in [
            (0., WidthClass::Compact),
            (360., WidthClass::Compact),
            (599.9, WidthClass::Compact),
            (600., WidthClass::Medium),
            (839.9, WidthClass::Medium),
            (840., WidthClass::Expanded),
            (1440., WidthClass::Expanded),
        ] {
            assert_eq!(WidthClass::for_width(px(width)), class, "{width}");
            assert_eq!(SizeClass::for_width(px(width)).width, class, "{width}");
        }
        assert!(WidthClass::Compact < WidthClass::Medium);
        assert!(WidthClass::Medium < WidthClass::Expanded);
    }

    #[test]
    fn compact_height_boundary_and_profiles() {
        let class = |w: f32, h: f32| SizeClass::for_size(size(px(w), px(h)));
        assert!(class(1440., 479.9).compact_height);
        assert!(!class(1440., 480.).compact_height);
        assert!(!SizeClass::for_width(px(360.)).compact_height);
        // The QA driver's profiles.
        let phone = class(360., 780.);
        assert!(phone.is_compact() && !phone.compact_height);
        let phone_landscape = class(780., 360.);
        assert!(phone_landscape.is_medium() && phone_landscape.compact_height);
        let tablet = class(800., 1280.);
        assert!(tablet.is_medium() && !tablet.compact_height);
        assert!(class(1280., 800.).is_expanded());
        assert!(class(1440., 900.).is_expanded());
        let tv = class(960., 540.);
        assert!(tv.is_expanded() && !tv.compact_height);
    }
}
