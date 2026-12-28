//! The Settings page of the main window: a sidebar of sections and one section
//! at a time, grouped by what the user wants to do (see [`Section`]).
//! Bootstrap calls `install` once with the shared main-window coordinator; the
//! main window hosts the page, its header and Back. No worker, keyring or
//! player is created by this view; filesystem access (player discovery, the
//! libmpv check, the media folder) runs on the background executor.
//!
//! Every list uses the rows in [`rows`]. At phone width the sidebar is a
//! full-width list, and Back leads from a section to that list.
use crate::controllers::coordinator::{AppCoordinator, CoordinatorEvent};
use crate::{
    app::{AppAction, AppOutcome, CredentialState},
    credentials::SecretString,
    player::PlayerChoice,
    settings::{InputChoice, MotionChoice, PosterSize, Settings, ThemeChoice},
    ui::primitives::Pressable,
    ui::primitives::button::{Button, ButtonVariant},
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::menu::Menu,
    ui::primitives::segmented::{self, Segmented},
    ui::primitives::switch::Switch,
    ui::primitives::text_input::{TextInput, TextInputEvent},
    ui::theme::typography::{self, TextRole, TypeExt, Weight},
    ui::theme::{self, Density, Metrics, metrics::Inset, space as s},
};
mod about;
mod appearance;
#[cfg(all(test, feature = "ui-probe-test"))]
mod interaction_tests;
mod keyboard;
mod playback;
pub(crate) mod rows;
mod services;
mod storage;
mod subtitles;
#[cfg(test)]
mod tests;
mod welcome;
pub use welcome::{WelcomeClosed, WelcomeStep};

use crate::ui::blocks::window_frame;
use crate::ui::motion::interaction::{focus_ring, focus_visible};
use crate::ui::motion::{Axis, FocusReveal, SmoothWheel, interaction::StateFill};
use gpui::{prelude::*, *};
use kinema_core::provider::{ProviderId, ProviderPriority};
use kinema_core::sources::{DebridKind, IndexerKind};
use rows::Tone;
use services::{ConnectPanel, OpenSubtitlesPresence, Service};
use std::collections::HashMap;
use storage::bytes_label;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        // A sheet traps Tab and handles Esc itself; host-window
        // bindings (main window focus and Back) must not resolve first.
        KeyBinding::new("tab", NoAction, Some("KinemaSheet")),
        KeyBinding::new("shift-tab", NoAction, Some("KinemaSheet")),
        KeyBinding::new("escape", NoAction, Some("KinemaSheet")),
    ]);
}

/// A result computed off the UI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Check<T> {
    #[default]
    Checking,
    Done(T),
}
/// Local facts Settings and the welcome show: whether libmpv loads, and where
/// managed media lives. Resolved by `check_environment` on the background executor.
#[derive(Default)]
pub(super) struct Environment {
    pub(super) libmpv: Check<Result<(), kinema_mpv::PlaybackFailure>>,
    pub(super) media_dir: Check<Option<std::path::PathBuf>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    /// Debrid accounts and where the stream list comes from.
    #[default]
    Streaming,
    /// Where titles come from: Cinemeta, TMDB, suggestions.
    Catalog,
    /// The player and its shortcuts.
    Playback,
    /// Languages and OpenSubtitles.
    Subtitles,
    Storage,
    Appearance,
    About,
}
impl Section {
    pub const ALL: [Self; 7] = [
        Self::Streaming,
        Self::Catalog,
        Self::Playback,
        Self::Subtitles,
        Self::Storage,
        Self::Appearance,
        Self::About,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Streaming => "Streaming",
            Self::Catalog => "Catalog",
            Self::Playback => "Playback",
            Self::Subtitles => "Subtitles",
            Self::Storage => "Storage",
            Self::Appearance => "Appearance",
            Self::About => "About",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Self::Streaming => IconName::Plugs,
            Self::Catalog => IconName::Film,
            Self::Playback => IconName::MonitorPlay,
            Self::Subtitles => IconName::Subtitles,
            Self::Storage => IconName::Database,
            Self::Appearance => IconName::Appearance,
            Self::About => IconName::Info,
        }
    }
    /// The line under the headline (About starts with the app card instead).
    fn lead(self) -> Option<&'static str> {
        Some(match self {
            Self::Streaming => "Where Kinema finds streams, and the account that plays them.",
            Self::Catalog => "Titles, artwork and suggestions.",
            Self::Playback => "What opens when you press Play.",
            Self::Subtitles => "The languages you want, and where to search for more.",
            Self::Storage => "Kinema downloads a stream while you watch it.",
            Self::Appearance => "Changes apply right away.",
            Self::About => return None,
        })
    }
    /// The services set up in this section; their problems mark its entry.
    fn services(self) -> &'static [Service] {
        match self {
            Self::Streaming => &[Service::RealDebrid, Service::AllDebrid],
            Self::Catalog => &[Service::Tmdb],
            Self::Subtitles => &[Service::OpenSubtitles],
            Self::Playback | Self::Storage | Self::Appearance | Self::About => &[],
        }
    }
    fn navigate(self, key: &str) -> Option<Self> {
        let index = Self::ALL.iter().position(|s| *s == self)?;
        segmented::navigate(index, Self::ALL.len(), key).map(|i| Self::ALL[i])
    }
}

#[derive(Default)]
struct SettingsState {
    installed: bool,
    pending_save: Option<u64>,
}
impl Global for SettingsState {}

