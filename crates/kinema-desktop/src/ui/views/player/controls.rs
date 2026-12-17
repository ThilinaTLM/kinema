//! Pure Cinema Dock policies: pointer-to-value mapping, scrub display state,
//! chapter lookup and label formatting. No GPUI types, so they are unit-tested.
use crate::ui::theme::motion::timing;
use std::time::Instant;

use super::search_model::ONLINE_SOURCE;
use kinema_core::tracks::{MediaNames, TrackFacts, TrackLabel, TrackRole};
use kinema_mpv::{Chapter, MAX_VOLUME, Track, TrackKind};

/// Volume change for the Up/Down keys.
pub const VOLUME_STEP: f64 = 5.;
const PENDING_SEEK_TOLERANCE: f64 = 2.;

/// Horizontal position within `[left, left + width]` as 0..=1; NaN/zero width → 0.
pub fn ratio_in_span(pos: f32, start: f32, len: f32) -> f32 {
    if !pos.is_finite() || !start.is_finite() || !len.is_finite() || len <= 0. {
        return 0.;
    }
    ((pos - start) / len).clamp(0., 1.)
}

/// Whole-percent volume for a vertical slider whose top is `MAX_VOLUME`.
pub fn volume_at(y: f32, top: f32, height: f32) -> f64 {
    (f64::from(1. - ratio_in_span(y, top, height)) * MAX_VOLUME).round()
}

/// Vertical volume rail length: a quarter of the viewport height, bounded so the
/// minimum window keeps dock clearance and large windows gain precision.
pub fn volume_rail_height(viewport_height: f32) -> f32 {
    if viewport_height.is_finite() {
        (viewport_height * 0.25).clamp(128., 220.)
    } else {
        128.
    }
}

/// Top of a floating panel centred in the free band between `top` and `bottom`,
/// never above `top`.
pub fn centered_top(top: f32, bottom: f32, panel: f32) -> f32 {
    ((top + bottom - panel) / 2.).max(top)
}

/// Contiguous split of ordered group sizes into at most `columns` columns,
/// minimising the tallest column (brute force; the catalog is tiny).
pub fn balance_columns(sizes: &[usize], columns: usize) -> Vec<std::ops::Range<usize>> {
    fn best(sizes: &[usize], start: usize, columns: usize) -> (usize, Vec<std::ops::Range<usize>>) {
        let rest: usize = sizes[start..].iter().sum();
        if columns <= 1 || sizes.len() - start <= 1 {
            return (rest, std::iter::once(start..sizes.len()).collect());
        }
        let mut answer = (rest, std::iter::once(start..sizes.len()).collect());
        let mut height = 0;
        for end in start + 1..sizes.len() {
            height += sizes[end - 1];
            let (tail, mut ranges) = best(sizes, end, columns - 1);
            let tallest = height.max(tail);
            if tallest < answer.0 {
                ranges.insert(0, start..end);
                answer = (tallest, ranges);
            }
        }
        answer
    }
    if sizes.is_empty() {
        return Vec::new();
    }
    best(sizes, 0, columns.max(1)).1
}

/// Slider fill fraction for a volume in `0..=MAX_VOLUME`.
pub fn volume_fraction(volume: f64) -> f32 {
    if volume.is_finite() {
        (volume / MAX_VOLUME).clamp(0., 1.) as f32
    } else {
        0.
    }
}

pub fn step_volume(volume: f64, delta: f64) -> f64 {
    if volume.is_finite() {
        (volume + delta).clamp(0., MAX_VOLUME).round()
    } else {
        0.
    }
}

/// An in-progress or just-committed timeline gesture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scrub {
    /// Pointer is down; value is the ratio under the pointer.
    Dragging(f64),
    /// Released; waiting for the backend to reach `target` seconds.
    Pending { target: f64, since: Instant },
}

/// Thumb/fill seconds to display for the given gesture and backend position.
pub fn displayed_position(scrub: Option<Scrub>, position: f64, duration: f64, now: Instant) -> f64 {
    match scrub {
        Some(Scrub::Dragging(ratio)) => ratio.clamp(0., 1.) * duration,
        Some(Scrub::Pending { target, since })
            if now.duration_since(since) < timing::REQUEST_PENDING
                && (position - target).abs() > PENDING_SEEK_TOLERANCE =>
        {
            target
        }
        _ => position,
    }
}

/// The buffering spinner shows once a cache stall has lasted the delay.
pub fn buffering_spinner_shown(since: Option<Instant>, now: Instant) -> bool {
    since.is_some_and(|since| {
        now.saturating_duration_since(since) >= timing::BUFFERING_SPINNER_DELAY
    })
}

