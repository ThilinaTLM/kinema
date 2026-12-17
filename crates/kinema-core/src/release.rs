//! Facts parsed from an indexer release, for display, filtering and the
//! suggested stream. One parser: the traits shared with release matching come
//! from [`ReleaseTraits::parse`], and this module adds the display-only facts
//! (tier, audio channels and Atmos, languages, tracker, cam copies, season
//! packs).
//!
//! Every fact is a **hint read from the name**. A fact the name does not state
//! is `None`/`false`/empty, which means "unknown", never "absent": no HDR flag
//! does not mean SDR, and no language does not mean English.

use crate::episode_continuity::{AudioFormat, Codec, ReleaseTraits, Resolution, Source};
use crate::sources::{EpisodeSpan, SourceCandidate, combined_episodes};

/// Resolution bucket used by the quality filter and the quality plate.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Tier {
    /// No resolution, or below 720p.
    Other,
    /// 720p.
    Sd,
    /// 1080p and 1440p.
    Hd,
    /// 2160p / 4K.
    Uhd,
}

impl Tier {
    pub fn of(resolution: Option<Resolution>) -> Self {
        match resolution {
            Some(Resolution::P2160) => Self::Uhd,
            Some(Resolution::P1080 | Resolution::P1440) => Self::Hd,
            Some(Resolution::P720) => Self::Sd,
            _ => Self::Other,
        }
    }
}

/// Audio channel layout, when the name states one.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Channels {
    Stereo,
    Surround51,
    Surround71,
}

impl Channels {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stereo => "2.0",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
        }
    }
    /// 5.1 or more.
    pub fn is_surround(self) -> bool {
        self != Self::Stereo
    }
}

/// Display, filter and suggestion facts of one release.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ReleaseFacts {
    /// The first line of the name, without indexer annotations (👤 💾 🌐 ⚙).
    pub name: String,
    /// Group, resolution, source, codec, HDR flags and audio format.
    pub traits: ReleaseTraits,
    pub atmos: bool,
    pub channels: Option<Channels>,
    /// Uppercase language codes named by flags or words (`EN`, `IT`, …).
    pub languages: Vec<String>,
    /// The tracker an indexer names after 🌐.
    pub tracker: Option<String>,
    /// A cam, telesync or telecine copy.
    pub cam: bool,
    /// A season (or complete-series) pack: a season marker and no episode marker.
    pub pack: bool,
    /// The indexer's file holds several episodes (`S04E23-E24`); read from the
    /// file name only, since that is the file that plays.
    pub episodes: Option<EpisodeSpan>,
}

impl ReleaseFacts {
    /// `quality_hint` is the indexer's structured quality (used only when the
    /// names state no resolution); `file_name` fills traits the release lacks.
    pub fn parse(name: &str, quality_hint: Option<&str>, file_name: Option<&str>) -> Self {
        let mut traits = ReleaseTraits::parse(name, file_name);
        if traits.resolution.is_none() {
            traits.resolution =
                quality_hint.and_then(|hint| ReleaseTraits::parse(hint, None).resolution);
        }
        let first = first_line(name);
        let lower = strip_video_extension(&first).to_lowercase();
        let tokens = tokens(&lower);
        let has = |word: &str| tokens.contains(&word);
        let atmos = has("atmos");
        let channels = channels_of(&lower, traits.audio.is_some() || atmos);
        Self {
            name: first,
            atmos,
            channels,
            languages: languages_in(name),
            tracker: tracker_of(name),
            cam: CAM_WORDS.iter().any(|w| has(w)),
            pack: is_pack(&tokens),
            episodes: file_name.and_then(combined_episodes),
            traits,
        }
    }

    pub fn of(candidate: &SourceCandidate) -> Self {
        Self::parse(
            &candidate.name,
            candidate.quality.as_deref(),
            candidate.torrent.filename.as_deref(),
        )
    }

    pub fn tier(&self) -> Tier {
        Tier::of(self.traits.resolution)
    }

