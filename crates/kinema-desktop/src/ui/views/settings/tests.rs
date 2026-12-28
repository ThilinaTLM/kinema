use super::*;
use ::core::prelude::v1::test;
#[test]
fn section_roving_navigation() {
    assert_eq!(Section::default(), Section::Streaming);
    assert_eq!(Section::Streaming.navigate("up"), Some(Section::About));
    assert_eq!(Section::About.navigate("down"), Some(Section::Streaming));
    assert_eq!(Section::Storage.navigate("home"), Some(Section::Streaming));
    assert_eq!(Section::Playback.navigate("end"), Some(Section::About));
    assert_eq!(Section::Playback.navigate("down"), Some(Section::Subtitles));
    // Every service is set up in exactly one section.
    let mut services: Vec<_> = Section::ALL.iter().flat_map(|s| s.services()).collect();
    assert_eq!(services.len(), Service::ALL.len());
    services.dedup();
    assert_eq!(services.len(), Service::ALL.len());
    // Every section has its own glyph.
    let icons: std::collections::HashSet<_> = Section::ALL.iter().map(|s| s.icon()).collect();
    assert_eq!(icons.len(), Section::ALL.len());
    let groups = crate::player_shortcuts::reference_groups();
    assert!(!groups.is_empty());
    assert!(
        groups
            .iter()
            .all(|g| !g.title.is_empty() && !g.entries.is_empty())
    );
    assert_eq!(Section::Storage.navigate("a"), None);
}
#[test]
fn destinations_open_their_sections() {
    use crate::controllers::coordinator::SettingsDestination as D;
    assert_eq!(destination_section(D::General), Section::Streaming);
    assert_eq!(
        destination_section(D::Account(DebridKind::AllDebrid)),
        Section::Streaming
    );
    assert_eq!(destination_section(D::Tmdb), Section::Catalog);
    assert_eq!(destination_section(D::Subtitles), Section::Subtitles);
    assert_eq!(destination_section(D::Storage), Section::Storage);
    assert_eq!(destination_section(D::Playback), Section::Playback);
}
#[test]
fn immediate_changes_preserve_unrelated_fields() {
    let mut settings = Settings::default();
    apply_change(&mut settings, SettingChange::Theme(ThemeChoice::Light));
    apply_change(&mut settings, SettingChange::Poster(PosterSize::Large));
    apply_change(&mut settings, SettingChange::Motion(MotionChoice::Always));
    assert_eq!(settings.theme, ThemeChoice::Light);
    assert_eq!(settings.poster_size.preferred_width(), 212.);
    assert_eq!(settings.reduce_motion, MotionChoice::Always);
    assert_eq!(settings.metadata_priority, ProviderPriority::default());
    assert_eq!(
        settings.media_limit_bytes,
        Settings::default().media_limit_bytes
    );
}
#[test]
fn subtitle_changes_edit_the_ordered_list_and_keep_it_valid() {
    let mut settings = Settings::default();
    apply_change(&mut settings, SettingChange::SubtitleAdd("pt"));
    apply_change(&mut settings, SettingChange::SubtitleAdd("pt"));
    apply_change(&mut settings, SettingChange::SubtitleAdd("fr"));
    assert_eq!(settings.subtitle_languages.codes(), ["en", "pt", "fr"]);
    apply_change(&mut settings, SettingChange::SubtitleUp("fr"));
    apply_change(&mut settings, SettingChange::SubtitleDown("en"));
    assert_eq!(settings.subtitle_languages.codes(), ["fr", "en", "pt"]);
    for code in ["fr", "en", "pt"] {
        apply_change(&mut settings, SettingChange::SubtitleRemove(code));
    }
    assert_eq!(
        settings.subtitle_languages.codes(),
        ["pt"],
        "last one stays"
    );
}
#[test]
fn subtitle_drag_moves_to_the_drop_rank_and_clamps() -> Result<(), Box<dyn std::error::Error>> {
    let mut settings = Settings {
        subtitle_languages: kinema_core::subtitle_languages::SubtitleLanguages::new([
            "en", "es", "pt", "fr",
        ])?,
        ..Default::default()
    };
    apply_change(&mut settings, SettingChange::SubtitleMove("fr", 0));
    assert_eq!(
        settings.subtitle_languages.codes(),
        ["fr", "en", "es", "pt"]
    );
    apply_change(&mut settings, SettingChange::SubtitleMove("fr", 2));
    assert_eq!(
        settings.subtitle_languages.codes(),
        ["en", "es", "fr", "pt"]
    );
    // Past the end stops at the end; onto itself or an unlisted code changes nothing.
    apply_change(&mut settings, SettingChange::SubtitleMove("en", 99));
    assert_eq!(
        settings.subtitle_languages.codes(),
        ["es", "fr", "pt", "en"]
    );
    apply_change(&mut settings, SettingChange::SubtitleMove("fr", 1));
    apply_change(&mut settings, SettingChange::SubtitleMove("de", 0));
    assert_eq!(
        settings.subtitle_languages.codes(),
        ["es", "fr", "pt", "en"]
    );
    Ok(())
}
#[test]
fn language_add_menu_offers_only_unchosen_languages() -> Result<(), Box<dyn std::error::Error>> {
    let chosen = kinema_core::subtitle_languages::SubtitleLanguages::new(["en", "de"])?;
    let choices = subtitles::add_choices(&chosen);
    assert!(
        choices
            .iter()
            .all(|(code, name)| !chosen.contains(code) && !name.is_empty())
    );
    assert!(choices.iter().any(|(code, _)| *code == "fr"));
    Ok(())
}
#[test]
fn limit_presets_and_custom_values() {
    use storage::{LIMIT_PRESETS, gb_bytes, limit_preset, parse_limit, whole_gb};
    const GB: u64 = 1024 * 1024 * 1024;
    assert_eq!(LIMIT_PRESETS, [10, 20, 50, 100]);
    // The default limit is the 20 GB preset.
    assert_eq!(
        limit_preset(Settings::default().media_limit_bytes),
        Some(20)
    );
    assert_eq!(limit_preset(100 * GB), Some(100));
    assert_eq!(limit_preset(35 * GB), None);
    assert_eq!(limit_preset(20 * GB + 1), None);
    assert_eq!(gb_bytes(0), None);
    assert_eq!(gb_bytes(u64::MAX), None);
    assert_eq!(parse_limit(" 35 "), Some(35 * GB));
    for bad in ["", "0", "-5", "2.5", "lots"] {
        assert_eq!(parse_limit(bad), None, "{bad:?}");
    }
    assert_eq!(whole_gb(35 * GB + 7), 35);
    let mut settings = Settings::default();
    apply_change(&mut settings, SettingChange::LimitGb(50));
    assert_eq!(settings.media_limit_bytes, 50 * GB);
    apply_change(&mut settings, SettingChange::LimitGb(0));
    assert_eq!(settings.media_limit_bytes, 50 * GB, "0 is never stored");
}
#[test]
fn usage_card_reads_the_snapshot_truthfully() -> Result<(), &'static str> {
    use crate::media::UsageSnapshot;
    use storage::{Usage, bytes_label};
    const GB: u64 = 1024 * 1024 * 1024;
    let usage = Usage::from_snapshot(&UsageSnapshot {
        reserved_bytes: 8 * GB,
        downloaded_bytes: 6 * GB,
        limit_bytes: 20 * GB,
    });
    let usage = usage.ok_or("a reading")?;
    assert_eq!(
        (usage.used, usage.downloaded, usage.reserved),
        (8 * GB, 6 * GB, 2 * GB)
    );
    assert_eq!(usage.fractions(), (0.3, 0.1));
    // An unavailable total is not an empty cache.
    assert!(
        Usage::from_snapshot(&UsageSnapshot {
            reserved_bytes: u64::MAX,
            downloaded_bytes: 0,
            limit_bytes: 20 * GB,
        })
        .is_none()
    );
    // Over the limit, the meter stays full, never past it.
    let over = Usage::from_snapshot(&UsageSnapshot {
        reserved_bytes: 30 * GB,
        downloaded_bytes: 25 * GB,
        limit_bytes: 20 * GB,
    })
    .ok_or("a reading")?;
    let (downloaded, reserved) = over.fractions();
    assert_eq!(downloaded, 1.0);
    assert_eq!(reserved, 0.0);
    assert_eq!(bytes_label(6 * GB), "6.0 GB");
    Ok(())
}
#[test]
fn shortcut_keys_split_into_keycaps() {
    use keyboard::{Keys, keys};
    assert_eq!(
        keys("Space / K"),
        Keys::Caps(vec![vec!["Space"], vec!["K"]])
    );
    assert_eq!(keys("Shift+←"), Keys::Caps(vec![vec!["Shift", "←"]]));
    assert_eq!(keys("Page Down"), Keys::Caps(vec![vec!["Page Down"]]));
    assert_eq!(keys("+"), Keys::Caps(vec![vec!["+"]]));
    assert_eq!(
        keys("Double left-click on video"),
        Keys::Text("Double left-click on video")
    );
}

