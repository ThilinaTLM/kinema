//! Action labels of the Detail page: the one source of the words on its
//! buttons, menus, tooltips and accessible names (hero, season header,
//! episode cards and their menus).
//!
//! Rules (docs/architecture/ui.md, "Action labels"): a visible label is a
//! verb of one or two words plus, at most, the episode code it acts on. The
//! surrounding page supplies the context, so the season action reads
//! **Mark watched**, not "Mark Season 1 as watched"; the full wording goes in
//! the accessible name and tooltip. Counts and timestamps are never part of
//! a label: they are a quiet caption or the overline beside it.
use crate::ui::blocks::watched_toggle::WatchedLabels;
use kinema_core::watch_progress::Tally;

pub(super) const PLAY: &str = "Play";
pub(super) const RESUME: &str = "Resume";
pub(super) const EPISODES: &str = "Episodes";
pub(super) const CHOOSE_STREAM: &str = "Choose stream";
pub(super) const MARK_WATCHED: &str = "Mark watched";
pub(super) const MARK_UNWATCHED: &str = "Mark unwatched";
pub(super) const WATCHED: &str = "Watched";
pub(super) const ADD_TO_LIBRARY: &str = "Add to Library";
pub(super) const REMOVE_FROM_LIBRARY: &str = "Remove from Library";
/// The season commands on an episode's menu, where the menu's own subject
/// is the episode.
pub(super) const MARK_SEASON_WATCHED: &str = "Mark season watched";
pub(super) const MARK_SEASON_UNWATCHED: &str = "Mark season unwatched";
pub(super) const PLAY_FROM_BEGINNING: &str = "Play from beginning";
pub(super) const CLEAR_PROGRESS: &str = "Clear saved progress";
pub(super) const COPY_EPISODE_TITLE: &str = "Copy episode title";
pub(super) const COPY_EPISODE_NUMBER: &str = "Copy episode number";

/// The hero's watched toggle, for movies and series alike: the state word
/// once everything is watched, the action otherwise. Progress is a separate
/// caption ([`watched_caption`]).
pub(super) const HERO_WATCHED: WatchedLabels = WatchedLabels {
    none: MARK_WATCHED,
    partial: MARK_WATCHED,
    all: WATCHED,
};

/// `S1 E3`.
pub(super) fn episode_code(season: u32, episode: u32) -> String {
    format!("S{season} E{episode}")
}

/// What the hero's primary button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Primary {
    /// Open the stream list (movie), or a blocked Play.
    Play,
    /// Resume the saved position: the movie, or an episode.
    Resume {
        episode: Option<(u32, u32)>,
        at: String,
    },
    /// Play the next episode.
    Continue(u32, u32),
    /// Scroll to the episode list.
    Episodes,
}

/// A visible label and the accessible name / tooltip that spells it out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActionLabel {
    pub label: String,
    pub name: String,
}

pub(super) fn primary(action: &Primary) -> ActionLabel {
    let same = |label: String| ActionLabel {
        name: label.clone(),
        label,
    };
    match action {
        Primary::Play => same(PLAY.to_owned()),
        Primary::Episodes => same(EPISODES.to_owned()),
        Primary::Continue(s, e) => same(format!("Continue {}", episode_code(*s, *e))),
        Primary::Resume { episode: None, at } => ActionLabel {
            label: RESUME.to_owned(),
            name: format!("{RESUME} from {at}"),
        },
        Primary::Resume {
            episode: Some((s, e)),
            at,
        } => {
            let label = format!("{RESUME} {}", episode_code(*s, *e));
            ActionLabel {
                name: format!("{label} from {at}"),
                label,
            }
        }
    }
}

/// The accent overline above the hero title: the kind, and where a saved
/// position stops (`Movie · Stopped at 24:18`). The episode to continue is
/// already on the primary button, so it is not repeated here.
pub(super) fn overline(series: bool, stopped_at: Option<&str>) -> String {
    let kind = if series { "Series" } else { "Movie" };
    match stopped_at {
        Some(at) => format!("{kind} \u{b7} Stopped at {at}"),
        None => kind.to_owned(),
    }
}

/// Mark/unmark one title or episode (hero menu, episode mark and menu, and
/// the Browse poster menu).
pub(crate) fn mark(watched_now: bool) -> &'static str {
    if watched_now {
        MARK_UNWATCHED
    } else {
        MARK_WATCHED
    }
}