/// Subscribe BEFORE submitting commands. Call once with the shared coordinator.
/// Theme changes and save outcomes are followed here, so they survive leaving
/// the page; the main window opens it (`main_window::settings`).
pub fn install(coordinator: &Entity<AppCoordinator>, cx: &mut App) {
    if !cx.has_global::<SettingsState>() {
        cx.set_global(SettingsState::default());
    }
    if cx.global::<SettingsState>().installed {
        return;
    }
    cx.global_mut::<SettingsState>().installed = true;
    bind_keys(cx);
    cx.subscribe(coordinator, |coordinator, event, cx| {
        if let CoordinatorEvent::App(event) = event
            && cx.global::<SettingsState>().pending_save == Some(event.generation)
        {
            cx.global_mut::<SettingsState>().pending_save = None;
            // This survives leaving Settings while a save is in flight.
            if let Some(settings) = &coordinator.read(cx).settings {
                theme::apply_preferences(
                    settings.theme,
                    settings.reduce_motion,
                    settings.input,
                    cx,
                );
            }
        }
    })
    .detach();
    let mut previous = coordinator
        .read(cx)
        .settings
        .as_ref()
        .map(|s| (s.theme, s.reduce_motion, s.input));
    cx.observe(coordinator, move |coordinator, cx| {
        if cx.global::<SettingsState>().pending_save.is_some() {
            return;
        }
        if let Some(settings) = &coordinator.read(cx).settings {
            let preferences = (settings.theme, settings.reduce_motion, settings.input);
            if previous != Some(preferences) {
                previous = Some(preferences);
                theme::apply_preferences(preferences.0, preferences.1, preferences.2, cx);
            }
        }
    })
    .detach();
    if let Some(settings) = &coordinator.read(cx).settings {
        theme::apply_preferences(settings.theme, settings.reduce_motion, settings.input, cx);
    }
    // Defer so this can also be installed while MainWindow is being built.
    cx.defer(|cx| {
        for handle in cx.windows() {
            let _ = handle.update(cx, |_, window, _| {
                theme::observe_appearance(window).detach()
            });
        }
    });
}

/// The section a destination opens (other modules name destinations, not sections).
fn destination_section(
    destination: crate::controllers::coordinator::SettingsDestination,
) -> Section {
    use crate::controllers::coordinator::SettingsDestination;
    match destination {
        SettingsDestination::General | SettingsDestination::Account(_) => Section::Streaming,
        SettingsDestination::Tmdb => Section::Catalog,
        SettingsDestination::Subtitles => Section::Subtitles,
        SettingsDestination::Storage => Section::Storage,
        SettingsDestination::Playback => Section::Playback,
    }
}