mod player_discovery {
    use super::super::playback::{PlayerScan, discovery_status, embedded_status, picked_player};
    use super::super::{Check, rows::Tone};
    use crate::player::{
        Discovered, DiscoverySource, ExternalPlayer, PlayerChoice, PlayerDiscovery, PlayerError,
    };
    use ::core::prelude::v1::test;

    fn found(path: &std::path::Path) -> PlayerDiscovery {
        PlayerDiscovery {
            mpv: Some(Discovered {
                path: path.to_path_buf(),
                source: DiscoverySource::Path,
            }),
            vlc: None,
        }
    }
    fn word(scan: &PlayerScan, player: ExternalPlayer) -> (Tone, String) {
        let status = discovery_status(scan, player);
        (status.tone, status.text.to_string())
    }

    #[test]
    fn scans_apply_only_their_latest_generation() {
        let path = std::env::temp_dir().join("mpv");
        let mut scan = PlayerScan::default();
        assert_eq!(
            word(&scan, ExternalPlayer::Mpv),
            (Tone::Off, "Not checked".into())
        );
        let stale = scan.begin();
        assert_eq!(
            word(&scan, ExternalPlayer::Mpv),
            (Tone::Busy, "Looking…".into())
        );
        let current = scan.begin();
        assert!(!scan.finish(stale, found(&path)));
        assert!(scan.scanning());
        assert!(scan.finish(current, PlayerDiscovery::default()));
        assert!(!scan.scanning());
        assert_eq!(
            word(&scan, ExternalPlayer::Mpv),
            (Tone::Off, "Not found".into())
        );
        // A rescan keeps showing the previous result until the new one lands.
        let next = scan.begin();
        assert_eq!(
            word(&scan, ExternalPlayer::Mpv),
            (Tone::Off, "Not found".into())
        );
        assert!(scan.finish(next, found(&path)));
        assert_eq!(word(&scan, ExternalPlayer::Mpv), (Tone::Ok, "Found".into()));
        assert_eq!(
            word(&scan, ExternalPlayer::Vlc),
            (Tone::Off, "Not found".into())
        );
    }

