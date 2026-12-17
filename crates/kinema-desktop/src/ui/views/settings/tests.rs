use super::*;
use ::core::prelude::v1::test;
#[test]
fn section_roving_navigation() {
    assert_eq!(Section::default(), Section::Services);
    assert_eq!(Section::Services.navigate("up"), Some(Section::About));
    assert_eq!(Section::About.navigate("down"), Some(Section::Services));
    assert_eq!(Section::Storage.navigate("home"), Some(Section::Services));
    assert_eq!(Section::Playback.navigate("end"), Some(Section::About));
    assert_eq!(Section::Playback.navigate("down"), Some(Section::Storage));
    assert_eq!(Section::Shortcuts.navigate("up"), Some(Section::Appearance));
    assert_eq!(Section::Shortcuts.label(), "Shortcuts");
    assert_eq!(Section::ALL.len(), 6);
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
    assert_eq!(destination_section(D::General), Section::Services);
    assert_eq!(
        destination_section(D::Account(DebridKind::AllDebrid)),
        Section::Services
    );
    assert_eq!(destination_section(D::Subtitles), Section::Services);
    assert_eq!(destination_section(D::Storage), Section::Storage);
    assert_eq!(destination_section(D::Playback), Section::Playback);
}
#[test]
fn single_instance_reopens_after_close() {
    assert_eq!(open_decision(true), OpenDecision::Activate);
    assert_eq!(open_decision(false), OpenDecision::Create);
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
fn provider_roles_follow_priority_and_token_state() {
    use ProviderId::{Cinemeta, Tmdb};
    let mut priority = ProviderPriority::default();
    assert_eq!(
        provider_roles(&priority, true),
        [
            (Cinemeta, ProviderRole::Primary),
            (Tmdb, ProviderRole::Enrichment)
        ]
    );
    assert_eq!(
        provider_roles(&priority, false),
        [
            (Cinemeta, ProviderRole::Primary),
            (Tmdb, ProviderRole::Inactive)
        ]
    );
    priority.move_up(Tmdb);
    assert_eq!(
        provider_roles(&priority, true),
        [
            (Tmdb, ProviderRole::Primary),
            (Cinemeta, ProviderRole::Enrichment)
        ]
    );
    assert_eq!(
        provider_roles(&priority, false),
        [
            (Tmdb, ProviderRole::Inactive),
            (Cinemeta, ProviderRole::Primary)
        ]
    );
    assert!(!tmdb_token_active(None));
    assert!(!tmdb_token_active(Some(AccountStatus::Missing)));
    assert!(!tmdb_token_active(Some(AccountStatus::Loading)));
    assert!(tmdb_token_active(Some(AccountStatus::Saved)));
}
#[test]
fn provider_moves_apply_and_clamp() {
    let mut settings = Settings::default();
    apply_change(
        &mut settings,
        SettingChange::ProviderUp(ProviderId::Cinemeta),
    );
    assert_eq!(settings.metadata_priority, ProviderPriority::default());
    apply_change(
        &mut settings,
        SettingChange::ProviderDown(ProviderId::Cinemeta),
    );
    assert_eq!(
        settings.metadata_priority.order(),
        &[ProviderId::Tmdb, ProviderId::Cinemeta]
    );
}
#[test]
fn credential_failure_is_not_empty_or_missing() {
    assert_eq!(
        AccountStatus::failure("unknown failure"),
        AccountStatus::ServiceFailure
    );
    assert_eq!(
        AccountStatus::failure(&crate::providers::DebridError::CredentialRejected.to_string()),
        AccountStatus::Rejected
    );
    assert_eq!(
        AccountStatus::snapshot(Some(&CredentialState::Missing)),
        AccountStatus::Missing
    );
    assert_eq!(
        AccountStatus::snapshot(Some(&CredentialState::Unavailable("unavailable".into()))),
        AccountStatus::Unavailable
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

#[test]
fn credential_rows_map_to_the_right_actions() {
    use crate::app::{CredentialSecret as Secret, CredentialTarget as Target};
    use accounts::credential_action as action;
    let secret = |s: &str| Some(SecretString::new(s.into()));
    assert!(matches!(
        action(
            Account::OpenSubtitlesKey,
            CredentialOperation::Save,
            secret("k"),
            None
        ),
        Some(AppAction::SaveCredential {
            secret: Secret::OpenSubtitlesKey(_),
            verify: false
        })
    ));
    assert!(matches!(
        action(
            Account::OpenSubtitlesLogin,
            CredentialOperation::Save,
            secret("p"),
            secret("u")
        ),
        Some(AppAction::SaveCredential {
            secret: Secret::OpenSubtitlesLogin { .. },
            ..
        })
    ));
    assert!(matches!(
        action(
            Account::AllDebrid,
            CredentialOperation::Save,
            secret("t"),
            None
        ),
        Some(AppAction::SaveCredential {
            secret: Secret::Debrid {
                provider: DebridKind::AllDebrid,
                ..
            },
            ..
        })
    ));
    // A login save without a username, or any save without a value, is not sent.
    assert!(
        action(
            Account::OpenSubtitlesLogin,
            CredentialOperation::Save,
            secret("p"),
            None
        )
        .is_none()
    );
    assert!(action(Account::Tmdb, CredentialOperation::Save, None, None).is_none());
    assert!(matches!(
        action(
            Account::OpenSubtitlesLogin,
            CredentialOperation::Remove,
            None,
            None
        ),
        Some(AppAction::DeleteCredential(Target::OpenSubtitlesLogin))
    ));
    assert!(matches!(
        action(
            Account::OpenSubtitlesKey,
            CredentialOperation::Test,
            None,
            None
        ),
        Some(AppAction::CheckCredential(Target::OpenSubtitlesKey))
    ));
    assert!(matches!(
        action(Account::Tmdb, CredentialOperation::Test, None, None),
        Some(AppAction::CheckCredential(Target::Tmdb))
    ));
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
fn welcome_steps_go_forward_and_back_in_order() {
    use WelcomeStep::*;
    assert_eq!(WelcomeStep::default(), Metadata);
    assert_eq!(Metadata.next(), Some(Debrid));
    assert_eq!(Playback.next(), Some(Storage));
    assert_eq!(Storage.next(), None);
    assert_eq!(Metadata.previous(), None);
    assert_eq!(Storage.previous(), Some(Playback));
    assert_eq!(Debrid.progress(), "Step 2 of 4 · Debrid");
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
fn media_location_is_never_shown_as_known_when_it_is_not() {
    use std::path::PathBuf;
    assert_eq!(
        storage::location_label(&Check::Checking),
        "Location: resolving…"
    );
    assert!(storage::location_label(&Check::Done(None)).contains("could not be resolved"));
    let path = PathBuf::from("cache").join("media");
    assert_eq!(
        storage::location_label(&Check::Done(Some(path.clone()))),
        format!("Location: {}", path.display())
    );
}