    /// `4K`, `1080p`, … for the quality plate.
    pub fn resolution_label(&self) -> Option<&'static str> {
        self.traits.resolution.map(|r| match r {
            Resolution::P2160 => "4K",
            other => other.label(),
        })
    }

    /// The strongest dynamic-range flag, short: `DV`, `HDR10+`, `HDR`, `HLG`.
    pub fn range_label(&self) -> Option<&'static str> {
        let hdr = self.traits.hdr;
        if hdr.dolby_vision {
            Some("DV")
        } else if hdr.hdr10_plus {
            Some("HDR10+")
        } else if hdr.hdr10 {
            Some("HDR")
        } else if hdr.hlg {
            Some("HLG")
        } else {
            None
        }
    }

    /// Every dynamic-range flag, long: `Dolby Vision`, `HDR10+`, `HDR`, `HLG`.
    pub fn range_names(&self) -> Vec<&'static str> {
        let hdr = self.traits.hdr;
        [
            (hdr.dolby_vision, "Dolby Vision"),
            (hdr.hdr10_plus, "HDR10+"),
            (hdr.hdr10, "HDR"),
            (hdr.hlg, "HLG"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect()
    }

    /// `Remux`, `Blu-ray`, `WEB-DL`, …; `Cam` for cam copies.
    pub fn source_label(&self) -> Option<&'static str> {
        if self.cam {
            return Some("Cam");
        }
        self.traits.source.map(|s| match s {
            Source::Remux => "Remux",
            Source::BluRay => "Blu-ray",
            Source::WebDl => "WEB-DL",
            Source::WebRip => "WEBRip",
            Source::Hdtv => "HDTV",
            Source::Dvd => "DVD",
        })
    }

    pub fn codec_label(&self) -> Option<&'static str> {
        self.traits.codec.map(|c| match c {
            Codec::H265 => "HEVC",
            Codec::H264 => "AVC",
            Codec::Av1 => "AV1",
            Codec::Vp9 => "VP9",
            Codec::Xvid => "XviD",
        })
    }

    /// Compact audio: `Atmos 5.1`, `DTS-HD 7.1`, `AAC 2.0`, `5.1`.
    pub fn audio_label(&self) -> Option<String> {
        let format = if self.atmos {
            Some("Atmos")
        } else {
            self.traits.audio.map(short_audio)
        };
        match (format, self.channels) {
            (Some(f), Some(c)) => Some(format!("{f} {}", c.label())),
            (Some(f), None) => Some(f.to_owned()),
            (None, Some(c)) => Some(c.label().to_owned()),
            (None, None) => None,
        }
    }

    /// Long audio: `Dolby Digital Plus · Atmos · 5.1`.
    pub fn audio_name(&self) -> Option<String> {
        let parts: Vec<&str> = self
            .traits
            .audio
            .map(long_audio)
            .into_iter()
            .chain(self.atmos.then_some("Atmos"))
            .chain(self.channels.map(Channels::label))
            .collect();
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }

    /// The release group as written in the name (matching lowercases it); a
    /// group read from the file name stays lowercase.
    pub fn group_label(&self) -> Option<String> {
        let group = self.traits.group.as_deref()?;
        let lower = self.name.to_lowercase();
        Some(match lower.rfind(group) {
            Some(at) if lower.len() == self.name.len() => {
                self.name[at..at + group.len()].to_owned()
            }
            _ => group.to_owned(),
        })
    }

    /// The name filter: a case-insensitive substring of the raw name, or of a
    /// normalized label (`hevc` finds `x265`, `it` finds 🇮🇹).
    pub fn matches_text(&self, raw_name: &str, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() || raw_name.to_lowercase().contains(&query) {
            return true;
        }
        let labels = [
            self.codec_label().map(str::to_owned),
            self.audio_label(),
            self.audio_name(),
            self.source_label().map(str::to_owned),
            self.range_label().map(str::to_owned),
        ];
        labels
            .into_iter()
            .flatten()
            .chain(self.range_names().into_iter().map(str::to_owned))
            .chain(self.languages.iter().cloned())
            .any(|label| label.to_lowercase().contains(&query))
    }
}

