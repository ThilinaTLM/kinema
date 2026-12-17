//! Stream list policy: seeder health, bitrate, facet filters, sort orders and
//! the suggested stream. Pure; the Streams page supplies parsed
//! [`ReleaseFacts`], indexer hints and account presence.
//!
//! A filter never matches an unknown fact: with a codec facet on, a release
//! whose name states no codec is hidden, and with a size cap on, a release of
//! unknown size is hidden. Nothing is guessed to keep a row visible.

use std::{fmt, marker::PhantomData};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::episode_continuity::Source;
use crate::release::{ReleaseFacts, Tier};

/// Seeders from which a release counts as healthy.
pub const HEALTHY_SEEDERS: u32 = 50;
/// Seeders from which a release counts as fair (and may be suggested without
/// account presence ranking it first).
pub const FAIR_SEEDERS: u32 = 10;
/// Seeders for the fourth bar of the health meter.
pub const STRONG_SEEDERS: u32 = 200;
/// Bitrates above this are treated as a wrong runtime or an unmarked pack.
pub const MAX_PLAUSIBLE_MBPS: f64 = 160.;

/// Seeder health; a word for every state so color is never the only signal.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Health {
    /// The indexer gave no count.
    Unknown,
    Dead,
    Few,
    Fair,
    Healthy,
}

impl Health {
    pub fn of(seeders: Option<u32>) -> Self {
        match seeders {
            None => Self::Unknown,
            Some(0) => Self::Dead,
            Some(n) if n < FAIR_SEEDERS => Self::Few,
            Some(n) if n < HEALTHY_SEEDERS => Self::Fair,
            Some(_) => Self::Healthy,
        }
    }
    /// Lit bars of the four-bar meter.
    pub fn bars(seeders: Option<u32>) -> u8 {
        match Self::of(seeders) {
            Self::Unknown | Self::Dead => 0,
            Self::Few => 1,
            Self::Fair => 2,
            Self::Healthy if seeders.unwrap_or(0) >= STRONG_SEEDERS => 4,
            Self::Healthy => 3,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Seeders unknown",
            Self::Dead => "No seeders",
            Self::Few => "Few seeders",
            Self::Fair => "Fair",
            Self::Healthy => "Healthy",
        }
    }
}

/// Approximate video bitrate in Mb/s from the size and the runtime. `None` for
/// packs (the size covers many episodes), an unknown size or runtime, and
/// implausible results.
pub fn bitrate_mbps(size: Option<u64>, runtime_minutes: Option<u32>, pack: bool) -> Option<f64> {
    if pack {
        return None;
    }
    let (size, minutes) = (size?, runtime_minutes?);
    if size == 0 || minutes == 0 {
        return None;
    }
    let mbps = size as f64 * 8. / (f64::from(minutes) * 60.) / 1e6;
    (mbps <= MAX_PLAUSIBLE_MBPS).then_some(mbps)
}

/// Whether a release is in a connected debrid account (presence only, never
/// readiness).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Presence {
    /// At least one account holds it.
    In,
    /// Every account answered and none holds it.
    NotIn,
    /// No account answered yet, or one failed, and none holds it.
    Unknown,
}

