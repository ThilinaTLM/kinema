//! Real-shaped offline provider responses, decoded by production DTOs.
use super::*;
/// Every `TitleFacts` field populated, as a freshly fetched title would be.
fn full_facts(series: bool) -> kinema_core::catalog::TitleFacts {
    use kinema_core::catalog::{CastMember, ImdbRating, TitleFacts};
    let s = |v: &str| v.to_owned();
    TitleFacts {
        tmdb_rating: ImdbRating::new(7.8),
        tmdb_vote_count: Some(12_345),
        imdb_rating: ImdbRating::new(8.1),
        runtime_minutes: Some(if series { 48 } else { 118 }),
        status: Some(s(if series {
            "Returning Series"
        } else {
            "Released"
        })),
        release_date: (!series).then(|| s("2024-10-11")),
        first_air_date: series.then(|| s("2024-03-02")),
        last_air_date: series.then(|| s("2025-05-18")),
        certification: Some(s(if series { "TV-14" } else { "PG-13" })),
        original_language: Some(s("en")),
        directors: if series {
            vec![]
        } else {
            vec![s("Ada Marlowe"), s("Jun Okafor")]
        },
        creators: if series {
            vec![s("Mira Castellan")]
        } else {
            vec![]
        },
        writers: vec![s("Ada Marlowe"), s("Theo Lindqvist")],
        studios: vec![s("Harbor Light Pictures"), s("Northern Reel")],
        networks: if series {
            vec![s("Coastline Network")]
        } else {
            vec![]
        },
        countries: vec![s("United States"), s("Norway")],
        tagline: Some(s("The signal was never meant to be answered.")),
        cast: [
            "Ines Varga",
            "Callum Reyes",
            "Noor Haddad",
            "Petra Lindqvist",
            "Tomás Aguirre",
            "Yuki Tanabe",
            "Dara Osei",
            "Mateo Rinaldi",
            "Sofia Brandt",
            "Elias Novak",
        ]
        .into_iter()
        .map(str::to_owned)
        .chain((11..=24).map(|n| format!("Extra Performer {n}")))
        .enumerate()
        .map(|(i, name)| CastMember {
            name,
            character: (i % 4 != 3).then(|| format!("Role {}", i + 1)),
            profile_url: None,
        })
        .collect(),
        release_info: None,
    }
}
impl Detail {
    #[cfg(feature = "ui-probe")]
    pub(crate) fn fixture(
        coordinator: Entity<AppCoordinator>,
        title: BrowseTitle,
        streams: bool,
        palette: Option<artwork::ArtworkPalette>,
        cx: &mut Context<Self>,
    ) -> Self {
        use crate::tmdb::{TmdbData, TmdbQuery};
        let series = title.kind() == MediaKind::Series;
        let mut this = Self::new(coordinator.clone(), title.clone(), cx);
        this.fixture_ambient = palette;
        coordinator.update(cx,|c,_|{
            // Synthetic values in actual provider response shapes, decoded by
            // exactly the production DTO validators. No service is constructed.
            match &title {
                BrowseTitle::Cinemeta(t)=>{
                    let mut videos=Vec::new();
                    if series {for (season,count) in [(0,1),(1,8),(2,3)]{for n in 1..=count{videos.push(serde_json::json!({"season":season,"episode":n,"name":if n==2{"The Signal".to_owned()}else{format!("Arrival {n}")},"overview":"A signal reaches the harbor.","released":"2024-03-02T00:00:00Z","thumbnail":if n%2==1{Some(format!("https://images.example.test/episode-{season}-{n}.jpg"))}else{None}}));}}}
                    let raw=serde_json::json!({"meta":{"id":t.id().as_str(),"type":if series{"series"}else{"movie"},"name":t.name(),"description":t.overview(),"poster":"https://images.example.test/show-poster.jpg","background":"https://images.example.test/show-backdrop.jpg","releaseInfo":"2024","genres":["Drama","Mystery"],"videos":videos}}).to_string();
                    let mut details=crate::catalog::decode_fixture_details(t.kind(),t.id(),&raw).unwrap_or_else(|e|panic!("Cinemeta fixture DTO: {e}"));
                    details.title=t.clone();
                    details.facts=full_facts(series);
                    let generation=c.details.begin(true);c.details.fetched(generation,details,1);
                }
                BrowseTitle::Local(t)=>{
                    // Offline canonical record only; personal state is seeded separately.
                    let episodes=if series{local_fixture_episodes()}else{Vec::new()};
                    let detail=crate::catalog::library::LocalDetail{
                        metadata:t.metadata.clone(),
                        personal:crate::catalog::library::PersonalTitle{title_id:t.title_id,kind:t.metadata.kind,collections: crate::catalog::library::watchlisted(None),has_resume:false,dismissed:false,playback_progress:None,movie_watch:None,show_summary:None},
                        seasons:Vec::new(),episodes};
                    let generation=c.local_details.begin(true);c.local_details.fetched(generation,detail,1);
                    // No provider is contacted offline; clear the provisional request error so
                    // known-success scenes do not show a spurious remote failure.
                    c.details.begin(true);c.details.cancel();c.tmdb_details.begin(true);c.tmdb_details.cancel();
                }
                BrowseTitle::Tmdb(t)=>{
                    let raw=serde_json::json!({"id":t.id,"name":t.name,"title":t.name,"overview":t.overview,"poster_path":"/show-poster.jpg","backdrop_path":"/show-backdrop.jpg","first_air_date":"2024-03-02","release_date":"2024-10-11","external_ids":{"imdb_id":"tt1234567"},"genres":[{"name":"Drama"},{"name":"Mystery"}],"seasons":if series{serde_json::json!([{"season_number":0,"name":"Specials","episode_count":1},{"season_number":1,"name":"Announced","episode_count":0},{"season_number":2,"name":"Season 2","episode_count":8,"overview":"The station goes dark for a winter. A synthetic season overview, long enough to wrap past two lines at desktop widths so the More and Less toggle has something to reveal: the crew rations power, the signal returns at the worst moment, and the harbor learns that some answers arrive only when nobody is left to listen."},{"season_number":3,"name":"Season 3","episode_count":3,"overview":"A short season overview."}])}else{serde_json::json!([])}}).to_string();
                    let TmdbData::Details(mut details)=crate::tmdb::decode_fixture_response(&TmdbQuery::Details{kind:t.kind,id:t.id},&raw).unwrap_or_else(|e|panic!("TMDB fixture DTO: {e}")) else{unreachable!()};
                    details.title.display=t.display.clone();
                    details.facts=full_facts(series);
                    let generation=c.tmdb_details.begin(true);c.tmdb_details.fetched(generation,details,1);
                    if series{for (season,count) in [(0,1),(2,8),(3,3)]{
                        let raw=serde_json::json!({"id":1000+season,"season_number":season,"poster_path":if season==2{Some("/season-2.jpg")}else{None},"episodes":(1..=count).map(|n|serde_json::json!({"id":10000+season*100+n,"season_number":season,"episode_number":n,"name":if n==2{"The Signal".to_owned()}else{format!("Arrival {n}")},"overview":"A signal reaches the harbor.","air_date":"2024-03-02","runtime":48,"still_path":if n%2==1{Some(format!("/episode-{season}-{n}.jpg"))}else{None}})).collect::<Vec<_>>()}).to_string();
                        let TmdbData::Season(data)=crate::tmdb::decode_fixture_response(&TmdbQuery::Season{series_id:t.id,season},&raw).unwrap_or_else(|e|panic!("TMDB season fixture DTO: {e}"))else{unreachable!()};c.fixture_seasons.insert((t.id,season),data);
                    }}
                    {let (title_key,date_key)=if series{("name","first_air_date")}else{("title","release_date")};
                        for page in 1..=2{let raw=serde_json::json!({"page":page,"total_pages":2,"results":(1..=20).map(|n|serde_json::json!({"id":t.id+page as u64*100+n,title_key:format!("Similar {} {page}.{n}",if series{"show"}else{"film"}),"overview":"A related synthetic title returned by the offline TMDB page fixture.",date_key:"2024-10-11","poster_path":format!("/similar-{page}-{n}.jpg")})).collect::<Vec<_>>()}).to_string();let TmdbData::Page(data)=crate::tmdb::decode_fixture_response(&TmdbQuery::Similar{kind:t.kind,id:t.id,page},&raw).unwrap_or_else(|e|panic!("TMDB similar fixture DTO: {e}"))else{unreachable!()};c.fixture_similar.insert((t.id,page),data);}
                    }
                }
            }
            c.fixture_enrichment_contributors();
            use crate::metadata_bridge::SourceSet;
            let lab=lab_streams();
            let sources=SourceSet{omitted:0,candidates:fixture_streams(series)};
            let id=title.imdb().cloned().unwrap_or_else(||kinema_core::catalog::ImdbId::new("tt1234567").unwrap_or_else(|e|panic!("fixture id:{e}")));
            for indexer in [IndexerKind::Torrentio,IndexerKind::Peerflix] {
                let mut set=sources.clone();
                if indexer==IndexerKind::Peerflix{set.candidates.retain(|s|kinema_core::release::Tier::of(kinema_core::release::ReleaseFacts::of(s).traits.resolution)==kinema_core::release::Tier::Sd);}
                else if lab.as_deref()==Some("none"){set.candidates.clear();}
                if lab.as_deref()==Some("failed"){continue;}
                if series{for season in 0..=3{for n in 1..=8{c.fixture_sources.insert((indexer,PlaybackTarget::Episode{series:id.clone(),season,episode:n}),set.clone());}}}else{c.fixture_sources.insert((indexer,PlaybackTarget::Movie(id.clone())),set);}}
        });
        this.reconcile_metadata(cx);
        if let BrowseTitle::Tmdb(t) = &this.title {
            let (kind, id) = (t.kind, t.id);
            coordinator.update(cx, |c, cx| c.load_similar(kind, id, 1, true, cx));
            this.reconcile_similar(cx);
        }
        if streams {
            if series {
                let episodes = this.episodes(cx);
                if let Some(ep) = episodes.iter().find(|e| e.number == 2).cloned() {
                    this.open_episode(ep, cx);
                }
            } else {
                this.open_streams(cx);
            }
            this.seed_lab_streams(cx);
        }
        this
    }