    #[test]
    fn the_kinema_card_says_what_it_needs() {
        use kinema_mpv::PlaybackFailure as F;
        let (status, note) = embedded_status(true, &Check::Done(Ok(())));
        assert_eq!(
            (status.tone, status.text.as_ref(), note),
            (Tone::Ok, "Ready", None)
        );
        let (status, note) = embedded_status(true, &Check::Done(Err(F::LibmpvUnavailable)));
        assert_eq!(status.tone, Tone::Error);
        assert!(note.is_some_and(|note| note.starts_with("libmpv is missing")));
        assert_eq!(embedded_status(true, &Check::Checking).0.tone, Tone::Busy);
        assert_eq!(
            embedded_status(false, &Check::Done(Ok(()))).0.text,
            "Unavailable"
        );
    }

    #[test]
    fn picked_players_are_validated_and_app_bundles_open_their_program() {
        let root = std::env::temp_dir();
        let program = root.join("players").join("mplayer.exe");
        assert_eq!(
            picked_player(&program, false),
            Ok(PlayerChoice::Custom(program.clone()))
        );
        assert_eq!(
            picked_player(std::path::Path::new("relative/mpv"), false),
            Err(PlayerError::InvalidExecutable)
        );
        let bundle = root.join("Applications").join("VLC.app");
        let inside = bundle.join("Contents").join("MacOS").join("VLC");
        if cfg!(windows) {
            // Windows needs an .exe; a bundle path is never a program there.
            assert!(picked_player(&bundle, true).is_err());
        } else {
            assert_eq!(
                picked_player(&bundle, true),
                Ok(PlayerChoice::Custom(inside))
            );
            assert_eq!(
                picked_player(&bundle, false),
                Ok(PlayerChoice::Custom(bundle.clone()))
            );
        }
    }
}