/// One option of a multi-select facet.
pub trait Facet: Copy + Eq + fmt::Debug + 'static {
    /// Every option, in display order.
    const ALL: &'static [Self];
    /// Settings key.
    fn key(self) -> &'static str;
    fn label(self) -> &'static str;
    fn matches(self, facts: &ReleaseFacts) -> bool;
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RangeFacet {
    DolbyVision,
    /// HDR10, HDR10+ or HLG.
    Hdr,
}
impl Facet for RangeFacet {
    const ALL: &'static [Self] = &[Self::DolbyVision, Self::Hdr];
    fn key(self) -> &'static str {
        match self {
            Self::DolbyVision => "dolby-vision",
            Self::Hdr => "hdr",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::DolbyVision => "Dolby Vision",
            Self::Hdr => "HDR10 / HDR10+",
        }
    }
    fn matches(self, facts: &ReleaseFacts) -> bool {
        let hdr = facts.traits.hdr;
        match self {
            Self::DolbyVision => hdr.dolby_vision,
            Self::Hdr => hdr.hdr10 || hdr.hdr10_plus || hdr.hlg,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CodecFacet {
    Hevc,
    Avc,
    Av1,
}
impl Facet for CodecFacet {
    const ALL: &'static [Self] = &[Self::Hevc, Self::Avc, Self::Av1];
    fn key(self) -> &'static str {
        match self {
            Self::Hevc => "hevc",
            Self::Avc => "avc",
            Self::Av1 => "av1",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Hevc => "HEVC",
            Self::Avc => "AVC",
            Self::Av1 => "AV1",
        }
    }
    fn matches(self, facts: &ReleaseFacts) -> bool {
        use crate::episode_continuity::Codec;
        facts.traits.codec
            == Some(match self {
                Self::Hevc => Codec::H265,
                Self::Avc => Codec::H264,
                Self::Av1 => Codec::Av1,
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum AudioFacet {
    Atmos,
    /// A stated 5.1 or 7.1 layout.
    Surround,
}
impl Facet for AudioFacet {
    const ALL: &'static [Self] = &[Self::Atmos, Self::Surround];
    fn key(self) -> &'static str {
        match self {
            Self::Atmos => "atmos",
            Self::Surround => "surround",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Atmos => "Atmos",
            Self::Surround => "5.1 or more",
        }
    }
    fn matches(self, facts: &ReleaseFacts) -> bool {
        match self {
            Self::Atmos => facts.atmos,
            Self::Surround => facts.channels.is_some_and(|c| c.is_surround()),
        }
    }
}

/// A set of facet options. Empty means "any". Settings store it as a list of
/// keys; loading accepts any case and collapses duplicates, and rejects an
/// unknown key.
pub struct FacetSet<T> {
    bits: u8,
    _facet: PhantomData<T>,
}
impl<T> Clone for FacetSet<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for FacetSet<T> {}
impl<T> Default for FacetSet<T> {
    fn default() -> Self {
        Self {
            bits: 0,
            _facet: PhantomData,
        }
    }
}
impl<T> PartialEq for FacetSet<T> {
    fn eq(&self, other: &Self) -> bool {
        self.bits == other.bits
    }
}
impl<T> Eq for FacetSet<T> {}
impl<T: Facet> fmt::Debug for FacetSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}
impl<T: Facet> FacetSet<T> {
    fn bit(facet: T) -> u8 {
        let position = T::ALL.iter().position(|f| *f == facet).unwrap_or(0);
        1 << position
    }
    pub fn contains(self, facet: T) -> bool {
        self.bits & Self::bit(facet) != 0
    }
    pub fn toggled(self, facet: T) -> Self {
        Self {
            bits: self.bits ^ Self::bit(facet),
            _facet: PhantomData,
        }
    }
    pub fn with(self, facet: T) -> Self {
        Self {
            bits: self.bits | Self::bit(facet),
            _facet: PhantomData,
        }
    }
    pub fn is_empty(self) -> bool {
        self.bits == 0
    }
    pub fn iter(self) -> impl Iterator<Item = T> {
        T::ALL.iter().copied().filter(move |f| self.contains(*f))
    }
    /// Any selected option matches; an empty set matches everything.
    pub fn matches(self, facts: &ReleaseFacts) -> bool {
        self.is_empty() || self.iter().any(|f| f.matches(facts))
    }
    /// Parses settings keys case-insensitively.
    pub fn from_keys<'a>(keys: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        let mut set = Self::default();
        for key in keys {
            let key = key.trim().to_ascii_lowercase();
            let facet = T::ALL
                .iter()
                .copied()
                .find(|f| f.key() == key)
                .ok_or_else(|| format!("unknown option {key:?}"))?;
            set = set.with(facet);
        }
        Ok(set)
    }
}
impl<T: Facet> Serialize for FacetSet<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter().map(Facet::key))
    }
}
impl<'de, T: Facet> Deserialize<'de> for FacetSet<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let keys = Vec::<String>::deserialize(deserializer)?;
        Self::from_keys(keys.iter().map(String::as_str)).map_err(de::Error::custom)
    }
}