    /// `KINEMA_LAB_STREAMS` picks a Streams state for capture: `account`
    /// (AllDebrid holds two releases), `checking`, `loading` (the request never
    /// answers), `none` (this provider found nothing) or `failed`.
    #[cfg(feature = "ui-probe")]
    fn seed_lab_streams(&mut self, cx: &mut Context<Self>) {
        // The same key the account check uses, so it keeps the seeded state.
        let key = (self.target.clone(), self.configured_accounts(cx));
        match lab_streams().as_deref() {
            Some("account") => {
                let present = fixture_streams(self.is_series())
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| matches!(i, 1 | 4))
                    .map(|(_, s)| s.torrent.hash)
                    .collect();
                self.stream_page.fixture_accounts(key, present);
            }
            Some("checking") => self.stream_page.fixture_checking_account(key),
            Some("loading") => self.coordinator.update(cx, |c, cx| {
                let _ = c.sources.begin(true);
                cx.notify();
            }),
            _ => {}
        }
    }
}

#[cfg(feature = "ui-probe")]
fn lab_streams() -> Option<String> {
    std::env::var("KINEMA_LAB_STREAMS").ok()
}

/// Varied synthetic releases: DV/HDR10+, a cam, packs, languages, unknown
/// sizes and seeders, an indexer annotation line and a long name.
#[cfg(feature = "ui-probe")]
fn fixture_streams(series: bool) -> Vec<SourceCandidate> {
    use kinema_core::sources::{InfoHash, TorrentSource};
    const GIB: u64 = 1 << 30;
    let ep = if series { ".S01E02" } else { ".2024" };
    type Row = (String, Option<&'static str>, Option<u64>, Option<u32>);
    let mut rows: Vec<Row> = vec![
        (
            format!(
                "Quiet.Orbit{ep}.1080p.BluRay.x265.REMUX.DTS-HD.MA.5.1-GROUP Quiet Orbit (2024) complete release with extras, commentary and multi-language subtitles [FIXTURE]"
            ),
            Some("1080p"),
            Some(4_200_000_000),
            Some(412),
        ),
        (
            format!(
                "Quiet.Orbit{ep}.2160p.UHD.BluRay.REMUX.DV.HDR10.HEVC.TrueHD.Atmos.7.1-FRAMESTOR\n\u{1f464} 186 \u{1f4be} 58.3 GB \u{2699}\u{fe0f} 1337x"
            ),
            Some("2160p"),
            Some(58 * GIB),
            Some(186),
        ),
        (
            format!("Quiet.Orbit{ep}.2160p.WEB-DL.DDP5.1.Atmos.HDR10+.H.265-FLUX"),
            Some("2160p"),
            Some(16 * GIB),
            Some(97),
        ),
        (
            format!("Quiet.Orbit{ep}.1080p.WEB-DL.DDP5.1.H.264.ITA.ENG-MeM"),
            Some("1080p"),
            Some(6 * GIB),
            Some(54),
        ),
        (
            format!("Quiet.Orbit{ep}.1080p.WEB.h264-EDITH"),
            Some("1080p"),
            Some(3 * GIB),
            Some(1_204),
        ),
        (
            format!("Quiet.Orbit{ep}.MULTi.1080p.BluRay.x264.AC3-FRENCHGRP"),
            Some("1080p"),
            None,
            Some(23),
        ),
        (
            format!("Quiet.Orbit{ep}.720p.WEBRip.x264.AAC-YTS"),
            Some("720p"),
            Some(1_100_000_000),
            Some(3),
        ),
        (
            format!("Quiet.Orbit{ep}.720p.HDTV.x264-KILLERS"),
            Some("720p"),
            Some(800_000_000),
            None,
        ),
        (
            format!("Quiet.Orbit{ep}.HDCAM.x264-NOGROUP"),
            None,
            Some(1_400_000_000),
            Some(640),
        ),
        (
            format!("Quiet.Orbit{ep}.1080p.BluRay.x264.DTS-ES.6.1-GERMAN.DL"),
            Some("1080p"),
            Some(11 * GIB),
            Some(0),
        ),
    ];
    if series {
        rows.push((
            "Quiet.Orbit.S01.COMPLETE.1080p.WEB-DL.DDP5.1.H.264-NTb".into(),
            Some("1080p"),
            Some(41 * GIB),
            Some(88),
        ));
        // One file holding two episodes (a double-length premiere).
        rows.push((
            "Quiet.Orbit.S01E02-E03.The.Long.Night.1080p.WEB-DL.x265-EDGE".into(),
            Some("1080p"),
            Some(3 * GIB),
            Some(41),
        ));
        rows.push((
            "Quiet.Orbit.Season.1.2160p.DV.HEVC-SPARKS".into(),
            Some("2160p"),
            None,
            Some(12),
        ));
    }
    rows.into_iter()
        .enumerate()
        .map(|(i, (name, quality, size, seeders))| {
            let digit = char::from_digit(i as u32 % 16, 16).unwrap_or('a');
            let file = name
                .split('\n')
                .next()
                .unwrap_or(&name)
                .split(' ')
                .next()
                .unwrap_or(&name)
                .to_owned();
            SourceCandidate {
                torrent: TorrentSource {
                    hash: InfoHash::new(std::iter::repeat_n(digit, 40).collect::<String>())
                        .unwrap_or_else(|e| panic!("fixture hash: {e}")),
                    file_index: None,
                    filename: Some(format!("{file}.mkv")),
                },
                name,
                quality: quality.map(Into::into),
                size,
                seeders,
            }
        })
        .collect()
}

#[cfg(feature = "ui-probe")]
pub(super) fn local_fixture_episodes() -> Vec<crate::catalog::library::LocalEpisode> {
    use crate::catalog::library::{LocalEpisode, PersonalEpisode};
    use kinema_core::{
        catalog_normalized::{CanonicalChild, ChildKind, FieldValue},
        library::EpisodeId,
    };
    let mut out = Vec::new();
    for (season, count) in [(0u32, 1u32), (1, 8), (2, 3)] {
        for n in 1..=count {
            let mut fields = std::collections::BTreeMap::new();
            fields.insert(
                "name".into(),
                FieldValue::Text(if n == 2 {
                    "The Signal".into()
                } else {
                    format!("Arrival {n}")
                }),
            );
            fields.insert(
                "overview".into(),
                FieldValue::Text("A signal reaches the harbor.".into()),
            );
            fields.insert("air_date".into(), FieldValue::Text("2024-03-02".into()));
            fields.insert("runtime_minutes".into(), FieldValue::Integer(48));
            let id = fixture_episode_id(season, n);
            out.push(LocalEpisode {
                season,
                metadata: CanonicalChild {
                    id,
                    parent_id: 8,
                    number: n,
                    kind: ChildKind::Episode,
                    fields,
                    identifiers: Vec::new(),
                    provenance: Vec::new(),
                    ratings: Vec::new(),
                    updated_at: 0,
                },
                personal: {
                    let episode_id = EpisodeId::new(id).unwrap_or_else(|| panic!("fixture id"));
                    PersonalEpisode {
                        episode_id,
                        watch: None,
                        playback_progress: fixture_progress(
                            kinema_core::watch_progress::PlaybackProgressTarget::Episode(
                                episode_id,
                            ),
                            None,
                            None,
                        ),
                    }
                },
            });
        }
    }
    out
}

/// Canonical id of a Local fixture episode (also its id in the lab store).
#[cfg(feature = "ui-probe")]
pub(crate) fn fixture_episode_id(season: u32, number: u32) -> i64 {
    1000 + i64::from(season) * 100 + i64::from(number)
}

/// Offline canonical title for production-screen Local fixtures.
#[cfg(feature = "ui-probe")]
pub(crate) fn local_fixture_title(series: bool) -> BrowseTitle {
    use kinema_core::catalog_normalized::{CanonicalTitle, ExternalIdentifier, FieldValue};
    let text = |v: &str| FieldValue::Text(v.to_owned());
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(
        "name".into(),
        text(if series {
            "North Harbor"
        } else {
            "The Quiet Orbit"
        }),
    );
    fields.insert(
        "overview".into(),
        text("A drifting station\u{2019}s last engineer follows a mysterious signal across the silent ocean of space. Synthetic offline fixture."),
    );
    fields.insert(
        "poster_url".into(),
        text("https://images.example.test/show-poster.jpg"),
    );
    fields.insert(
        "genres_json".into(),
        FieldValue::Labels(vec!["Drama".into(), "Mystery".into()]),
    );
    fields.insert(
        if series {
            "first_air_year"
        } else {
            "release_year"
        }
        .into(),
        FieldValue::Integer(2024),
    );
    if series {
        // Regular seasons and their episodes (Specials are counted apart).
        fields.insert("season_count".into(), FieldValue::Integer(2));
        fields.insert("episode_count".into(), FieldValue::Integer(11));
    } else {
        fields.insert("runtime_minutes".into(), FieldValue::Integer(118));
    }
    BrowseTitle::Local(crate::controllers::coordinator::LocalBrowseTitle::new(
        CanonicalTitle {
            id: if series { 8 } else { 7 },
            kind: if series {
                MediaKind::Series
            } else {
                MediaKind::Movie
            },
            identifiers: vec![ExternalIdentifier {
                namespace: "imdb".into(),
                external_id: "tt1234567".into(),
            }],
            fields,
            provenance: Vec::new(),
            ratings: Vec::new(),
            updated_at: 0,
        },
    ))
}

/// Committed-looking progress state for capture; `checkpoint` is
/// `(position_ms, duration_ms)`. Nothing persists.
#[cfg(feature = "ui-probe")]
fn fixture_progress(
    target: kinema_core::watch_progress::PlaybackProgressTarget,
    watch: Option<kinema_core::library::WatchState>,
    checkpoint: Option<(i64, Option<i64>)>,
) -> crate::catalog::playback_progress::PlaybackProgressSnapshot {
    use crate::catalog::playback_progress::{PlaybackCheckpoint, PlaybackProgressSnapshot};
    use kinema_core::watch_progress::PlaybackObservation;
    PlaybackProgressSnapshot {
        target,
        watch,
        epoch: 0,
        active_run: 0,
        auto_mark_suppressed: false,
        checkpoint: checkpoint.and_then(|(position, duration)| {
            Some(PlaybackCheckpoint {
                observation: PlaybackObservation::new(position, duration)?,
                updated_at: 1,
                revision: 1,
            })
        }),
    }
}

/// What a Local lab scene has saved, as personal records. One source for both
/// the coordinator snapshot (`Detail::seed_personal_fixture`) and the lab's
/// throwaway store (`fixture_store`), so a re-read returns exactly this.
#[cfg(feature = "ui-probe")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FixtureRecords {
    pub(crate) added_at: Option<i64>,
    /// Movie watch row, if stored.
    pub(crate) movie_watched: Option<bool>,
    /// Movie checkpoint `(position_ms, duration_ms)`.
    pub(crate) movie_checkpoint: Option<(i64, Option<i64>)>,
    /// Stored episode watch rows `(season, episode, watched)`.
    pub(crate) episode_watch: Vec<(u32, u32, bool)>,
    /// Episode checkpoint `(season, episode, position_ms, duration_ms)`.
    pub(crate) episode_checkpoint: Option<(u32, u32, i64, Option<i64>)>,
}