/// Language codes named by flags (🇬🇧 → `EN`) or words (`ITA`, `English`).
pub fn languages_in(name: &str) -> Vec<String> {
    let mut languages = Vec::new();
    // Regional indicators are converted to ISO country codes, then mapped to
    // language codes where the country/language spellings differ.
    let mut regional = None;
    for ch in name.chars() {
        if ('\u{1f1e6}'..='\u{1f1ff}').contains(&ch) {
            let letter = (b'A' + (ch as u32 - 0x1f1e6) as u8) as char;
            if let Some(first) = regional.take() {
                let code = format!("{first}{letter}");
                let code = match code.as_str() {
                    "GB" | "US" => "EN",
                    "JP" => "JA",
                    "CN" => "ZH",
                    "KR" => "KO",
                    "BR" => "PT",
                    other => other,
                }
                .to_owned();
                if !languages.contains(&code) {
                    languages.push(code);
                }
            } else {
                regional = Some(letter);
            }
        } else {
            regional = None;
        }
    }
    let lower = name.to_lowercase();
    let words = tokens(&lower);
    for (code, names) in [
        ("EN", &["english", "eng"][..]),
        ("IT", &["italian", "ita"]),
        ("ES", &["spanish", "spa"]),
        ("FR", &["french", "fra", "fre"]),
        ("DE", &["german", "deu", "ger"]),
        ("PT", &["portuguese", "por"]),
        ("JA", &["japanese", "jpn"]),
        ("ZH", &["chinese", "zho"]),
        ("KO", &["korean", "kor"]),
        ("RU", &["russian", "rus"]),
        ("HI", &["hindi", "hin"]),
    ] {
        if names.iter().any(|n| words.contains(n)) && !languages.iter().any(|s| s == code) {
            languages.push(code.to_owned());
        }
    }
    languages
}

const CAM_WORDS: [&str; 10] = [
    "cam", "camrip", "hdcam", "ts", "hdts", "tsrip", "telesync", "tc", "hdtc", "telecine",
];

fn first_line(name: &str) -> String {
    name.lines()
        .next()
        .unwrap_or(name)
        .split(['👤', '💾', '🌐', '⚙'])
        .next()
        .unwrap_or(name)
        .trim()
        .to_owned()
}

fn strip_video_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext))
            if ["mkv", "mp4", "avi", "m4v", "mov", "webm", "ts", "wmv"]
                .contains(&ext.to_ascii_lowercase().as_str()) =>
        {
            stem
        }
        _ => name,
    }
}

fn tokens(lower: &str) -> Vec<&str> {
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect()
}

fn tracker_of(name: &str) -> Option<String> {
    name.lines()
        .find_map(|line| line.split_once('🌐').map(|(_, s)| s.trim().to_owned()))
        .filter(|s| !s.is_empty())
}

/// A channel layout written as `5.1`, `DDP5.1`, `AAC2.0` or `6CH`, not inside
/// a longer number. `2.0` counts only beside a known audio format, since
/// titles and versions use it too.
fn channels_of(lower: &str, has_audio: bool) -> Option<Channels> {
    let standalone = |pattern: &str| {
        lower.match_indices(pattern).any(|(at, _)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + pattern.len()..].chars().next();
            !before.is_some_and(|c| c.is_ascii_digit())
                && !after.is_some_and(|c| c.is_ascii_digit())
        })
    };
    let words = tokens(lower);
    if standalone("7.1") || words.contains(&"8ch") {
        Some(Channels::Surround71)
    } else if standalone("5.1") || words.contains(&"6ch") {
        Some(Channels::Surround51)
    } else if has_audio && (standalone("2.0") || words.contains(&"2ch")) {
        Some(Channels::Stereo)
    } else {
        None
    }
}

fn is_episode_marker(token: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(rest) = token.strip_prefix('s')
        && let Some((season, episode)) = rest.split_once('e')
    {
        let episode = episode.split('e').next().unwrap_or("");
        return digits(season) && season.len() <= 3 && digits(episode);
    }
    // `1x05`; widths such as `1920x1080` have a longer season side.
    token
        .split_once('x')
        .is_some_and(|(s, e)| digits(s) && s.len() <= 2 && digits(e) && (2..=3).contains(&e.len()))
}

fn is_pack(tokens: &[&str]) -> bool {
    if tokens.iter().any(|t| is_episode_marker(t)) {
        return false;
    }
    let season_number = |t: &str| {
        t.strip_prefix('s')
            .is_some_and(|n| !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()))
    };
    tokens.iter().enumerate().any(|(i, t)| {
        season_number(t)
            || *t == "complete"
            || (matches!(*t, "season" | "seasons")
                && tokens
                    .get(i + 1)
                    .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())))
    })
}