/// Largest size shown; a release of unknown size never fits a cap.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum SizeCap {
    #[default]
    #[serde(rename = "any")]
    Any,
    #[serde(rename = "2gib")]
    Gib2,
    #[serde(rename = "5gib")]
    Gib5,
    #[serde(rename = "15gib")]
    Gib15,
}
impl SizeCap {
    pub const ALL: [Self; 4] = [Self::Any, Self::Gib2, Self::Gib5, Self::Gib15];
    pub fn bytes(self) -> Option<u64> {
        const GIB: u64 = 1 << 30;
        match self {
            Self::Any => None,
            Self::Gib2 => Some(2 * GIB),
            Self::Gib5 => Some(5 * GIB),
            Self::Gib15 => Some(15 * GIB),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any size",
            Self::Gib2 => "Up to 2 GiB",
            Self::Gib5 => "Up to 5 GiB",
            Self::Gib15 => "Up to 15 GiB",
        }
    }
    pub fn fits(self, size: Option<u64>) -> bool {
        self.bytes()
            .is_none_or(|cap| size.is_some_and(|size| size <= cap))
    }
}

/// One stream as the policy sees it.
#[derive(Clone, Copy, Debug)]
pub struct StreamRow<'a> {
    pub facts: &'a ReleaseFacts,
    /// The indexer's full release text (searched by the name filter).
    pub raw_name: &'a str,
    pub size: Option<u64>,
    pub seeders: Option<u32>,
    pub presence: Presence,
}

/// Every active filter of the list. Facet groups combine with AND, options
/// inside a group with OR.
#[derive(Clone, Copy, Debug, Default)]
pub struct StreamFilter<'a> {
    /// `None` shows every tier.
    pub tier: Option<Tier>,
    /// Only releases known to be in an account. Callers leave it off when no
    /// account is connected.
    pub account_only: bool,
    pub ranges: FacetSet<RangeFacet>,
    pub codecs: FacetSet<CodecFacet>,
    pub audio: FacetSet<AudioFacet>,
    pub size_cap: SizeCap,
    /// Hide season packs, but only when the list also has an episode release
    /// (see [`episode_release_exists`]).
    pub hide_packs: bool,
    /// Uppercase codes; a release matches when its name states one of them.
    pub languages: &'a [String],
    pub text: &'a str,
}

impl StreamFilter<'_> {
    /// `episode_exists`: whether the loaded list has a non-pack release.
    pub fn matches(&self, row: &StreamRow<'_>, episode_exists: bool) -> bool {
        let facts = row.facts;
        self.tier.is_none_or(|tier| facts.tier() == tier)
            && (!self.account_only || row.presence == Presence::In)
            && self.ranges.matches(facts)
            && self.codecs.matches(facts)
            && self.audio.matches(facts)
            && self.size_cap.fits(row.size)
            && !(self.hide_packs && episode_exists && facts.pack)
            && (self.languages.is_empty()
                || facts.languages.iter().any(|l| self.languages.contains(l)))
            && facts.matches_text(row.raw_name, self.text)
    }
}