/// `scene` suffixes: `-failed` has no records (the read visibly fails offline),
/// `-unsaved` is not saved/unwatched, `-resume` adds unwatched checkpoints
/// (movie 24:18 of 1:40:00; series E3, or E2 on `streams` scenes, at 12:05 of
/// 45:00), otherwise saved with S1 E1, E2 and E5 watched.
#[cfg(feature = "ui-probe")]
pub(crate) fn fixture_records(series: bool, scene: &str) -> Option<FixtureRecords> {
    if scene.ends_with("-failed") {
        return None;
    }
    let unsaved = scene.ends_with("-unsaved");
    let resume = scene.contains("-resume");
    // The streams scene opens E02, so its checkpoint (and unwatched state) is E02.
    let resume_episode = if scene.ends_with("streams") { 2 } else { 3 };
    let episode_watch = if series {
        local_fixture_episodes()
            .iter()
            .map(|e| {
                let (season, number) = (e.season, e.metadata.number);
                let on = !unsaved
                    && matches!((season, number), (1, 1 | 2 | 5))
                    && !(resume && number == resume_episode);
                (season, number, on)
            })
            .collect()
    } else {
        Vec::new()
    };
    Some(FixtureRecords {
        added_at: (!unsaved).then_some(1_700_000_000_000),
        movie_watched: (!series && !unsaved).then_some(!resume),
        movie_checkpoint: (!series && resume).then_some((1_458_000, Some(6_000_000))),
        episode_watch,
        episode_checkpoint: (series && resume).then_some((
            1,
            resume_episode,
            725_000,
            Some(2_700_000),
        )),
    })
}