/// A command this view issued and waits for.
#[derive(Clone, Copy, Debug)]
enum Pending {
    Save(&'static str),
    /// A connect-panel save of `target` for `service`.
    Connect {
        service: Service,
        target: crate::app::CredentialTarget,
    },
    /// Disconnect or Sign out.
    Remove(Service),
    Cleanup,
    OpenSubtitlesLoad,
}

#[derive(Clone, Copy)]
enum SettingChange {
    Theme(ThemeChoice),
    Poster(PosterSize),
    Motion(MotionChoice),
    Input(InputChoice),
    /// Main catalog: this provider goes first in the metadata priority.
    Primary(ProviderId),
    PersonalPicks(bool),
    Indexer(IndexerKind),
    Debrid(DebridKind),
    SubtitleAdd(&'static str),
    /// The welcome's one language: listed first, the others stay after it.
    SubtitleFirst(&'static str),
    SubtitleRemove(&'static str),
    SubtitleUp(&'static str),
    SubtitleDown(&'static str),
    /// Drag and drop: move a language to a rank (0-based, clamped).
    SubtitleMove(&'static str, usize),
    /// A limit preset, in GB (binary: GiB).
    LimitGb(u64),
}
fn apply_change(settings: &mut Settings, change: SettingChange) {
    match change {
        SettingChange::Theme(v) => settings.theme = v,
        SettingChange::Poster(v) => settings.poster_size = v,
        SettingChange::Motion(v) => settings.reduce_motion = v,
        SettingChange::Input(v) => settings.input = v,
        SettingChange::Primary(id) => {
            let priority = &mut settings.metadata_priority;
            for _ in 0..priority.order().len() {
                if priority.order().first() == Some(&id) {
                    break;
                }
                priority.move_up(id);
            }
        }
        SettingChange::PersonalPicks(on) => settings.personal_picks = on,
        SettingChange::Indexer(v) => settings.indexer = v,
        SettingChange::Debrid(v) => settings.debrid = v,
        SettingChange::SubtitleAdd(code) => {
            settings.subtitle_languages.add(code);
        }
        SettingChange::SubtitleFirst(code) => {
            settings.subtitle_languages.add(code);
            apply_change(settings, SettingChange::SubtitleMove(code, 0));
        }
        SettingChange::SubtitleRemove(code) => {
            settings.subtitle_languages.remove(code);
        }
        SettingChange::SubtitleUp(code) => {
            settings.subtitle_languages.move_up(code);
        }
        SettingChange::SubtitleDown(code) => {
            settings.subtitle_languages.move_down(code);
        }
        SettingChange::SubtitleMove(code, to) => {
            let languages = &mut settings.subtitle_languages;
            // Each step moves one place; the loop ends at `to` or an edge.
            while let Some(at) = languages.codes().iter().position(|c| *c == code) {
                let moved = match at.cmp(&to) {
                    std::cmp::Ordering::Greater => languages.move_up(code),
                    std::cmp::Ordering::Less => languages.move_down(code),
                    std::cmp::Ordering::Equal => false,
                };
                if !moved {
                    break;
                }
            }
        }
        SettingChange::LimitGb(gb) => {
            if let Some(bytes) = storage::gb_bytes(gb) {
                settings.media_limit_bytes = bytes;
            }
        }
    }
}

pub struct SettingsView {
    coordinator: Entity<AppCoordinator>,
    section: Section,
    /// Phone width: whether the section page (with Back) or the section list shows.
    page_open: bool,
    sidebar: FocusHandle,
    /// The action of each service row (Connect, Fix or ⋯); destinations focus it.
    service_focus: HashMap<Service, FocusHandle>,
    settings: Settings,
    settings_loaded: bool,
    limit: Entity<TextInput>,
    /// The Custom limit field is shown (chosen, or the limit is not a preset).
    custom_limit: bool,
    /// The connect panel's fields: the pasted token or key, and the
    /// optional OpenSubtitles login. Cleared on success, cancel or change.
    secret: Entity<TextInput>,
    username: Entity<TextInput>,
    password: Entity<TextInput>,
    /// The open connect panel, if any.
    connect: Option<ConnectPanel>,
    /// The open ⋯ menu of a service row.
    service_menu: Option<(Service, Entity<Menu>, Subscription)>,
    /// OpenSubtitles presence (read when Settings opens).
    opensubtitles: OpenSubtitlesPresence,
    players: playback::PlayerScan,
    player_scan_task: Option<Task<()>>,
    /// The open "Other" player file picker; dropping it ignores its answer.
    player_prompt: Option<Task<()>>,
    /// The open "Add language" menu.
    language_menu: Option<Entity<Menu>>,
    language_menu_subscription: Option<Subscription>,
    /// Playback › Player shortcuts is expanded.
    shortcuts_open: bool,
    /// About › Licenses is expanded.
    licenses_open: bool,
    errors: HashMap<&'static str, String>,
    pending: HashMap<u64, Pending>,
    save_pending: bool,
    fixture: bool,
    /// Offline (fixture) command counter.
    fixture_commands: u64,
    subscriptions: Vec<Subscription>,
    scroll: ScrollHandle,
    wheel: SmoothWheel,
    /// Scrolls a newly focused control into view.
    focus_reveal: FocusReveal,
    /// The section list scrolls when a short window cannot hold it.
    sidebar_scroll: ScrollHandle,
    /// The page's tab stop where it has static rows to scroll with keys.
    page_focus: FocusHandle,
    /// Takes focus on the next frame (its control is not on screen yet).
    pending_focus: Option<FocusHandle>,
    /// Set when this view is the welcome page instead of the Settings page.
    welcome: Option<welcome::Welcome>,
    environment: Environment,
    /// Dropping it cancels a check, so a replaced or closed view never applies it.
    environment_task: Option<Task<()>>,
    /// The open export save prompt, owned so closing Settings drops it.
    export_prompt: Option<Task<()>>,
}
impl SettingsView {
    pub fn new(
        coordinator: Entity<AppCoordinator>,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::build(coordinator, section, false, window, cx);
        this.rescan_players(cx);
        this
    }
    fn build(
        coordinator: Entity<AppCoordinator>,
        section: Section,
        welcome: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = coordinator.read(cx).settings.clone().unwrap_or_default();
        let limit = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("Storage limit in GB", cx);
            input.set_text(
                storage::whole_gb(settings.media_limit_bytes).to_string(),
                cx,
            );
            input
        });
        let secret = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_secret(true, cx);
            input.set_label("API token", cx);
            input
        });
        let username = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("OpenSubtitles username (optional)", cx);
            input.set_placeholder("Username (optional)", cx);
            input
        });
        let password = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_secret(true, cx);
            input.set_label("OpenSubtitles password", cx);
            input.set_placeholder("Password", cx);
            input
        });
        let subscriptions = vec![
            cx.subscribe(&coordinator, |this, _, event, cx| match event {
                CoordinatorEvent::App(event) => this.outcome(event, cx),
                CoordinatorEvent::CredentialCheck(_) => cx.notify(),
                _ => {}
            }),
            cx.observe(&coordinator, |this, _, cx| {
                this.sync(cx);
                cx.notify();
            }),
            cx.subscribe(&limit, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted | TextInputEvent::Blurred) {
                    this.apply_limit(cx);
                }
            }),
            cx.subscribe_in(&secret, window, Self::connect_field),
            cx.subscribe_in(&username, window, Self::connect_username),
            cx.subscribe_in(&password, window, Self::connect_field),
            theme::observe_appearance(window),
        ];
        let settings_loaded = coordinator.read(cx).settings.is_some();
        let custom_limit = storage::limit_preset(settings.media_limit_bytes).is_none();
        let mut this = Self {
            coordinator,
            section,
            page_open: true,
            sidebar: cx.focus_handle().tab_stop(true),
            service_focus: Service::ALL
                .into_iter()
                .map(|service| (service, cx.focus_handle().tab_stop(true)))
                .collect(),
            settings,
            settings_loaded,
            limit,
            custom_limit,
            secret,
            username,
            password,
            connect: None,
            service_menu: None,
            opensubtitles: OpenSubtitlesPresence::default(),
            players: playback::PlayerScan::default(),
            player_scan_task: None,
            player_prompt: None,
            language_menu: None,
            language_menu_subscription: None,
            shortcuts_open: false,
            pending_focus: None,
            licenses_open: false,
            errors: HashMap::new(),
            pending: HashMap::new(),
            save_pending: false,
            fixture: false,
            fixture_commands: 0,
            subscriptions,
            scroll: ScrollHandle::new(),
            wheel: SmoothWheel::new(),
            focus_reveal: FocusReveal::default(),
            sidebar_scroll: ScrollHandle::new(),
            page_focus: cx.focus_handle().tab_stop(true),
            welcome: None,
            environment: Environment::default(),
            environment_task: None,
            export_prompt: None,
        };
        this.sync(cx);
        this.check_environment(cx);
        // OpenSubtitles presence is read when Settings opens, never at startup
        // (the welcome page shows no OpenSubtitles row).
        if !welcome {
            this.load_opensubtitles(cx);
            this.sidebar.focus(window, cx);
        }
        this
    }
    /// The connect panel's fields: Enter connects, Esc closes the panel (the
    /// field consumes the key, so it never reaches Back).
    fn connect_field(
        &mut self,
        _: &Entity<TextInput>,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextInputEvent::Submitted => self.submit_connect(true, cx),
            TextInputEvent::Cancelled if self.welcome.is_some() => {
                self.welcome_back(cx);
            }
            TextInputEvent::Cancelled => {
                self.go_back(window, cx);
            }
            _ => {}
        }
    }
    /// Enter in the username keeps the form open for the password.
    fn connect_username(
        &mut self,
        input: &Entity<TextInput>,
        event: &TextInputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, TextInputEvent::Cancelled) {
            self.connect_field(input, event, window, cx);
        }
    }
    /// Probe libmpv and resolve the media folder off the UI thread.
    pub(super) fn check_environment(&mut self, cx: &mut Context<Self>) {
        self.environment = Environment::default();
        let check = cx.background_executor().spawn(async {
            let libmpv = kinema_mpv::probe_library();
            let media_dir = crate::paths::AppPaths::resolve()
                .ok()
                .map(|paths| paths.cache.join("media"));
            (libmpv, media_dir)
        });
        self.environment_task = Some(cx.spawn(async move |this, cx| {
            let (libmpv, media_dir) = check.await;
            if let Err(failure) = libmpv {
                tracing::info!(code = failure.code(), "libmpv check failed");
            }
            let _ = this.update(cx, |this, cx| {
                this.environment = Environment {
                    libmpv: Check::Done(libmpv),
                    media_dir: Check::Done(media_dir),
                };
                this.environment_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn sync(&mut self, cx: &mut Context<Self>) {
        let state = self.coordinator.read(cx);
        if !self.save_pending
            && let Some(settings) = state.settings.clone()
        {
            self.settings = settings;
            if !self.settings_loaded {
                self.settings_loaded = true;
                self.custom_limit =
                    storage::limit_preset(self.settings.media_limit_bytes).is_none();
                self.limit.update(cx, |input, cx| {
                    input.set_text(
                        storage::whole_gb(self.settings.media_limit_bytes).to_string(),
                        cx,
                    )
                });
            }
        }
        // Presence can arrive after the page opened (the first snapshot).
        if !self.section.services().is_empty() || self.welcome.is_some() {
            self.check_present(cx);
        }
    }
    fn show_error(&mut self, field: &'static str, message: String) -> Option<String> {
        tracing::warn!(field, message, "UI settings error displayed");
        self.errors.insert(field, message)
    }
    fn change(&mut self, field: &'static str, change: SettingChange, cx: &mut Context<Self>) {
        apply_change(&mut self.settings, change);
        self.save(field, cx);
    }
    fn save(&mut self, field: &'static str, cx: &mut Context<Self>) {
        tracing::debug!(field, "UI settings save requested");
        self.errors.remove(field);
        if !self.settings_loaded && !self.fixture {
            self.show_error(
                field,
                "Settings are still loading or unavailable; no settings were saved.".into(),
            );
            cx.notify();
            return;
        }
        theme::apply_preferences(
            self.settings.theme,
            self.settings.reduce_motion,
            self.settings.input,
            cx,
        );
        if self.fixture {
            cx.notify();
            return;
        }
        // Submit every change immediately, even if this window is about to
        // close. The coordinator/worker owns completion; this view only accepts
        // its latest save's outcome (older durable snapshots remain authoritative
        // in the coordinator until a newer save actually completes).
        if let Some(g) = self.coordinator.update(cx, |state, cx| {
            state.command(AppAction::SaveSettings(self.settings.clone()), cx)
        }) {
            self.pending
                .retain(|_, pending| !matches!(pending, Pending::Save(_)));
            self.pending.insert(g, Pending::Save(field));
            self.save_pending = true;
            if cx.has_global::<SettingsState>() {
                cx.global_mut::<SettingsState>().pending_save = Some(g);
            }
        } else {
            self.show_error(
                field,
                "Application service unavailable or busy. Retry this change.".into(),
            );
        }
        cx.notify();
    }
    /// A worker answer: OpenSubtitles presence follows every credential
    /// outcome; the rest only answers commands this view issued.
    pub(super) fn outcome(&mut self, event: &crate::app::AppEvent, cx: &mut Context<Self>) {
        let before = self.opensubtitles;
        self.opensubtitles.apply(&event.outcome);
        if self.opensubtitles != before {
            if !self.section.services().is_empty() || self.welcome.is_some() {
                self.check_present(cx);
            }
            cx.notify();
        }
        let Some(pending) = self.pending.remove(&event.generation) else {
            return;
        };
        tracing::debug!(generation = event.generation, "UI settings result received");
        let failure = match &event.outcome {
            AppOutcome::Failed { message } | AppOutcome::SettingsWarning { message, .. } => {
                Some(message.clone())
            }
            AppOutcome::Busy { label } => Some(format!("Busy: {label}")),
            AppOutcome::CredentialFailed { failure, .. } => Some(failure.to_string()),
            _ => None,
        };
        match pending {
            Pending::Save(field) => {
                self.save_pending = false;
                if let Some(message) = failure {
                    self.show_error(field, message);
                }
                // Reconcile the preview with the accepted snapshot. Durability
                // warnings carry the newly replaced settings and are not rolled
                // back; rejected saves restore the last accepted appearance.
                self.sync(cx);
                theme::apply_preferences(
                    self.settings.theme,
                    self.settings.reduce_motion,
                    self.settings.input,
                    cx,
                );
            }
            Pending::Connect { service, target } => {
                self.connect_outcome(event.generation, service, target, &event.outcome, cx)
            }
            Pending::Remove(service) => {
                if let Some(message) = failure {
                    self.show_error(service.name(), message);
                }
            }
            Pending::OpenSubtitlesLoad => {
                if let Some(message) = failure {
                    use crate::credentials::CredentialError;
                    let storage = [CredentialError::Unavailable, CredentialError::AccessDenied]
                        .iter()
                        .any(|error| error.to_string() == message);
                    if storage {
                        // Unreadable is not "not connected": the row says Unavailable.
                        let unavailable = services::Presence::Unavailable;
                        self.opensubtitles = OpenSubtitlesPresence {
                            key: unavailable,
                            login: unavailable,
                        };
                    } else {
                        self.show_error(Service::OpenSubtitles.name(), message);
                    }
                }
            }
            Pending::Cleanup => {
                if let Some(message) = failure {
                    self.show_error("Cleanup", message);
                } else {
                    tracing::debug!("UI settings cleanup completed");
                    let message = match &event.outcome {
                        AppOutcome::Cleaned { bytes, .. } => format!(
                            "Freed {}. Active/protected files were kept; original local files are never removed.",
                            bytes_label(*bytes)
                        ),
                        _ => "Cleanup completed.".into(),
                    };
                    self.errors.insert("Cleanup", message);
                }
            }
        }
        cx.notify();
    }
    fn apply_player(&mut self, choice: PlayerChoice, cx: &mut Context<Self>) {
        if crate::player::validate_choice(&choice).is_err() {
            self.show_error("Player", playback::UNUSABLE_PLAYER.into());
            cx.notify();
            return;
        }
        self.errors.remove("Player");
        if self.settings.player == choice {
            cx.notify();
            return;
        }
        self.settings.player = choice;
        self.save("Player", cx);
    }
    /// Applies the Custom limit field.
    fn apply_limit(&mut self, cx: &mut Context<Self>) {
        let Some(bytes) = storage::parse_limit(self.limit.read(cx).text()) else {
            self.show_error("Cache limit", "Enter a whole number of GB above 0.".into());
            cx.notify();
            return;
        };
        self.errors.remove("Cache limit");
        if bytes == self.settings.media_limit_bytes {
            cx.notify();
            return;
        }
        self.settings.media_limit_bytes = bytes;
        self.save("Cache limit", cx);
    }
    /// Shows `section` (on phones: opens its page).
    fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.section != section {
            self.scroll.set_offset(Point::default());
        }
        self.section = section;
        self.page_open = true;
        if !section.services().is_empty() {
            self.check_present(cx);
        }
        cx.notify();
    }
    /// Opens on `section`; on phones its page, not the list.
    pub(crate) fn show(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.select_section(section, cx);
        self.sidebar.focus(window, cx);
    }
    /// Asked for again while open: look for players and sign-ins once more.
    pub(crate) fn revisit(&mut self, cx: &mut Context<Self>) {
        self.rescan_players(cx);
        self.load_opensubtitles(cx);
    }
    /// Shows a destination, with focus on the row it names.
    pub(crate) fn show_destination(
        &mut self,
        destination: crate::controllers::coordinator::SettingsDestination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::controllers::coordinator::SettingsDestination;
        self.show(destination_section(destination), window, cx);
        let service = match destination {
            SettingsDestination::Account(kind) => Service::of_debrid(kind),
            SettingsDestination::Subtitles => Service::OpenSubtitles,
            SettingsDestination::Tmdb => Service::Tmdb,
            SettingsDestination::General
            | SettingsDestination::Storage
            | SettingsDestination::Playback => return,
        };
        // The row's action: Connect, Fix or ⋯.
        if let Some(focus) = self.service_focus.get(&service) {
            focus.focus(window, cx);
        }
    }
    /// Opened without a destination: phones start on the section list.
    pub(crate) fn show_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page_open = false;
        self.sidebar.focus(window, cx);
        cx.notify();
    }
    /// Back inside the page: closes an open connect panel, then on phones
    /// returns to the section list. `false` when there is nothing left to
    /// close and Back leaves Settings.
    pub(crate) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.connect.is_some() {
            self.close_connect(cx);
            self.sidebar.focus(window, cx);
            return true;
        }
        if self.on_section_page(window) {
            self.back_to_sections(window, cx);
            return true;
        }
        false
    }
    /// Phone width: a section is open in place of the section list.
    pub(crate) fn on_section_page(&self, window: &Window) -> bool {
        self.page_open && theme::layout::window_class(window).is_compact()
    }
    /// The header's title: the open section where it replaces the list.
    pub(crate) fn title(&self, window: &Window) -> &'static str {
        if self.on_section_page(window) {
            self.section.label()
        } else {
            "Settings"
        }
    }
    /// How far the page has scrolled below the header.
    pub(crate) fn scrolled_under_header(&self) -> Pixels {
        (-self.scroll.offset().y).max(Pixels::ZERO)
    }
    /// Phone width: back from a section page to the section list.
    fn back_to_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page_open = false;
        self.sidebar.focus(window, cx);
        cx.notify();
    }
    fn content(&self, compact: bool, cx: &Context<Self>) -> AnyElement {
        let m = theme::metrics(cx);
        let p = *theme::palette(cx);
        let mut body = div().flex().flex_col();
        if let Some(lead) = self.section.lead() {
            // On phones the header already names the section.
            if !compact {
                body = body.child(
                    div()
                        .mb(s::S4)
                        .text_at(TextRole::Headline, &m)
                        .weight(Weight::Bold)
                        .child(self.section.label()),
                );
            }
            body = body.child(
                div()
                    .text_at(TextRole::Body, &m)
                    .text_color(p.ink_2)
                    .child(lead),
            );
        }
        body = match self.section {
            Section::Streaming => self.streaming(body, compact, cx),
            Section::Catalog => self.catalog(body, compact, cx),
            Section::Playback => self.playback(body, p, compact, cx),
            Section::Subtitles => self.subtitles(body, compact, cx),
            Section::Storage => self.storage(body, p, cx),
            Section::Appearance => self.appearance(body, p, cx),
            Section::About => self.about(body, p, cx),
        };
        let mut errors: Vec<_> = self.errors.iter().collect();
        errors.sort();
        for (field, message) in errors {
            body = body.child(
                div()
                    .mt(s::S12)
                    .text_at(TextRole::Body, &m)
                    .text_color(if *field == "Cleanup" { p.ink_2 } else { p.err })
                    .child(message.clone()),
            );
        }
        if self.save_pending {
            body = body.child(div().mt(s::S12).child(text("Saving…", p.ink_3)));
        }
        body.into_any_element()
    }
    /// What `section` is set to, in a few words (the phone list).
    fn summary(&self, section: Section, cx: &App) -> SharedString {
        match section {
            Section::Streaming | Section::Catalog => self.services_summary(section, cx),
            Section::Playback => self.player_name(),
            Section::Subtitles => self
                .settings
                .subtitle_languages
                .codes()
                .iter()
                .map(|code| kinema_core::subtitle_languages::display_name(code))
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
            Section::Storage => self.usage_summary(cx),
            Section::Appearance => match self.settings.theme {
                ThemeChoice::Dark => "Dark theme".into(),
                ThemeChoice::Light => "Light theme".into(),
                ThemeChoice::System => "Follows your system's theme".into(),
            },
            Section::About => "Version, licenses, setup guide".into(),
        }
    }
    /// The section list: the sidebar, or at phone width the whole page.
    fn sections(&self, compact: bool, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = *theme::palette(cx);
        let sidebar_focus =
            crate::ui::motion::interaction::focus_visible(&self.sidebar, window, cx);
        let selected = self.section;
        let tv = theme::metrics(cx).density == Density::Tv;
        let m = theme::metrics(cx);
        let row_height = nav_row_height(compact, &m);
        div()
            .id("settings-sidebar")
            .track_focus(&self.sidebar)
            .tab_stop(true)
            .role(Role::TabList)
            .aria_label("Settings sections")
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll)
            .flex_none()
            .py(s::S8)
            .px(s::S8)
            .flex()
            .flex_col()
            .gap(s::S2)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                // A remote has no Tab: at TV density, right enters the page.
                if key == "right" && tv && !compact {
                    window.focus_next(cx);
                    cx.stop_propagation();
                } else if let Some(section) = this.section.navigate(key) {
                    this.section = section;
                    this.scroll.set_offset(Point::default());
                    this.check_present(cx);
                    this.sidebar_scroll.scroll_to_item(section as usize);
                    cx.stop_propagation();
                    cx.notify();
                } else if matches!(key, "enter" | "space") {
                    this.select_section(this.section, cx);
                    cx.stop_propagation();
                }
            }))
            .children(Section::ALL.into_iter().map(|section| {
                // On the phone list nothing is "current": every entry opens a page.
                let current = section == selected && !compact;
                let dot = self.attention(section, cx);
                let summary = compact.then(|| self.summary(section, cx));
                let name: SharedString = match dot {
                    Some(Tone::Error) => format!("{}, has a problem", section.label()).into(),
                    Some(_) => format!("{}, needs attention", section.label()).into(),
                    None => section.label().into(),
                };
                Pressable::new(("settings-section", section as usize), Role::Tab)
                    .name(name)
                    .selected(section == selected)
                    .tab_stop(false)
                    .show_ring(section == selected && sidebar_focus)
                    .when_some(summary.clone(), |el, summary| el.aria_description(summary))
                    .fill(if current {
                        StateFill::fixed(p.surface_3)
                    } else {
                        StateFill::hover(transparent_black(), p.surface_2)
                    })
                    .h(row_height)
                    .flex_none()
                    .px(s::S12)
                    .flex()
                    .items_center()
                    .gap(s::S12)
                    .rounded(theme::radius::CONTROL)
                    .text_color(if current { p.ink_1 } else { p.ink_2 })
                    .weight(Weight::Semibold)
                    .when(current, |el| el.shadow(theme::lighting::rim(&p)))
                    .child(
                        Icon::new(section.icon())
                            .size(theme::layout::settings::NAV_ICON)
                            .color(if current { p.ink_1 } else { p.ink_2 }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(section.label()))
                            .children(summary.map(|summary| {
                                div()
                                    .truncate()
                                    .text_at(TextRole::BodySm, &m)
                                    .weight(Weight::Regular)
                                    .text_color(p.ink_3)
                                    .child(summary)
                            })),
                    )
                    .children(dot.map(|tone| {
                        div()
                            .flex_none()
                            .size(theme::layout::settings::STATUS_DOT)
                            .rounded(theme::radius::PILL)
                            .bg(if tone == Tone::Error { p.err } else { p.warn })
                    }))
                    .when(compact, |el| {
                        el.child(Icon::new(IconName::ChevronRight).color(p.ink_3))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_section(section, cx);
                        this.sidebar.focus(window, cx);
                    }))
            }))
    }
}
/// Sidebar entry height: the desktop row, grown to the density's target.
fn nav_row_height(compact: bool, m: &Metrics) -> Pixels {
    let row = if compact {
        theme::layout::settings::NAV_ROW_COMPACT
    } else {
        theme::layout::settings::NAV_ROW
    };
    row.max(m.min_target)
}