#[test]
fn the_welcome_language_goes_first_and_keeps_the_others() {
    let mut settings = Settings::default();
    apply_change(&mut settings, SettingChange::SubtitleFirst("es"));
    assert_eq!(settings.subtitle_languages.codes(), ["es", "en"]);
    apply_change(&mut settings, SettingChange::SubtitleFirst("en"));
    assert_eq!(settings.subtitle_languages.codes(), ["en", "es"]);
}

#[test]
fn libmpv_result_says_what_is_missing() {
    use kinema_mpv::PlaybackFailure as F;
    let missing = playback::libmpv_label(Some(Err(F::LibmpvUnavailable)));
    assert!(missing.starts_with("libmpv is missing"));
    assert!(missing.contains(kinema_mpv::LIBRARY_NAMES[0]));
    assert!(missing.contains("MPV_LIBRARY_PATH"));
    let old = playback::libmpv_label(Some(Err(F::LibmpvIncompatible)));
    assert!(old.contains("client API 2"));
    assert!(playback::libmpv_label(Some(Ok(()))).starts_with("libmpv found"));
    assert_eq!(playback::libmpv_label(None), "Checking for libmpv…");
}

#[test]
fn search_with_puts_its_provider_first_and_follows_the_tmdb_connection() {
    let mut settings = Settings::default();
    assert_eq!(
        services::search_with(&settings.metadata_priority, true),
        ProviderId::Cinemeta
    );
    apply_change(&mut settings, SettingChange::Primary(ProviderId::Tmdb));
    assert_eq!(
        settings.metadata_priority.order(),
        &[ProviderId::Tmdb, ProviderId::Cinemeta]
    );
    assert_eq!(
        services::search_with(&settings.metadata_priority, true),
        ProviderId::Tmdb
    );
    // TMDB first but not connected: Cinemeta is what search uses.
    assert_eq!(
        services::search_with(&settings.metadata_priority, false),
        ProviderId::Cinemeta
    );
    apply_change(&mut settings, SettingChange::Primary(ProviderId::Cinemeta));
    apply_change(&mut settings, SettingChange::Primary(ProviderId::Cinemeta));
    assert_eq!(settings.metadata_priority, ProviderPriority::default());
}

mod services_policy {
    use super::services::*;
    use crate::app::{
        CredentialFailure as F, CredentialTarget as T, OpenSubtitlesAllowance, VerifiedAccount,
    };
    use crate::controllers::coordinator::CredentialCheck as C;
    use crate::credentials::CredentialError;
    use crate::providers::AccountInfo;
    use crate::ui::views::settings::rows::{Status, Tone};
    use ::core::prelude::v1::test;
    use kinema_core::sources::DebridKind;

    const RD: T = T::Debrid(DebridKind::RealDebrid);
    fn account(
        name: Option<&str>,
        premium_until: Option<u64>,
        left: Option<u32>,
    ) -> VerifiedAccount {
        VerifiedAccount {
            account: AccountInfo {
                username: name.map(Into::into),
                premium_until,
            },
            allowance: left.map(|remaining| OpenSubtitlesAllowance {
                remaining: Some(remaining),
                allowed: Some(20),
            }),
        }
    }
    fn status(presence: Presence, check: Option<C>) -> Status {
        service_state(presence, check.as_ref()).status(Service::RealDebrid)
    }