#[cfg(feature = "ui-probe")]
impl Detail {
    /// Seed shared personal snapshots for a native fixture from
    /// [`fixture_records`]. The design lab also writes the same records to its
    /// throwaway store, so a Refresh re-read finds them there; tests without a
    /// store see only this snapshot.
    /// `-resume-playing` (series) also shows the inline play panel resuming E3.
    pub(crate) fn seed_personal_fixture(&mut self, scene: &str, cx: &mut Context<Self>) {
        use crate::{
            catalog::library::{PersonalEpisode, PersonalTitle},
            controllers::coordinator::EpisodeRef,
        };
        use kinema_core::library::{EpisodeId, ShowSummary, WatchState};
        let BrowseTitle::Local(local) = self.title.clone() else {
            return;
        };
        let series = self.is_series();
        let Some(records) = fixture_records(series, scene) else {
            return;
        };
        let resume = scene.contains("-resume");
        if resume && scene.ends_with("streams") {
            let key = (self.target.clone(), self.configured_accounts(cx));
            self.stream_page.fixture_checking_account(key);
        }
        if resume && scene.ends_with("-playing") {
            self.fixture_playing(cx);
        }
        if resume && scene.ends_with("-clear") {
            self.clear_confirm = Some(series.then_some((1, 3)));
        }
        let watched = |on: bool| {
            Some(WatchState {
                watched: on,
                updated_at: 1,
            })
        };
        let movie_watch = records.movie_watched.and_then(watched);
        let personal = PersonalTitle {
            dismissed: false,
            title_id: local.title_id,
            kind: local.metadata.kind,
            collections: crate::catalog::library::watchlisted(records.added_at),
            has_resume: records.episode_checkpoint.is_some()
                || (records.movie_checkpoint.is_some() && records.movie_watched != Some(true)),
            playback_progress: (!series).then(|| {
                fixture_progress(
                    kinema_core::watch_progress::PlaybackProgressTarget::Movie(local.title_id),
                    movie_watch,
                    records.movie_checkpoint,
                )
            }),
            movie_watch,
            show_summary: series.then(|| ShowSummary {
                watched: records.episode_watch.iter().filter(|e| e.2).count(),
                total: records.episode_watch.len(),
                complete: true,
            }),
        };
        let mut episodes = Vec::new();
        for (season, number, on) in &records.episode_watch {
            let (season, number, on) = (*season, *number, *on);
            let reference = EpisodeRef::Coordinates {
                title: self.title.personal_ref(),
                season,
                episode: number,
            };
            self.episode_personal_requested
                .insert((local.title_id, season, number));
            let episode_id = EpisodeId::new(fixture_episode_id(season, number))
                .unwrap_or_else(|| panic!("fixture id"));
            let checkpoint = records
                .episode_checkpoint
                .filter(|(s, n, ..)| (*s, *n) == (season, number))
                .map(|(.., position, duration)| (position, duration));
            episodes.push((
                reference,
                PersonalEpisode {
                    episode_id,
                    watch: watched(on),
                    playback_progress: fixture_progress(
                        kinema_core::watch_progress::PlaybackProgressTarget::Episode(episode_id),
                        watched(on),
                        checkpoint,
                    ),
                },
            ));
        }
        let title = self.title.clone();
        self.coordinator.update(cx, |c, cx| {
            c.fixture_personal(&title, personal, episodes);
            cx.notify();
        });
    }
}