/// Space kept clear around the page's content: the TV overscan-safe inset,
/// and nothing at the other densities (their paddings are the view's own).
pub(crate) fn overscan(m: &Metrics) -> Inset {
    if m.density == Density::Tv {
        m.page_inset
    } else {
        Inset {
            x: Pixels::ZERO,
            y: Pixels::ZERO,
        }
    }
}

/// Where a key moves a static page: `offset` is the (non-positive) scroll
/// offset, `max` the scrollable extent. `None` for other keys.
fn page_key_offset(key: &str, offset: Pixels, page: Pixels, max: Pixels) -> Option<Pixels> {
    let target = match key {
        "up" => offset + s::S48,
        "down" => offset - s::S48,
        "pageup" => offset + page,
        "pagedown" => offset - page,
        "home" => Pixels::ZERO,
        "end" => -max,
        _ => return None,
    };
    Some(target.clamp(-max, Pixels::ZERO))
}

fn text(value: impl Into<SharedString>, color: Hsla) -> AnyElement {
    div()
        .text_color(color)
        .child(value.into())
        .into_any_element()
}
impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(focus) = self.pending_focus.take() {
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
        if self.welcome.is_some() {
            return self.welcome_page(window, cx);
        }
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let _ = self.subscriptions.len(); // Own all subscriptions for the view lifetime.
        let compact = theme::layout::window_class(window).is_compact();
        let list_only = compact && !self.page_open;
        let wheel = self.wheel.listener(&self.scroll, Axis::Y, window, cx);
        let probe = self.wheel.probe(&self.scroll);
        let corners = window_frame::frame_corners(window, cx);
        let mut body = div()
            .size_full()
            .flex()
            .text_color(p.ink_1)
            .font_family(typography::UI_FAMILY)
            .text_at(TextRole::Body, &m);
        let safe = overscan(&m);
        if list_only || !compact {
            let sections = self.sections(compact, window, cx);
            body = body.child(
                sections
                    .when(!list_only, |el| {
                        el.w(theme::layout::settings::SIDEBAR_WIDTH + safe.x)
                            .pl(s::S8.max(safe.x))
                            .pb(s::S8.max(safe.y))
                            .bg(p.surface_1)
                            .rounded_bl(corners.bottom_left)
                    })
                    .when(list_only, |el| el.flex_1().px(s::S12.max(safe.x))),
            );
        }
        if !list_only {
            let page_pad = if compact { s::S16 } else { s::S32 };
            // Long static content has nothing to focus, so the page itself
            // takes a tab stop and scrolls with the arrows.
            let keys = self.section == Section::About
                || (self.section == Section::Playback && self.shortcuts_open);
            let ring = keys && focus_visible(&self.page_focus, window, cx);
            let tv = m.density == Density::Tv;
            let page = div()
                .id("settings-content")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .on_scroll_wheel(wheel)
                .when(keys, |el| {
                    el.role(Role::ScrollView)
                        .aria_label(self.section.label())
                        .track_focus(&self.page_focus)
                        .tab_stop(true)
                })
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if key == "left" && tv && !compact {
                        this.sidebar.focus(window, cx);
                    } else if tv && !keys && matches!(key, "up" | "down") {
                        // A remote has no Tab: up and down walk the controls.
                        if key == "down" {
                            window.focus_next(cx);
                        } else {
                            window.focus_prev(cx);
                        }
                    } else {
                        let scroll = &this.scroll;
                        let mut offset = scroll.offset();
                        let target = page_key_offset(
                            key,
                            offset.y,
                            scroll.bounds().size.height,
                            scroll.max_offset().y,
                        );
                        let Some(y) = target.filter(|_| keys) else {
                            return;
                        };
                        offset.y = y;
                        scroll.set_offset(offset);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(probe)
                .child(self.focus_reveal.start())
                .px(page_pad)
                .pr(page_pad.max(safe.x))
                .pt(if compact { s::S16 } else { s::S24 })
                .pb(theme::layout::settings::PAGE_PAD_BOTTOM)
                .child(
                    div()
                        .w_full()
                        .max_w(theme::layout::settings::PAGE_MAX_WIDTH)
                        .child(self.content(compact, cx)),
                )
                .child(self.focus_reveal.end(&self.scroll));
            body = body.child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .child(page)
                    .when(ring, |el| {
                        // Half the overscan inset keeps the ring on screen.
                        el.child(
                            div()
                                .absolute()
                                .top(safe.y / 2.)
                                .bottom(safe.y / 2.)
                                .left_0()
                                .right(safe.x / 2.)
                                .child(focus_ring(&p, &m, Pixels::ZERO)),
                        )
                    }),
            );
        }
        body.into_any_element()
    }
}