fn short_audio(format: AudioFormat) -> &'static str {
    match format {
        AudioFormat::Aac => "AAC",
        AudioFormat::Dd => "DD",
        AudioFormat::Ddp => "DDP",
        AudioFormat::Dts => "DTS",
        AudioFormat::DtsHd => "DTS-HD",
        AudioFormat::TrueHd => "TrueHD",
        AudioFormat::Flac => "FLAC",
        AudioFormat::Opus => "Opus",
    }
}

fn long_audio(format: AudioFormat) -> &'static str {
    match format {
        AudioFormat::Aac => "AAC",
        AudioFormat::Dd => "Dolby Digital",
        AudioFormat::Ddp => "Dolby Digital Plus",
        AudioFormat::Dts => "DTS",
        AudioFormat::DtsHd => "DTS-HD",
        AudioFormat::TrueHd => "Dolby TrueHD",
        AudioFormat::Flac => "FLAC",
        AudioFormat::Opus => "Opus",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str) -> ReleaseFacts {
        ReleaseFacts::parse(name, None, None)
    }

    #[test]
    fn scene_release_reads_every_fact() {
        let f = p(
            "North.Harbor.S02E02.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-NTb\n👤 412 💾 7.9 GB 🌐 TorrentGalaxy",
        );
        assert_eq!(
            f.name,
            "North.Harbor.S02E02.2160p.ATVP.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-NTb"
        );
        assert_eq!(f.tier(), Tier::Uhd);
        assert_eq!(f.resolution_label(), Some("4K"));
        assert_eq!(f.range_label(), Some("DV"));
        assert_eq!(f.range_names(), ["Dolby Vision", "HDR"]);
        assert_eq!(f.source_label(), Some("WEB-DL"));
        assert_eq!(f.codec_label(), Some("HEVC"));
        assert_eq!(f.audio_label().as_deref(), Some("Atmos 5.1"));
        assert_eq!(
            f.audio_name().as_deref(),
            Some("Dolby Digital Plus \u{b7} Atmos \u{b7} 5.1")
        );
        assert_eq!(f.group_label().as_deref(), Some("NTb"));
        assert_eq!(f.tracker.as_deref(), Some("TorrentGalaxy"));
        assert!(!f.cam && !f.pack);
    }

    #[test]
    fn unknown_facts_stay_unknown() {
        let f = p("North Harbor");
        assert_eq!(f.tier(), Tier::Other);
        assert_eq!(f.resolution_label(), None);
        assert_eq!(f.range_label(), None);
        assert!(f.range_names().is_empty());
        assert_eq!(f.source_label(), None);
        assert_eq!(f.codec_label(), None);
        assert_eq!(f.audio_label(), None);
        assert_eq!(f.audio_name(), None);
        assert!(f.languages.is_empty() && f.tracker.is_none() && !f.cam && !f.pack);
        // No substring guesses.
        let f = p("Frenchman.Englishman.Camera.Tsunami.2026");
        assert!(f.languages.is_empty() && !f.cam);
        assert_eq!(p("").name, "");
    }

    #[test]
    fn quality_hint_fills_only_a_missing_resolution() {
        assert_eq!(
            ReleaseFacts::parse("Movie", Some("2160p"), None).tier(),
            Tier::Uhd
        );
        assert_eq!(
            ReleaseFacts::parse("Movie 720p", Some("2160p"), None).tier(),
            Tier::Sd
        );
        assert_eq!(
            ReleaseFacts::parse("Movie", Some("4k"), None).tier(),
            Tier::Uhd
        );
        assert_eq!(
            ReleaseFacts::parse("Movie", Some("junk"), None).tier(),
            Tier::Other
        );
        assert_eq!(p("Movie 1440p").tier(), Tier::Hd);
        assert_eq!(p("Movie 480p").tier(), Tier::Other);
    }

    #[test]
    fn file_name_fills_missing_traits() {
        let f = ReleaseFacts::parse(
            "North Harbor Season 2",
            None,
            Some("NH.S02E02.1080p.WEB.x264-GRP.mkv"),
        );
        assert_eq!(f.tier(), Tier::Hd);
        assert_eq!(f.codec_label(), Some("AVC"));
        assert!(f.pack, "the release is the pack, the file is one episode");
    }

    #[test]
    fn channels_need_a_standalone_layout() {
        assert_eq!(p("a.DDP5.1").channels, Some(Channels::Surround51));
        assert_eq!(p("a.TrueHD.7.1").channels, Some(Channels::Surround71));
        assert_eq!(p("a AAC2.0").channels, Some(Channels::Stereo));
        assert_eq!(p("a 6CH").channels, Some(Channels::Surround51));
        assert_eq!(p("a 5.1").audio_label().as_deref(), Some("5.1"));
        // Not inside longer numbers, and 2.0 needs an audio format.
        assert_eq!(p("a v15.12").channels, None);
        assert_eq!(p("Tron 2.0 1080p").channels, None);
        assert_eq!(
            p("a DTS-HD MA 7.1").audio_label().as_deref(),
            Some("DTS-HD 7.1")
        );
        assert_eq!(p("a.AAC").audio_label().as_deref(), Some("AAC"));
    }

    #[test]
    fn cam_copies_are_flagged() {
        for name in [
            "Film 2026 HDCAM x264",
            "Film.2026.TS.XviD",
            "Film 2026 TELESYNC",
            "Film.CAMRip",
        ] {
            let f = p(name);
            assert!(f.cam, "{name}");
            assert_eq!(f.source_label(), Some("Cam"), "{name}");
        }
        // A `.ts` file extension is not a telesync.
        assert!(!ReleaseFacts::parse("Film", None, Some("Film.2026.1080p.ts")).cam);
        assert!(!p("Film.2026.1080p.ts").cam);
    }

    #[test]
    fn combined_episodes_come_from_the_file_name_only() {
        let f = ReleaseFacts::parse(
            "Seinfeld (1989) Season 1-9 S01-09 (1080p PLAY WEBRIP x265 HEVC 10bit AAC 2.0 EDGE2020)",
            None,
            Some("Seinfeld - S04E23-E24 - The Pilot (1080p x265 EDGE2020).mkv"),
        );
        assert_eq!(
            f.episodes.map(|e| (e.season, e.first, e.last)),
            Some((4, 23, 24))
        );
        assert_eq!(p("Seinfeld.S04E23E24.The.Pilot.1080p").episodes, None);
        let single = ReleaseFacts::parse("Show", None, Some("Show.S01E02.mkv"));
        assert_eq!(single.episodes, None);
    }

    #[test]
    fn packs_have_a_season_and_no_episode() {
        for name in [
            "North.Harbor.S02.2160p.WEB-DL",
            "North Harbor Season 2 1080p",
            "North.Harbor.S01-S03.1080p",
            "North Harbor Complete Series",
        ] {
            assert!(p(name).pack, "{name}");
        }
        for name in [
            "North.Harbor.S02E02.1080p",
            "North.Harbor.2x02.720p",
            "North.Harbor.S02E01E02.1080p",
            "Movie.2024.1920x1080",
            "Movie.2024.1080p",
        ] {
            assert!(!p(name).pack, "{name}");
        }
    }

    #[test]
    fn languages_from_flags_and_words_only() {
        let f = p("Film.1080p.H.265.DDP5.1.Atmos 🇬🇧 🇮🇹 English\n🌐 TorrentGalaxy");
        assert_eq!(f.languages, ["EN", "IT"]);
        assert_eq!(p("Movie.AV1.Japanese 🇯🇵").languages, ["JA"]);
        assert_eq!(
            p("NH.S02E02.1080p.WEBRip.x265.AAC5.1.ITA.ENG-Pahe").languages,
            ["EN", "IT"]
        );
    }

    #[test]
    fn text_filter_matches_names_and_normalized_labels() {
        let raw = "Movie.x265 🇮🇹";
        let f = p(raw);
        assert!(f.matches_text(raw, "hevc"));
        assert!(f.matches_text(raw, "IT"));
        assert!(!f.matches_text(raw, "EN"));
        assert!(f.matches_text(raw, "  "));
        let raw = "Film.2160p.WEB.DV.H.265";
        assert!(p(raw).matches_text(raw, "dolby vision"));
        assert!(!p(raw).matches_text(raw, "atmos"));
    }

    #[test]
    fn parsing_is_deterministic() {
        let name = "Show.S01E05.1080p.WEB-DL.DDP5.1.H.264-GRP 🇫🇷";
        assert_eq!(p(name), p(name));
    }
}