    #[test]
    fn every_presence_and_check_maps_to_its_words_and_tone() {
        const MAR_2027: u64 = 1_805_068_800;
        let cases = [
            (Presence::Missing, None, Tone::Off, "Not connected"),
            // A stale check never makes a missing token look connected.
            (
                Presence::Missing,
                Some(C::Verified(account(Some("x"), None, None))),
                Tone::Off,
                "Not connected",
            ),
            (Presence::Loading, None, Tone::Busy, "Checking"),
            (Presence::Unavailable, None, Tone::Off, "Unavailable"),
            (Presence::Present, None, Tone::Warn, "Not checked"),
            (
                Presence::Present,
                Some(C::NotChecked),
                Tone::Warn,
                "Not checked",
            ),
            (Presence::Present, Some(C::Checking), Tone::Busy, "Checking"),
            (
                Presence::Present,
                Some(C::Verified(VerifiedAccount::default())),
                Tone::Ok,
                "Connected",
            ),
            (
                Presence::Present,
                Some(C::Verified(account(Some("tlm"), Some(MAR_2027), None))),
                Tone::Ok,
                "tlm · Premium to Mar 2027",
            ),
            (
                Presence::Present,
                Some(C::Verified(account(Some("tlm"), None, Some(18)))),
                Tone::Ok,
                "tlm · 18 downloads left today",
            ),
            (
                Presence::Present,
                Some(C::Failed(F::Rejected(RD))),
                Tone::Error,
                "Token rejected",
            ),
            (
                Presence::Present,
                Some(C::Failed(F::Unreachable)),
                Tone::Warn,
                "Couldn't reach Real-Debrid",
            ),
            (
                Presence::Present,
                Some(C::Failed(F::Other)),
                Tone::Warn,
                "Check failed",
            ),
            (
                Presence::Present,
                Some(C::Failed(F::Missing)),
                Tone::Off,
                "Not connected",
            ),
            (
                Presence::Present,
                Some(C::Failed(F::Storage(CredentialError::Unavailable))),
                Tone::Off,
                "Unavailable",
            ),
            // The keyring came back: a finished check proves the token is stored.
            (
                Presence::Unavailable,
                Some(C::Verified(VerifiedAccount::default())),
                Tone::Ok,
                "Connected",
            ),
        ];
        for (presence, check, tone, text) in cases {
            let got = status(presence, check.clone());
            assert_eq!(
                (got.tone, got.text.as_ref()),
                (tone, text),
                "{presence:?} {check:?}"
            );
        }
        assert_eq!(
            service_state(
                Presence::Present,
                Some(&C::Failed(F::Rejected(T::OpenSubtitlesLogin)))
            )
            .status(Service::OpenSubtitles)
            .text
            .as_ref(),
            "Sign-in rejected"
        );
    }

    #[test]
    fn account_text_is_short_and_only_what_the_service_said() {
        assert_eq!(account_text(&VerifiedAccount::default()), None);
        assert_eq!(
            account_text(&account(Some("tlm"), None, None)).as_deref(),
            Some("tlm")
        );
        assert_eq!(
            account_text(&account(None, Some(1_800_403_200), None)).as_deref(),
            Some("Premium to Jan 2027")
        );
        assert_eq!(
            account_text(&account(Some("tlm"), None, Some(1))).as_deref(),
            Some("tlm · 1 download left today")
        );
        assert_eq!(month_year(0), "Jan 1970");
        assert_eq!(month_year(951_782_400), "Feb 2000"); // 2000-02-29
        assert_eq!(month_year(1_709_251_199), "Feb 2024"); // 2024-02-29 23:59:59
        assert_eq!(month_year(1_735_689_600), "Jan 2025");
    }

    #[test]
    fn opensubtitles_combines_its_key_and_login() {
        let verified = C::Verified(account(Some("tlm"), None, Some(18)));
        let key_refused = C::Failed(F::Rejected(T::OpenSubtitlesKey));
        // No key: not connected, whatever the login says.
        assert_eq!(
            opensubtitles_state(
                (Presence::Missing, None),
                (Presence::Present, Some(&verified))
            ),
            ServiceState::Missing
        );
        // A login speaks for the row.
        assert_eq!(
            opensubtitles_state(
                (Presence::Present, None),
                (Presence::Present, Some(&verified))
            ),
            ServiceState::Connected(Some("tlm · 18 downloads left today".into()))
        );
        // ...unless the key itself was refused.
        assert_eq!(
            opensubtitles_state(
                (Presence::Present, Some(&key_refused)),
                (Presence::Present, Some(&verified))
            ),
            ServiceState::Rejected(T::OpenSubtitlesKey)
        );
        // Without a login, the key's own check.
        assert_eq!(
            opensubtitles_state(
                (Presence::Present, Some(&C::NotChecked)),
                (Presence::Missing, None)
            ),
            ServiceState::NotChecked
        );
    }