/// The credential states of the Services fixtures (the mockup's states).
#[cfg(feature = "ui-probe")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixtureServices {
    /// TMDB, Real-Debrid (in use) and OpenSubtitles connected, with account details.
    Ready,
    /// Nothing connected.
    Fresh,
    /// Real-Debrid's token was rejected.
    Rejected,
    /// The keyring is unavailable.
    Keyring,
}

#[cfg(feature = "ui-probe")]
impl SettingsView {
    /// Offline seam: coordinator must also be a fixture; no secure store access.
    pub fn fixture(
        coordinator: Entity<AppCoordinator>,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let mut view = Self::build(coordinator, section, false, window, cx);
        view.fixture = true;
        view.fixture_environment(Ok(()));
        view.fixture_players();
        view.fixture_services(FixtureServices::Ready, cx);
        view
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn focus_secret(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.secret.read(cx).focus_handle(cx);
        focus.focus(window, cx);
    }
    #[cfg(all(test, feature = "ui-probe-test"))]
    pub(crate) fn connect_open(&self) -> bool {
        self.connect.is_some()
    }
    /// Deterministic discovery; fixtures never probe the filesystem.
    fn fixture_players(&mut self) {
        let generation = self.players.begin();
        self.players.finish(
            generation,
            crate::player::PlayerDiscovery {
                mpv: Some(crate::player::Discovered {
                    path: "/usr/bin/mpv".into(),
                    source: crate::player::DiscoverySource::Path,
                }),
                vlc: None,
            },
        );
    }
    /// Seeds presence and cached checks for every service.
    pub fn fixture_services(&mut self, state: FixtureServices, cx: &mut Context<Self>) {
        use crate::app::{CredentialFailure, CredentialTarget as T, OpenSubtitlesAllowance};
        use crate::controllers::coordinator::CredentialCheck as C;
        use crate::providers::AccountInfo;
        use services::Presence;
        let account = |name: &str, premium_until: Option<u64>| {
            C::Verified(crate::app::VerifiedAccount {
                account: AccountInfo {
                    username: Some(name.into()),
                    premium_until,
                },
                allowance: None,
            })
        };
        // 2027-03-15 and 2027-01-20, UTC.
        let (march_2027, january_2027) = (1_805_068_800, 1_800_403_200);
        let present = crate::app::CredentialState::Present;
        let missing = crate::app::CredentialState::Missing;
        let unavailable =
            crate::app::CredentialState::Unavailable("secure storage is unavailable".into());
        let (tmdb, rd, ad, os) = match state {
            FixtureServices::Ready | FixtureServices::Rejected => (
                present.clone(),
                present.clone(),
                missing.clone(),
                Presence::Present,
            ),
            FixtureServices::Fresh => {
                (missing.clone(), missing.clone(), missing, Presence::Missing)
            }
            FixtureServices::Keyring => (
                unavailable.clone(),
                unavailable.clone(),
                unavailable,
                Presence::Unavailable,
            ),
        };
        let rd_check = if state == FixtureServices::Rejected {
            C::Failed(CredentialFailure::Rejected(T::Debrid(
                DebridKind::RealDebrid,
            )))
        } else {
            account("tlm", Some(march_2027))
        };
        let checks = match state {
            FixtureServices::Ready | FixtureServices::Rejected => vec![
                (T::Tmdb, C::Verified(Default::default())),
                (T::Debrid(DebridKind::RealDebrid), rd_check),
                (
                    T::Debrid(DebridKind::AllDebrid),
                    account("tlm", Some(january_2027)),
                ),
                (
                    T::OpenSubtitlesLogin,
                    C::Verified(crate::app::VerifiedAccount {
                        account: AccountInfo {
                            username: Some("tlm".into()),
                            premium_until: None,
                        },
                        allowance: Some(OpenSubtitlesAllowance {
                            remaining: Some(18),
                            allowed: Some(20),
                        }),
                    }),
                ),
            ],
            FixtureServices::Fresh | FixtureServices::Keyring => Vec::new(),
        };
        self.opensubtitles = OpenSubtitlesPresence { key: os, login: os };
        self.coordinator.update(cx, |c, _| {
            c.tmdb_credential = Some(tmdb);
            c.credentials = vec![(DebridKind::RealDebrid, rd), (DebridKind::AllDebrid, ad)];
            for target in T::ALL {
                c.fixture_credential_check(target, None);
            }
            for (target, check) in checks {
                c.fixture_credential_check(target, Some(check));
            }
            if let Some(settings) = &mut c.settings {
                settings.debrid = DebridKind::RealDebrid;
            }
        });
        self.settings.debrid = DebridKind::RealDebrid;
        cx.notify();
    }
    /// Fixture variant: the connect panel of `service` is open, optionally
    /// after its pasted token was rejected.
    pub fn fixture_connect(&mut self, service_key: &str, rejected: bool, cx: &mut Context<Self>) {
        let service = match service_key {
            "tmdb" => Service::Tmdb,
            "ad" => Service::AllDebrid,
            "os" => Service::OpenSubtitles,
            _ => Service::RealDebrid,
        };
        self.open_connect(service, None, cx);
        if rejected {
            self.secret
                .update(cx, |input, cx| input.set_text("fixture-not-a-token", cx));
            self.secret
                .update(cx, |input, cx| input.set_invalid(true, cx));
            if let Some(panel) = &mut self.connect {
                panel.error = services::connect_error(
                    service,
                    service.target(),
                    crate::app::CredentialFailure::Rejected(service.target()),
                )
                .map(Into::into);
            }
        }
        cx.notify();
    }
    /// Offline welcome page: TMDB not connected, Real-Debrid connected.
    pub fn welcome_fixture(
        coordinator: Entity<AppCoordinator>,
        step: WelcomeStep,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        bind_keys(cx);
        let mut view = Self::welcome(coordinator, window, cx);
        view.fixture = true;
        view.fixture_environment(Ok(()));
        view.fixture_players();
        view.fixture_services(FixtureServices::Ready, cx);
        view.coordinator.update(cx, |c, _| {
            c.tmdb_credential = Some(crate::app::CredentialState::Missing);
        });
        view.welcome_go(step, cx);
        view
    }
    /// Fixture variant: Player shortcuts is expanded.
    pub fn fixture_shortcuts(&mut self) {
        self.shortcuts_open = true;
    }
    /// Fixture variant: replaces the machine's libmpv result; never probes.
    pub fn fixture_environment(&mut self, libmpv: Result<(), kinema_mpv::PlaybackFailure>) {
        self.environment_task = None;
        self.environment = Environment {
            libmpv: Check::Done(libmpv),
            media_dir: Check::Done(Some(std::path::PathBuf::from(
                "<cache>/kinema/media (fixture)",
            ))),
        };
    }
}
