use super::*;
use ::core::prelude::v1::test;
#[test]
fn section_roving_navigation() {
    assert_eq!(Section::General.navigate("up"), Some(Section::About));
    assert_eq!(Section::About.navigate("down"), Some(Section::General));
    assert_eq!(Section::Accounts.navigate("home"), Some(Section::General));
    assert_eq!(Section::Playback.navigate("end"), Some(Section::About));
    assert_eq!(
        Section::Playback.navigate("down"),
        Some(Section::KeyboardMouse)
    );
    assert_eq!(
        Section::Storage.navigate("up"),
        Some(Section::KeyboardMouse)
    );
    assert_eq!(Section::KeyboardMouse.label(), "Keyboard & Mouse");
    assert_eq!(Section::ALL.len(), 7);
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
fn language_add_menu_offers_only_unchosen_languages() -> Result<(), Box<dyn std::error::Error>> {
    let chosen = kinema_core::subtitle_languages::SubtitleLanguages::new(["en", "de"])?;
    let options = subtitles::add_options(&chosen);
    assert_eq!(options[0].0, None);
    assert!(
        options
            .iter()
            .skip(1)
            .all(|(code, name)| code.is_some_and(|c| !chosen.contains(c)) && !name.is_empty())
    );
    assert!(options.iter().any(|(code, _)| *code == Some("fr")));
    Ok(())
}

#[test]
fn opensubtitles_rows_map_to_the_right_actions() {
    use crate::app::{OpenSubtitlesEdit as Edit, OpenSubtitlesPart as Part};
    let secret = |s: &str| Some(SecretString::new(s.into()));
    assert!(matches!(
        opensubtitles::action(Part::ApiKey, CredentialOperation::Save, secret("k"), None),
        Some(AppAction::EditOpenSubtitles(Edit::ApiKey(_)))
    ));
    assert!(matches!(
        opensubtitles::action(
            Part::Login,
            CredentialOperation::Save,
            secret("p"),
            secret("u")
        ),
        Some(AppAction::EditOpenSubtitles(Edit::Login { .. }))
    ));
    // A login save without a username, or any save without a value, is not sent.
    assert!(
        opensubtitles::action(Part::Login, CredentialOperation::Save, secret("p"), None).is_none()
    );
    assert!(opensubtitles::action(Part::ApiKey, CredentialOperation::Save, None, None).is_none());
    assert!(matches!(
        opensubtitles::action(Part::Login, CredentialOperation::Remove, None, None),
        Some(AppAction::EditOpenSubtitles(Edit::RemoveLogin))
    ));
    assert!(matches!(
        opensubtitles::action(Part::ApiKey, CredentialOperation::Test, None, None),
        Some(AppAction::CheckOpenSubtitles(Part::ApiKey))
    ));
    assert!(matches!(
        opensubtitles::action(Part::Login, CredentialOperation::Test, None, None),
        Some(AppAction::CheckOpenSubtitles(Part::Login))
    ));
}
mod player_discovery {
    use super::super::playback::{PlayerScan, custom_choice, discovery_line, discovery_note};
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

    #[test]
    fn scans_apply_only_their_latest_generation() {
        let path = std::env::temp_dir().join("mpv");
        let mut scan = PlayerScan::default();
        assert_eq!(discovery_line(&scan, ExternalPlayer::Mpv), "Not scanned");
        let stale = scan.begin();
        assert_eq!(discovery_line(&scan, ExternalPlayer::Mpv), "Searching…");
        let current = scan.begin();
        assert!(!scan.finish(stale, found(&path)));
        assert!(scan.scanning());
        assert_eq!(discovery_line(&scan, ExternalPlayer::Mpv), "Searching…");
        assert!(scan.finish(current, PlayerDiscovery::default()));
        assert!(!scan.scanning());
        assert_eq!(discovery_line(&scan, ExternalPlayer::Mpv), "Not found");
        // A rescan keeps showing the previous result until the new one lands.
        let next = scan.begin();
        assert_eq!(discovery_line(&scan, ExternalPlayer::Mpv), "Not found");
        assert!(scan.finish(next, found(&path)));
        assert_eq!(
            discovery_line(&scan, ExternalPlayer::Mpv),
            path.to_string_lossy()
        );
        assert_eq!(discovery_line(&scan, ExternalPlayer::Vlc), "Not found");
    }

    #[test]
    fn notes_say_how_the_current_choice_uses_a_found_player() {
        let path = std::env::temp_dir().join("mpv");
        let discovered = Discovered {
            path: path.clone(),
            source: DiscoverySource::Path,
        };
        assert_eq!(
            discovery_note(&PlayerChoice::Mpv, ExternalPlayer::Mpv, Some(&discovered)).as_deref(),
            Some("Found in PATH · used by External MPV")
        );
        assert_eq!(
            discovery_note(
                &PlayerChoice::Custom(path),
                ExternalPlayer::Mpv,
                Some(&discovered)
            )
            .as_deref(),
            Some("Found in PATH · pinned as the custom player")
        );
        assert_eq!(
            discovery_note(
                &PlayerChoice::Embedded,
                ExternalPlayer::Mpv,
                Some(&discovered)
            )
            .as_deref(),
            Some("Found in PATH")
        );
        assert_eq!(
            discovery_note(&PlayerChoice::Vlc, ExternalPlayer::Vlc, None),
            None
        );
    }

    #[test]
    fn typed_custom_paths_follow_custom_player_rules() {
        for text in ["", "   ", "mpv", "./mpv", "relative dir/mpv"] {
            assert_eq!(
                custom_choice(text),
                Err(PlayerError::InvalidExecutable),
                "{text:?}"
            );
        }
        let path = std::env::temp_dir().join("播放器 with spaces.exe");
        assert_eq!(
            custom_choice(&format!("  {}  ", path.display())),
            Ok(PlayerChoice::Custom(path))
        );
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