/// Whether any release is not a pack (so hiding packs leaves something).
pub fn episode_release_exists(rows: &[StreamRow<'_>]) -> bool {
    rows.iter().any(|row| !row.facts.pack)
}

/// Languages stated by at least one release, in first-seen order.
pub fn languages_present(rows: &[StreamRow<'_>]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        for language in &row.facts.languages {
            if !out.contains(language) {
                out.push(language.clone());
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum SortOrder {
    #[default]
    Suggested,
    Quality,
    Seeders,
    Largest,
    Smallest,
}

fn source_rank(facts: &ReleaseFacts) -> u8 {
    if facts.cam {
        return 0;
    }
    match facts.traits.source {
        Some(Source::Remux) => 7,
        Some(Source::BluRay) => 6,
        Some(Source::WebDl) => 5,
        Some(Source::WebRip) => 4,
        Some(Source::Hdtv) => 3,
        Some(Source::Dvd) => 2,
        None => 1,
    }
}

fn range_rank(facts: &ReleaseFacts) -> u8 {
    let hdr = facts.traits.hdr;
    if hdr.dolby_vision {
        4
    } else if hdr.hdr10_plus {
        3
    } else if hdr.hdr10 {
        2
    } else {
        u8::from(hdr.hlg)
    }
}

/// Whether a row may be suggested: never a cam copy, never a pack when an
/// episode release exists, and only with seeders or account presence.
pub fn suggestible(row: &StreamRow<'_>, episode_exists: bool) -> bool {
    !row.facts.cam
        && !(row.facts.pack && episode_exists)
        && (row.presence == Presence::In || row.seeders.unwrap_or(0) > 0)
}

type SuggestKey = (bool, bool, bool, Tier, u8, u8, u32);

fn suggest_key(row: &StreamRow<'_>, episode_exists: bool) -> SuggestKey {
    (
        suggestible(row, episode_exists),
        row.presence == Presence::In,
        row.seeders.unwrap_or(0) >= FAIR_SEEDERS,
        row.facts.tier(),
        source_rank(row.facts),
        range_rank(row.facts),
        row.seeders.unwrap_or(0),
    )
}

/// Orders `indices` (positions in `rows`) for `order`. Stable: equal rows keep
/// their indexer order. Unknown sizes and seeders sort last.
pub fn sort(rows: &[StreamRow<'_>], indices: &mut [usize], order: SortOrder) {
    let episode_exists = episode_release_exists(rows);
    let row = |i: &usize| &rows[*i];
    match order {
        SortOrder::Suggested => {
            indices.sort_by_key(|i| std::cmp::Reverse(suggest_key(row(i), episode_exists)))
        }
        SortOrder::Quality => indices.sort_by_key(|i| {
            let r = row(i);
            std::cmp::Reverse((
                r.facts.tier(),
                range_rank(r.facts),
                source_rank(r.facts),
                r.seeders.unwrap_or(0),
            ))
        }),
        SortOrder::Seeders => {
            indices.sort_by_key(|i| (row(i).seeders.is_none(), std::cmp::Reverse(row(i).seeders)))
        }
        SortOrder::Largest => {
            indices.sort_by_key(|i| (row(i).size.is_none(), std::cmp::Reverse(row(i).size)))
        }
        SortOrder::Smallest => indices.sort_by_key(|i| (row(i).size.is_none(), row(i).size)),
    }
}

/// Why a stream was suggested, for the reason line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Suggestion {
    pub index: usize,
    pub in_account: bool,
    /// At least [`HEALTHY_SEEDERS`].
    pub healthy: bool,
}

/// The suggested stream among `visible` (positions in `rows`), if any row may
/// be suggested. `rows` is the whole loaded list (it decides whether an
/// episode release exists).
pub fn suggest(rows: &[StreamRow<'_>], visible: &[usize]) -> Option<Suggestion> {
    let episode_exists = episode_release_exists(rows);
    let mut best: Option<(SuggestKey, usize)> = None;
    for &index in visible {
        let row = &rows[index];
        if !suggestible(row, episode_exists) {
            continue;
        }
        let key = suggest_key(row, episode_exists);
        if best.is_none_or(|(best_key, _)| key > best_key) {
            best = Some((key, index));
        }
    }
    best.map(|(_, index)| Suggestion {
        index,
        in_account: rows[index].presence == Presence::In,
        healthy: Health::of(rows[index].seeders) == Health::Healthy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        facts: Vec<ReleaseFacts>,
        names: Vec<&'static str>,
        sizes: Vec<Option<u64>>,
        seeders: Vec<Option<u32>>,
        presence: Vec<Presence>,
    }
    impl Fixture {
        fn new(rows: &[(&'static str, Option<u64>, Option<u32>, Presence)]) -> Self {
            Self {
                facts: rows
                    .iter()
                    .map(|r| ReleaseFacts::parse(r.0, None, None))
                    .collect(),
                names: rows.iter().map(|r| r.0).collect(),
                sizes: rows.iter().map(|r| r.1).collect(),
                seeders: rows.iter().map(|r| r.2).collect(),
                presence: rows.iter().map(|r| r.3).collect(),
            }
        }
        fn rows(&self) -> Vec<StreamRow<'_>> {
            (0..self.facts.len())
                .map(|i| StreamRow {
                    facts: &self.facts[i],
                    raw_name: self.names[i],
                    size: self.sizes[i],
                    seeders: self.seeders[i],
                    presence: self.presence[i],
                })
                .collect()
        }
    }
    const GIB: u64 = 1 << 30;
    use Presence::{In, NotIn, Unknown};

    fn harbor() -> Fixture {
        Fixture::new(&[
            (
                "NH.S02E02.1080p.WEB-DL.DDP5.1.Atmos.H.264-NTb",
                Some(4 * GIB),
                Some(1284),
                NotIn,
            ),
            (
                "NH.S02E02.2160p.WEB-DL.DDP5.1.Atmos.DV.HDR.H.265-NTb",
                Some(8 * GIB),
                Some(412),
                In,
            ),
            (
                "NH.S02.2160p.WEB-DL.DV.H.265-FLUX",
                Some(64 * GIB),
                Some(96),
                In,
            ),
            ("NH S02E02 HDCAM x264", Some(GIB), Some(900), NotIn),
            (
                "NH.S02E02.2160p.WEB-DL.HDR10+.H.265-GGEZ",
                None,
                Some(3),
                NotIn,
            ),
            (
                "NH.S02E02.720p.WEB.x265-MiNX ITA",
                Some(GIB / 2),
                None,
                Unknown,
            ),
        ])
    }

    #[test]
    fn health_words_and_bars() {
        assert_eq!(Health::of(None), Health::Unknown);
        assert_eq!(Health::of(Some(0)), Health::Dead);
        assert_eq!(Health::of(Some(9)), Health::Few);
        assert_eq!(Health::of(Some(10)), Health::Fair);
        assert_eq!(Health::of(Some(50)), Health::Healthy);
        assert_eq!(
            [None, Some(0), Some(3), Some(20), Some(60), Some(200)].map(Health::bars),
            [0, 0, 1, 2, 3, 4]
        );
        assert_eq!(Health::Unknown.label(), "Seeders unknown");
    }

    #[test]
    fn bitrate_only_when_both_facts_are_known_and_plausible() {
        let size = Some(7_900_000_000);
        let mbps = bitrate_mbps(size, Some(52), false).unwrap_or_default();
        assert!((mbps - 20.256).abs() < 0.01, "{mbps}");
        assert_eq!(bitrate_mbps(size, Some(52), true), None);
        assert_eq!(bitrate_mbps(None, Some(52), false), None);
        assert_eq!(bitrate_mbps(size, None, false), None);
        assert_eq!(bitrate_mbps(size, Some(0), false), None);
        assert_eq!(bitrate_mbps(Some(0), Some(52), false), None);
        assert_eq!(bitrate_mbps(Some(80 * GIB), Some(52), false), None);
    }

    #[test]
    fn facets_never_match_unknown_facts() {
        let fx = harbor();
        let rows = fx.rows();
        let shown = |filter: StreamFilter<'_>| -> Vec<usize> {
            (0..rows.len())
                .filter(|i| filter.matches(&rows[*i], true))
                .collect()
        };
        let base = StreamFilter::default();
        assert_eq!(shown(base).len(), rows.len());
        assert_eq!(
            shown(StreamFilter {
                codecs: FacetSet::default().with(CodecFacet::Avc),
                ..base
            }),
            [0, 3]
        );
        assert_eq!(
            shown(StreamFilter {
                ranges: FacetSet::default().with(RangeFacet::DolbyVision),
                ..base
            }),
            [1, 2]
        );
        assert_eq!(
            shown(StreamFilter {
                ranges: FacetSet::default().with(RangeFacet::Hdr),
                ..base
            }),
            [1, 4]
        );
        assert_eq!(
            shown(StreamFilter {
                audio: FacetSet::default().with(AudioFacet::Atmos),
                ..base
            }),
            [0, 1]
        );
        // Unknown size never fits a cap.
        assert_eq!(
            shown(StreamFilter {
                size_cap: SizeCap::Gib5,
                ..base
            }),
            [0, 3, 5]
        );
        // Unknown presence is not "in the account".
        assert_eq!(
            shown(StreamFilter {
                account_only: true,
                ..base
            }),
            [1, 2]
        );
        assert_eq!(
            shown(StreamFilter {
                tier: Some(Tier::Uhd),
                ..base
            }),
            [1, 2, 4]
        );
        assert_eq!(
            shown(StreamFilter {
                hide_packs: true,
                ..base
            }),
            [0, 1, 3, 4, 5]
        );
        let it = ["IT".to_owned()];
        assert_eq!(
            shown(StreamFilter {
                languages: &it,
                ..base
            }),
            [5]
        );
        assert_eq!(
            shown(StreamFilter {
                text: "flux",
                ..base
            }),
            [2]
        );
        // Groups combine with AND, options inside a group with OR.
        let codecs = FacetSet::default()
            .with(CodecFacet::Avc)
            .with(CodecFacet::Hevc);
        assert_eq!(
            shown(StreamFilter {
                codecs,
                size_cap: SizeCap::Gib2,
                ..base
            }),
            [3, 5]
        );
    }

    #[test]
    fn packs_stay_when_nothing_else_exists() {
        let fx = Fixture::new(&[("NH.S02.1080p.WEB-DL", Some(GIB), Some(5), NotIn)]);
        let rows = fx.rows();
        let exists = episode_release_exists(&rows);
        assert!(!exists);
        let filter = StreamFilter {
            hide_packs: true,
            ..StreamFilter::default()
        };
        assert!(filter.matches(&rows[0], exists));
        assert_eq!(suggest(&rows, &[0]).map(|s| s.index), Some(0));
    }

    #[test]
    fn suggestion_prefers_account_then_health_then_quality() {
        let fx = harbor();
        let rows = fx.rows();
        let all: Vec<usize> = (0..rows.len()).collect();
        // In the account and an episode release: the 4K DV one, not the pack.
        assert_eq!(
            suggest(&rows, &all),
            Some(Suggestion {
                index: 1,
                in_account: true,
                healthy: true
            })
        );
        // Without account presence: healthy, then the best tier (the 4K with
        // 3 seeders loses to healthy 1080p), never the cam copy.
        let fx = Fixture::new(&[
            (
                "NH.S02E02.1080p.WEB-DL.H.264",
                Some(4 * GIB),
                Some(30),
                NotIn,
            ),
            (
                "NH.S02E02.2160p.WEB-DL.H.265",
                Some(8 * GIB),
                Some(3),
                NotIn,
            ),
            ("NH S02E02 HDCAM", Some(GIB), Some(9000), NotIn),
            (
                "NH.S02E02.1080p.BluRay.x264",
                Some(9 * GIB),
                Some(15),
                NotIn,
            ),
        ]);
        let rows = fx.rows();
        assert_eq!(suggest(&rows, &[0, 1, 2, 3]).map(|s| s.index), Some(3));
        assert_eq!(suggest(&rows, &[0, 1, 2]).map(|s| s.index), Some(0));
        assert_eq!(suggest(&rows, &[2]), None, "a cam copy is never suggested");
        assert_eq!(suggest(&rows, &[]), None);
        // No seeders and no presence: nothing to suggest.
        let fx = Fixture::new(&[("NH.S02E02.1080p", None, Some(0), Unknown)]);
        assert_eq!(suggest(&fx.rows(), &[0]), None);
    }

    #[test]
    fn sort_orders_put_unknowns_last_and_are_stable() {
        let fx = harbor();
        let rows = fx.rows();
        let order = |o| {
            let mut v: Vec<usize> = (0..rows.len()).collect();
            sort(&rows, &mut v, o);
            v
        };
        assert_eq!(order(SortOrder::Seeders), [0, 3, 1, 2, 4, 5]);
        assert_eq!(order(SortOrder::Largest), [2, 1, 0, 3, 5, 4]);
        assert_eq!(order(SortOrder::Smallest), [5, 3, 0, 1, 2, 4]);
        assert_eq!(order(SortOrder::Quality)[..3], [1, 2, 4]);
        // Suggestible rows first (account, fair, tier), then the rest.
        assert_eq!(order(SortOrder::Suggested), [1, 0, 4, 2, 3, 5]);
    }

    #[test]
    fn facet_sets_round_trip_and_reject_unknown_keys() -> Result<(), Box<dyn std::error::Error>> {
        let set = FacetSet::<CodecFacet>::from_keys(["AV1", "hevc", "hevc", " Avc "])?;
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            [CodecFacet::Hevc, CodecFacet::Avc, CodecFacet::Av1]
        );
        let json = serde_json::to_string(&set)?;
        assert_eq!(json, r#"["hevc","avc","av1"]"#);
        assert_eq!(serde_json::from_str::<FacetSet<CodecFacet>>(&json)?, set);
        assert!(serde_json::from_str::<FacetSet<CodecFacet>>(r#"["h266"]"#).is_err());
        assert!(FacetSet::<RangeFacet>::from_keys(["sdr"]).is_err());
        assert_eq!(
            serde_json::from_str::<FacetSet<AudioFacet>>("[]")?,
            FacetSet::default()
        );
        let toggled = FacetSet::<AudioFacet>::default().toggled(AudioFacet::Atmos);
        assert!(toggled.contains(AudioFacet::Atmos));
        assert!(toggled.toggled(AudioFacet::Atmos).is_empty());
        assert_eq!(serde_json::to_string(&SizeCap::Gib15)?, r#""15gib""#);
        assert!(serde_json::from_str::<SizeCap>(r#""9gib""#).is_err());
        Ok(())
    }

    #[test]
    fn languages_present_lists_only_stated_languages() {
        let fx = harbor();
        assert_eq!(languages_present(&fx.rows()), ["IT"]);
    }
}