    #[test]
    fn actions_follow_the_state_and_the_open_panel() {
        let connected = ServiceState::Connected(None);
        assert_eq!(ServiceState::Missing.action(false), RowAction::Connect);
        assert_eq!(ServiceState::Rejected(RD).action(false), RowAction::Fix);
        for state in [
            connected.clone(),
            ServiceState::NotChecked,
            ServiceState::Checking,
            ServiceState::Unreachable,
            ServiceState::CheckFailed,
        ] {
            assert_eq!(state.action(false), RowAction::Menu, "{state:?}");
        }
        assert_eq!(ServiceState::Unavailable.action(false), RowAction::None);
        assert_eq!(ServiceState::Loading.action(false), RowAction::None);
        // The open panel replaces the action: no reserved slot.
        assert_eq!(ServiceState::Missing.action(true), RowAction::None);
        assert_eq!(connected.action(true), RowAction::None);
    }

    #[test]
    fn menus_offer_use_for_streams_only_to_the_debrid_not_in_use() {
        use MenuEntry::*;
        assert_eq!(
            menu_entries(Service::AllDebrid, false, false),
            [UseForStreams, CheckAgain, Replace, GetToken, Disconnect]
        );
        assert_eq!(
            menu_entries(Service::RealDebrid, true, false),
            [CheckAgain, Replace, GetToken, Disconnect]
        );
        assert_eq!(
            menu_entries(Service::Tmdb, false, false),
            [CheckAgain, Replace, GetToken, Disconnect]
        );
        assert_eq!(
            menu_entries(Service::OpenSubtitles, false, true),
            [CheckAgain, Replace, SignOut, GetToken, Disconnect]
        );
        assert!(!menu_entries(Service::OpenSubtitles, false, false).contains(&SignOut));
        for service in Service::ALL {
            assert!(service.key_page().starts_with("https://"), "{service:?}");
        }
    }

    #[test]
    fn the_banner_shows_only_the_most_pressing_problem() {
        use ServiceState as S;
        let all = |tmdb: S, rd: S, ad: S, os: S| {
            vec![
                (Service::Tmdb, tmdb),
                (Service::RealDebrid, rd),
                (Service::AllDebrid, ad),
                (Service::OpenSubtitles, os),
            ]
        };
        let ok = || S::Connected(None);
        assert_eq!(banner(&all(ok(), ok(), S::Missing, ok())), None);
        assert_eq!(
            banner(&all(S::Missing, S::NotChecked, S::Missing, S::Missing)),
            None
        );
        assert_eq!(
            banner(&all(ok(), S::Missing, S::Missing, ok())),
            Some(Banner::NoDebrid)
        );
        // Still loading: no banner flashes.
        assert_eq!(banner(&all(ok(), S::Loading, S::Missing, ok())), None);
        assert_eq!(
            banner(&all(
                S::Rejected(T::Tmdb),
                S::Missing,
                S::Rejected(T::Debrid(DebridKind::AllDebrid)),
                ok()
            )),
            Some(Banner::Rejected(Service::AllDebrid))
        );
        assert_eq!(
            banner(&all(
                S::Rejected(T::Tmdb),
                S::Unavailable,
                S::Unavailable,
                S::Unavailable
            )),
            Some(Banner::Keyring)
        );
        assert_eq!(Banner::Keyring.tone(), Tone::Error);
        assert_eq!(Banner::Rejected(Service::Tmdb).tone(), Tone::Error);
        assert_eq!(Banner::NoDebrid.tone(), Tone::Warn);
    }