/// A pending seek is finished once it times out or the backend arrives.
pub fn scrub_settled(scrub: Option<Scrub>, position: f64, now: Instant) -> bool {
    match scrub {
        Some(Scrub::Pending { target, since }) => {
            now.duration_since(since) >= timing::REQUEST_PENDING
                || (position - target).abs() <= PENDING_SEEK_TOLERANCE
        }
        _ => false,
    }
}

/// Index of the chapter containing `time`; chapters must be sorted by start.
pub fn chapter_index(chapters: &[Chapter], time: f64) -> Option<usize> {
    chapters.iter().rposition(|chapter| time >= chapter.time)
}

/// Interior chapter boundaries as ratios, skipping the start and out-of-range marks.
pub fn chapter_ticks(chapters: &[Chapter], duration: f64) -> Vec<f32> {
    if !(duration.is_finite() && duration > 0.) {
        return Vec::new();
    }
    chapters
        .iter()
        .filter(|c| c.time.is_finite() && c.time > 0. && c.time < duration)
        .map(|c| (c.time / duration) as f32)
        .collect()
}

/// Left edge for a floating label of `width` centred on `ratio`, kept inside the track.
pub fn bubble_left(ratio: f32, track: f32, width: f32) -> f32 {
    let center = ratio.clamp(0., 1.) * track;
    center.clamp(width / 2., (track - width / 2.).max(width / 2.)) - width / 2.
}

/// Lowest `sub-pos` the dock may request; keeps subtitles on screen on short windows.
const SUBTITLE_POSITION_FLOOR: u8 = 40;

/// mpv `sub-pos` (100 = default bottom) that keeps subtitles above the chrome.
/// `occupied` is the bottom band covered by the dock including its margin and a
/// gap, `viewport` the full render height; both in the same unit. mpv positions
/// subtitles against the whole render surface, so video letterboxing does not
/// change the result. Hidden chrome (or unusable geometry) restores 100.
pub fn subtitle_position(chrome_visible: bool, occupied: f32, viewport: f32) -> u8 {
    if !chrome_visible || !occupied.is_finite() || !viewport.is_finite() || viewport <= 0. {
        return 100;
    }
    let covered = (occupied.max(0.) / viewport * 100.).ceil().min(100.) as u8;
    (100 - covered).max(SUBTITLE_POSITION_FLOOR)
}

/// What the pointer-hiding policy observes in one sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct PointerScene {
    /// The Cinema Dock and title are drawn (any reason, including hover or menus).
    pub chrome_visible: bool,
    /// A video frame is presented; audio-only and status panels keep the pointer.
    pub video_shown: bool,
    /// The player window has OS keyboard focus.
    pub window_active: bool,
    /// The pointer is over this window's viewport.
    pub pointer_inside: bool,
    /// A card, sheet, prompt or drop hint is drawn over the video.
    pub overlay_shown: bool,
}

/// Whether the pointer should be hidden: only over bare video while the chrome
/// has auto-hidden, never over chrome, menus or overlays, or when unfocused.
pub fn pointer_hidden(scene: PointerScene) -> bool {
    !scene.chrome_visible
        && scene.video_shown
        && scene.window_active
        && scene.pointer_inside
        && !scene.overlay_shown
}

/// Edge trigger for [`pointer_hidden`]. The platform shows the pointer again
/// on movement (which also reveals the chrome), so hiding is requested once per
/// transition rather than every sample.
#[derive(Clone, Copy, Debug, Default)]
pub struct PointerHide {
    hidden: bool,
}

impl PointerHide {
    /// Records this sample's policy; true only when the pointer should be
    /// hidden now and was not already.
    pub fn observe(&mut self, hidden: bool) -> bool {
        let hide = hidden && !self.hidden;
        self.hidden = hidden;
        hide
    }
}

/// Volume to show while a requested change has not yet been reported back.
pub fn displayed_volume(requested: Option<(f64, Instant)>, actual: f64, now: Instant) -> f64 {
    match requested {
        Some((volume, _)) if !volume_settled(requested, actual, now) => volume,
        _ => actual,
    }
}

pub fn volume_settled(requested: Option<(f64, Instant)>, actual: f64, now: Instant) -> bool {
    requested.is_some_and(|(volume, since)| {
        now.duration_since(since) >= timing::REQUEST_PENDING || (actual - volume).abs() < 0.5
    })
}

pub fn chapter_label(index: usize, chapter: &Chapter) -> String {
    match chapter.title.as_deref().map(str::trim) {
        Some(title) if !title.is_empty() => title.to_owned(),
        _ => format!("Chapter {}", index + 1),
    }
}