/// The season action under the season tabs: `Mark watched` (or unwatched,
/// once every episode is watched), named in full for assistive tech.
pub(super) fn season_action(season: &str, all_watched: bool) -> ActionLabel {
    let (label, verb) = if all_watched {
        (MARK_UNWATCHED, "unwatched")
    } else {
        (MARK_WATCHED, "watched")
    };
    ActionLabel {
        label: label.to_owned(),
        name: format!("Mark {season} as {verb}"),
    }
}

/// IMDb's episode list for one season of a series. Specials (season 0) have
/// no stable IMDb season page, so they get none.
pub(super) fn imdb_season_url(series: &str, season: u32) -> Option<String> {
    (season > 0).then(|| format!("https://www.imdb.com/title/{series}/episodes/?season={season}"))
}

/// Label and accessible name of the season's IMDb link.
pub(super) const IMDB: &str = "IMDb";

pub(super) fn imdb_season_name(season: &str) -> String {
    format!("Open {season} on IMDb")
}

/// The quiet caption beside the series watched toggle (`3 of 12 watched`),
/// once anything is watched.
pub(super) fn watched_caption(tally: Tally) -> Option<String> {
    (tally.watched > 0 && tally.total > 0).then(|| {
        format!(
            "{} of {} watched",
            tally.watched.min(tally.total),
            tally.total
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;

    #[test]
    fn primary_labels_are_short_and_names_spell_them_out() {
        let label = |p: Primary| primary(&p);
        assert_eq!(label(Primary::Play).label, "Play");
        assert_eq!(label(Primary::Episodes).label, "Episodes");
        let next = label(Primary::Continue(1, 3));
        assert_eq!(
            (next.label.as_str(), next.name.as_str()),
            ("Continue S1 E3", "Continue S1 E3")
        );
        let movie = label(Primary::Resume {
            episode: None,
            at: "24:18".into(),
        });
        assert_eq!(movie.label, "Resume");
        assert_eq!(movie.name, "Resume from 24:18");
        let episode = label(Primary::Resume {
            episode: Some((2, 5)),
            at: "1:02:03".into(),
        });
        assert_eq!(episode.label, "Resume S2 E5");
        assert_eq!(episode.name, "Resume S2 E5 from 1:02:03");
    }

    #[test]
    fn labels_never_carry_counts_timestamps_or_ellipses() {
        let all = [
            primary(&Primary::Resume {
                episode: Some((1, 2)),
                at: "3:04".into(),
            })
            .label,
            season_action("Season 1", false).label,
            season_action("Season 1", true).label,
            mark(true).to_owned(),
            mark(false).to_owned(),
            HERO_WATCHED.none.to_owned(),
            HERO_WATCHED.partial.to_owned(),
            HERO_WATCHED.all.to_owned(),
            CHOOSE_STREAM.to_owned(),
        ];
        for label in all {
            assert!(!label.contains(':') && !label.contains(" of "), "{label}");
            assert!(!label.ends_with('\u{2026}') && !label.ends_with("..."));
            assert!(label.split_whitespace().count() <= 3, "{label}");
        }
    }

    #[test]
    fn season_action_keeps_the_season_in_its_name() {
        let watch = season_action("Season 1", false);
        assert_eq!(watch.label, "Mark watched");
        assert_eq!(watch.name, "Mark Season 1 as watched");
        let unwatch = season_action("Specials", true);
        assert_eq!(unwatch.label, "Mark unwatched");
        assert_eq!(unwatch.name, "Mark Specials as unwatched");
    }

    #[test]
    fn imdb_season_links_skip_specials() {
        assert_eq!(
            imdb_season_url("tt1520211", 5).as_deref(),
            Some("https://www.imdb.com/title/tt1520211/episodes/?season=5")
        );
        assert_eq!(imdb_season_url("tt1520211", 0), None);
        assert_eq!(imdb_season_name("Season 5"), "Open Season 5 on IMDb");
    }

    #[test]
    fn overline_and_caption() {
        assert_eq!(overline(true, None), "Series");
        assert_eq!(
            overline(false, Some("24:18")),
            "Movie \u{b7} Stopped at 24:18"
        );
        let tally = |watched, total| Tally { watched, total };
        assert_eq!(watched_caption(tally(0, 12)), None);
        assert_eq!(
            watched_caption(tally(3, 12)).as_deref(),
            Some("3 of 12 watched")
        );
        assert_eq!(
            watched_caption(tally(14, 12)).as_deref(),
            Some("12 of 12 watched")
        );
        assert_eq!(mark(false), "Mark watched");
        assert_eq!(episode_code(10, 2), "S10 E2");
    }
}