    #[test]
    fn connect_errors_say_what_happened_in_one_line() {
        assert_eq!(
            connect_error(Service::RealDebrid, RD, F::Rejected(RD)).as_deref(),
            Some(
                "Real-Debrid didn't accept this API token. Copy it again and check that nothing \
                 is missing."
            )
        );
        assert_eq!(
            connect_error(Service::Tmdb, T::Tmdb, F::Unreachable).as_deref(),
            Some("Couldn't reach TMDB. Check your connection, then try again.")
        );
        assert_eq!(
            connect_error(
                Service::OpenSubtitles,
                T::OpenSubtitlesLogin,
                F::Rejected(T::OpenSubtitlesLogin)
            )
            .as_deref(),
            Some("OpenSubtitles didn't accept this username or password.")
        );
        assert_eq!(
            connect_error(Service::OpenSubtitles, T::OpenSubtitlesLogin, F::Missing).as_deref(),
            Some("Add the API key first.")
        );
        assert_eq!(connect_error(Service::Tmdb, T::Tmdb, F::Cancelled), None);
    }

    #[test]
    fn opensubtitles_presence_follows_every_credential_outcome() {
        use crate::app::AppOutcome;
        use crate::credentials::OpenSubtitlesStatus;
        let mut presence = OpenSubtitlesPresence::default();
        presence.apply(&AppOutcome::OpenSubtitles {
            status: OpenSubtitlesStatus {
                api_key: true,
                login: false,
            },
        });
        assert_eq!(
            (presence.key, presence.login),
            (Presence::Present, Presence::Missing)
        );
        presence.apply(&AppOutcome::CredentialSaved {
            target: T::OpenSubtitlesLogin,
            generation: 1,
            account: None,
        });
        assert_eq!(presence.login, Presence::Present);
        presence.apply(&AppOutcome::CredentialRemoved {
            target: T::OpenSubtitlesLogin,
            generation: 2,
        });
        assert_eq!(presence.login, Presence::Missing);
        // A refused paste changes nothing; a keyring failure says unavailable.
        presence.apply(&AppOutcome::CredentialFailed {
            target: T::OpenSubtitlesKey,
            failure: F::Rejected(T::OpenSubtitlesKey),
        });
        assert_eq!(presence.key, Presence::Present);
        presence.apply(&AppOutcome::CredentialFailed {
            target: T::OpenSubtitlesKey,
            failure: F::Storage(CredentialError::Unavailable),
        });
        assert_eq!(presence.key, Presence::Unavailable);
        // Other services leave it alone.
        presence.apply(&AppOutcome::CredentialRemoved {
            target: RD,
            generation: 3,
        });
        assert_eq!(presence.key, Presence::Unavailable);
    }
}

#[test]
fn sidebar_rows_grow_to_the_density_target() {
    use crate::ui::theme::{Metrics, layout::settings as grid};
    let pointer = Metrics::pointer();
    assert_eq!(nav_row_height(false, &pointer), grid::NAV_ROW);
    assert_eq!(nav_row_height(true, &pointer), grid::NAV_ROW_COMPACT);
    for m in [Metrics::touch(), Metrics::tv()] {
        assert!(nav_row_height(false, &m) >= m.min_target);
        assert!(nav_row_height(true, &m) >= m.min_target);
    }
}

#[test]
fn only_tv_keeps_an_overscan_inset() {
    use crate::ui::theme::Metrics;
    for m in [Metrics::pointer(), Metrics::touch()] {
        assert_eq!(overscan(&m).x, Pixels::ZERO);
        assert_eq!(overscan(&m).y, Pixels::ZERO);
    }
    assert_eq!(overscan(&Metrics::tv()), Metrics::tv().page_inset);
}

#[test]
fn static_pages_scroll_with_keys_within_bounds() {
    let (page, max) = (px(200.), px(100.));
    let key = |key, at| page_key_offset(key, at, page, max);
    assert_eq!(key("up", Pixels::ZERO), Some(Pixels::ZERO));
    assert_eq!(key("down", Pixels::ZERO), Some(-s::S48));
    assert_eq!(key("pagedown", Pixels::ZERO), Some(-max));
    assert_eq!(key("end", Pixels::ZERO), Some(-max));
    assert_eq!(key("home", -max), Some(Pixels::ZERO));
    assert_eq!(key("enter", Pixels::ZERO), None);
}