/// Readable menu labels for one kind of track, in order (see `kinema_core::tracks`).
/// `names` (what is playing) only shortens added files' names for display.
pub fn track_labels(
    kind: TrackKind,
    tracks: &[&Track],
    names: Option<MediaNames<'_>>,
    online: &[i64],
) -> Vec<TrackLabel> {
    let role = if kind == TrackKind::Audio {
        TrackRole::Audio
    } else {
        TrackRole::Subtitle
    };
    let facts: Vec<TrackFacts<'_>> = tracks
        .iter()
        .map(|t| TrackFacts {
            id: t.id,
            title: t.title.as_deref(),
            lang: t.lang.as_deref(),
            codec: t.codec.as_deref(),
            channels: t.channels,
            external: t.external,
            forced: t.forced,
            hearing_impaired: t.hearing_impaired,
            source: (t.external && online.contains(&t.id)).then_some(ONLINE_SOURCE),
        })
        .collect();
    kinema_core::tracks::track_labels(role, &facts, names)
}

pub fn speed_label(speed: f64) -> String {
    format!("{}×", (speed * 100.).round() / 100.)
}

pub fn format_clock(seconds: f64) -> String {
    let seconds = if seconds.is_finite() {
        seconds.max(0.).floor() as u64
    } else {
        0
    };
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

pub fn format_remaining(position: f64, duration: f64) -> String {
    format!("−{}", format_clock((duration - position).max(0.)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    use std::time::Duration;

    fn chapters() -> Vec<Chapter> {
        [0., 100., 300.]
            .into_iter()
            .map(|time| Chapter { time, title: None })
            .collect()
    }

    fn idle_video() -> PointerScene {
        PointerScene {
            chrome_visible: false,
            video_shown: true,
            window_active: true,
            pointer_inside: true,
            overlay_shown: false,
        }
    }

    #[test]
    fn pointer_hides_only_over_bare_video_in_a_focused_window() {
        assert!(pointer_hidden(idle_video()));
        for scene in [
            PointerScene {
                chrome_visible: true,
                ..idle_video()
            },
            PointerScene {
                video_shown: false,
                ..idle_video()
            },
            PointerScene {
                window_active: false,
                ..idle_video()
            },
            PointerScene {
                pointer_inside: false,
                ..idle_video()
            },
            PointerScene {
                overlay_shown: true,
                ..idle_video()
            },
            PointerScene::default(),
        ] {
            assert!(!pointer_hidden(scene), "{scene:?}");
        }
    }

    #[test]
    fn pointer_hide_fires_once_per_transition_and_rearms() {
        let mut hide = PointerHide::default();
        assert!(!hide.observe(false));
        assert!(hide.observe(true));
        // Repeated samples must not re-hide a pointer the user just moved.
        assert!(!hide.observe(true));
        assert!(!hide.observe(true));
        // Movement reveals the chrome; the next auto-hide hides again.
        assert!(!hide.observe(false));
        assert!(hide.observe(true));
    }

    #[test]
    fn pointer_mapping_clamps_and_rejects_bad_geometry() {
        assert_eq!(ratio_in_span(-5., 0., 100.), 0.);
        assert_eq!(ratio_in_span(500., 0., 100.), 1.);
        assert_eq!(ratio_in_span(25., 0., 100.), 0.25);
        assert_eq!(ratio_in_span(25., 0., 0.), 0.);
        assert_eq!(ratio_in_span(f32::NAN, 0., 10.), 0.);
    }
    #[test]
    fn vertical_volume_is_top_down_and_whole_percent() {
        assert_eq!(volume_at(0., 0., 150.), 150.);
        assert_eq!(volume_at(150., 0., 150.), 0.);
        assert_eq!(volume_at(50., 0., 150.), 100.);
        assert_eq!(volume_at(-40., 0., 150.), 150.);
        assert_eq!(volume_fraction(150.), 1.);
        assert_eq!(volume_fraction(75.), 0.5);
        assert_eq!(volume_fraction(f64::NAN), 0.);
        assert_eq!(volume_rail_height(440.), 128.);
        assert_eq!(volume_rail_height(800.), 200.);
        assert_eq!(volume_rail_height(1600.), 220.);
        assert_eq!(volume_rail_height(f32::NAN), 128.);
        assert_eq!(centered_top(48., 328., 212.), 82.);
        assert_eq!(centered_top(48., 200., 212.), 48.);
        assert_eq!(
            balance_columns(&[7, 4, 5, 5, 8, 3], 3),
            vec![0..2, 2..4, 4..6]
        );
        assert_eq!(balance_columns(&[7, 4, 5, 5, 8, 3], 1), vec![0..6]);
        assert_eq!(balance_columns(&[3], 3), vec![0..1]);
        assert!(balance_columns(&[], 2).is_empty());
    }
    #[test]
    fn volume_steps_stay_in_range() {
        assert_eq!(step_volume(98., VOLUME_STEP), 103.);
        assert_eq!(step_volume(148., VOLUME_STEP), 150.);
        assert_eq!(step_volume(3., -VOLUME_STEP), 0.);
        assert_eq!(step_volume(f64::NAN, VOLUME_STEP), 0.);
    }
    #[test]
    fn scrub_display_and_settling() {
        let t = Instant::now();
        assert_eq!(displayed_position(None, 10., 100., t), 10.);
        assert_eq!(
            displayed_position(Some(Scrub::Dragging(0.5)), 10., 100., t),
            50.
        );
        let pending = Some(Scrub::Pending {
            target: 50.,
            since: t,
        });
        assert_eq!(displayed_position(pending, 10., 100., t), 50.);
        assert_eq!(displayed_position(pending, 49., 100., t), 49.);
        assert!(scrub_settled(pending, 49., t));
        assert!(!scrub_settled(pending, 10., t));
        assert!(scrub_settled(pending, 10., t + Duration::from_secs(2)));
        assert_eq!(
            displayed_position(pending, 10., 100., t + Duration::from_secs(2)),
            10.
        );
    }
    #[test]
    fn buffering_spinner_waits_for_a_real_stall() {
        let start = Instant::now();
        assert!(!buffering_spinner_shown(None, start));
        assert!(!buffering_spinner_shown(Some(start), start));
        assert!(!buffering_spinner_shown(
            Some(start),
            start + timing::BUFFERING_SPINNER_DELAY / 2
        ));
        assert!(buffering_spinner_shown(
            Some(start),
            start + timing::BUFFERING_SPINNER_DELAY
        ));
    }

    #[test]
    fn chapter_lookup_and_ticks() {
        let c = chapters();
        assert_eq!(chapter_index(&c, 0.), Some(0));
        assert_eq!(chapter_index(&c, 299.9), Some(1));
        assert_eq!(chapter_index(&c, 300.), Some(2));
        assert_eq!(chapter_index(&[], 5.), None);
        assert_eq!(chapter_ticks(&c, 600.), vec![1. / 6., 0.5]);
        assert!(chapter_ticks(&c, 0.).is_empty());
        assert_eq!(chapter_ticks(&c, 200.), vec![0.5]);
    }
    #[test]
    fn bubble_stays_inside_track() {
        assert_eq!(bubble_left(0., 400., 100.), 0.);
        assert_eq!(bubble_left(1., 400., 100.), 300.);
        assert_eq!(bubble_left(0.5, 400., 100.), 150.);
        assert_eq!(bubble_left(0.5, 50., 100.), 0.);
    }
    #[test]
    fn clock_formats() {
        assert_eq!(format_clock(3661.), "1:01:01");
        assert_eq!(format_remaining(90., 100.), "−0:10");
        assert_eq!(format_remaining(120., 100.), "−0:00");
    }

    #[test]
    fn labels_fall_back_to_real_metadata() {
        use kinema_mpv::TrackKind;
        let track = |title: Option<&str>, lang: Option<&str>| Track {
            id: 7,
            kind: TrackKind::Audio,
            title: title.map(Into::into),
            lang: lang.map(Into::into),
            selected: false,
            external: false,
            forced: false,
            hearing_impaired: false,
            codec: None,
            channels: None,
        };
        let labels = |tracks: &[Track]| {
            track_labels(
                TrackKind::Audio,
                &tracks.iter().collect::<Vec<_>>(),
                None,
                &[],
            )
            .into_iter()
            .map(|l| l.primary)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&[
                track(Some("Stereo"), Some("en")),
                track(None, Some("fr")),
                track(Some(" "), None)
            ]),
            ["English · Stereo", "French", "Track 7"]
        );
        let chapter = Chapter {
            time: 0.,
            title: Some("".into()),
        };
        assert_eq!(chapter_label(2, &chapter), "Chapter 3");
        assert_eq!(speed_label(1.), "1×");
        assert_eq!(speed_label(1.25), "1.25×");
    }
    #[test]
    fn requested_volume_shows_until_reported_or_expired() {
        let t = Instant::now();
        let req = Some((30., t));
        assert_eq!(displayed_volume(req, 80., t), 30.);
        assert_eq!(displayed_volume(req, 30., t), 30.);
        assert_eq!(displayed_volume(req, 80., t + Duration::from_secs(2)), 80.);
        assert_eq!(displayed_volume(None, 80., t), 80.);
    }

    #[test]
    fn subtitles_rise_above_visible_chrome_only() {
        assert_eq!(subtitle_position(false, 150., 600.), 100);
        assert_eq!(subtitle_position(true, 150., 600.), 75);
        assert_eq!(subtitle_position(true, 176., 440.), 60);
        assert_eq!(subtitle_position(true, 150., 1080.), 86);
        // Short windows never push subtitles past the floor; bad geometry restores.
        assert_eq!(subtitle_position(true, 400., 440.), 40);
        assert_eq!(subtitle_position(true, 150., 0.), 100);
        assert_eq!(subtitle_position(true, f32::NAN, 600.), 100);
    }
}

/// Next strictly adjacent speed preset, including intermediate observations.
pub fn adjacent_speed(speed: f64, presets: &[f64], forward: bool) -> Option<f64> {
    if !speed.is_finite() {
        return None;
    }
    if forward {
        presets.iter().copied().find(|v| *v > speed)
    } else {
        presets.iter().rev().copied().find(|v| *v < speed)
    }
}

pub fn adjacent_chapter(chapters: &[Chapter], position: f64, forward: bool) -> Option<f64> {
    if !position.is_finite() {
        return None;
    }
    let current = chapter_index(chapters, position);
    let next = if forward {
        current.map_or(Some(0), |i| i.checked_add(1))
    } else {
        current.and_then(|i| i.checked_sub(1))
    }?;
    chapters
        .get(next)
        .map(|c| c.time)
        .filter(|time| time.is_finite() && *time >= 0.)
}

/// Outer None means unavailable, inner None is the explicit subtitle Off slot.
pub fn cycle_track(
    tracks: &[Track],
    kind: kinema_mpv::TrackKind,
    forward: bool,
) -> Option<Option<i64>> {
    let filtered: Vec<_> = tracks.iter().filter(|t| t.kind == kind).collect();
    if filtered.is_empty() {
        return None;
    }
    let off = kind == kinema_mpv::TrackKind::Subtitle;
    let count = filtered.len() + usize::from(off);
    let selected = filtered.iter().position(|t| t.selected);
    let current = selected.or(if off { Some(filtered.len()) } else { None });
    let index = match (current, forward) {
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    };
    Some(filtered.get(index).map(|t| t.id))
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;
    use kinema_mpv::TrackKind;
    #[test]
    fn speed_and_chapter_edges_do_not_wrap() {
        let speeds = [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.];
        assert_eq!(adjacent_speed(1.1, &speeds, true), Some(1.25));
        assert_eq!(adjacent_speed(1.1, &speeds, false), Some(1.));
        assert_eq!(adjacent_speed(2., &speeds, true), None);
        assert_eq!(adjacent_speed(0.5, &speeds, false), None);
        let chapters = [10., 50., 90.].map(|time| Chapter { time, title: None });
        assert_eq!(adjacent_chapter(&chapters, 0., true), Some(10.));
        assert_eq!(adjacent_chapter(&chapters, 0., false), None);
        assert_eq!(adjacent_chapter(&chapters, 51., false), Some(10.));
        assert_eq!(adjacent_chapter(&chapters, 90., true), None);
        assert_eq!(adjacent_chapter(&[], 0., true), None);
    }
    #[test]
    fn cycling_uses_ids_and_distinct_off_slot() {
        let track = |id, kind, selected| Track {
            id,
            kind,
            selected,
            title: None,
            lang: None,
            external: false,
            forced: false,
            hearing_impaired: false,
            codec: None,
            channels: None,
        };
        let tracks = [
            track(42, TrackKind::Subtitle, true),
            track(3, TrackKind::Audio, true),
            track(91, TrackKind::Subtitle, false),
        ];
        assert_eq!(
            cycle_track(&tracks, TrackKind::Subtitle, true),
            Some(Some(91))
        );
        assert_eq!(cycle_track(&tracks, TrackKind::Subtitle, false), Some(None));
        assert_eq!(cycle_track(&tracks, TrackKind::Audio, true), Some(Some(3)));
        assert_eq!(cycle_track(&[], TrackKind::Audio, true), None);
        let off = [track(91, TrackKind::Subtitle, false)];
        assert_eq!(cycle_track(&off, TrackKind::Subtitle, true), Some(Some(91)));
    }
}
