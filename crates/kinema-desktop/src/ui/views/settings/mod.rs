//! Direct-GPUI Settings window: a sidebar of sections and one page at a time
//! (Services, Playback, Storage, Appearance, Shortcuts, About). Bootstrap calls
//! `install` once with the shared main-window coordinator. No worker, keyring
//! or player is created by this view; filesystem access (player discovery,
//! the libmpv check, the media folder) runs on the background executor.
//!
//! Every list uses the row grid in [`rows`]. At phone width the sidebar is a
//! full-width list, and a section opens full width with Back.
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

use crate::ui::blocks::toolbar::Toolbar;
use crate::ui::blocks::window_frame::{self, WindowControls, WindowFrame};
use crate::ui::motion::interaction::{focus_ring, focus_visible};
use crate::ui::motion::{Axis, SmoothWheel, interaction::StateFill};
use gpui::{prelude::*, *};
use kinema_core::provider::{ProviderId, ProviderPriority};
use kinema_core::sources::{DebridKind, IndexerKind};
use rows::Tone;
use services::{ConnectPanel, OpenSubtitlesPresence, Service};
use std::collections::HashMap;
use storage::bytes_label;

actions!(settings_window, [NextFocus, PreviousFocus]);
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextFocus, Some("KinemaSettings")),
        KeyBinding::new("shift-tab", PreviousFocus, Some("KinemaSettings")),
        // The welcome sheet traps Tab and handles Esc itself; host-window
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
    #[default]
    Services,
    Playback,
    Storage,
    Appearance,
    Shortcuts,
    About,
}
impl Section {
    pub const ALL: [Self; 6] = [
        Self::Services,
        Self::Playback,
        Self::Storage,
        Self::Appearance,
        Self::Shortcuts,
        Self::About,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Services => "Services",
            Self::Playback => "Playback",
            Self::Storage => "Storage",
            Self::Appearance => "Appearance",
            Self::Shortcuts => "Shortcuts",
            Self::About => "About",
        }
    }
    pub fn icon(self) -> IconName {
        match self {
            Self::Services => IconName::Plugs,
            Self::Playback => IconName::MonitorPlay,
            Self::Storage => IconName::Database,
            Self::Appearance => IconName::Appearance,
            Self::Shortcuts => IconName::Keyboard,
            Self::About => IconName::Info,
        }
    }
    fn navigate(self, key: &str) -> Option<Self> {
        let index = Self::ALL.iter().position(|s| *s == self)?;
        segmented::navigate(index, Self::ALL.len(), key).map(|i| Self::ALL[i])
    }
}

#[derive(Default)]
struct SettingsWindows {
    window: Option<WindowHandle<SettingsWindow>>,
    installed: bool,
    pending_save: Option<u64>,
}
impl Global for SettingsWindows {}

/// Subscribe BEFORE submitting commands. Call once with the shared coordinator.
/// Settings close has no quit/session handler; the shared coordinator outlives it.
pub fn install(coordinator: &Entity<AppCoordinator>, cx: &mut App) {
    if !cx.has_global::<SettingsWindows>() {
        cx.set_global(SettingsWindows::default());
    }
    if cx.global::<SettingsWindows>().installed {
        return;
    }
    cx.global_mut::<SettingsWindows>().installed = true;
    bind_keys(cx);
    cx.subscribe(coordinator, |coordinator, event, cx| match event {
        CoordinatorEvent::OpenSettings => open_home(coordinator, cx),
        CoordinatorEvent::OpenSettingsAt(destination) => open_at(coordinator, *destination, cx),
        CoordinatorEvent::About => open(coordinator, Section::About, cx),
        CoordinatorEvent::OpenStreamPicker
        | CoordinatorEvent::OpenWelcome
        | CoordinatorEvent::CredentialCheck(_)
        | CoordinatorEvent::NameCollection
        | CoordinatorEvent::Landed(_)
        | CoordinatorEvent::DirectPlay { .. } => {}
        CoordinatorEvent::App(event) => {
            if cx.global::<SettingsWindows>().pending_save == Some(event.generation) {
                cx.global_mut::<SettingsWindows>().pending_save = None;
                // This survives closing Settings while a save is in flight.
                if let Some(settings) = &coordinator.read(cx).settings {
                    theme::apply_preferences(
                        settings.theme,
                        settings.reduce_motion,
                        settings.input,
                        cx,
                    );
                }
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
        if cx.global::<SettingsWindows>().pending_save.is_some() {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenDecision {
    Activate,
    Create,
}
fn open_decision(existing_window_is_live: bool) -> OpenDecision {
    if existing_window_is_live {
        OpenDecision::Activate
    } else {
        OpenDecision::Create
    }
}

/// The section a destination opens (other modules name destinations, not sections).
fn destination_section(
    destination: crate::controllers::coordinator::SettingsDestination,
) -> Section {
    use crate::controllers::coordinator::SettingsDestination;
    match destination {
        SettingsDestination::General
        | SettingsDestination::Tmdb
        | SettingsDestination::Account(_)
        | SettingsDestination::Subtitles => Section::Services,
        SettingsDestination::Storage => Section::Storage,
        SettingsDestination::Playback => Section::Playback,
    }
}

pub fn open_at(
    coordinator: Entity<AppCoordinator>,
    destination: crate::controllers::coordinator::SettingsDestination,
    cx: &mut App,
) {
    use crate::controllers::coordinator::SettingsDestination;
    open(coordinator, destination_section(destination), cx);
    let service = match destination {
        SettingsDestination::Account(kind) => Some(Service::of_debrid(kind)),
        SettingsDestination::Subtitles => Some(Service::OpenSubtitles),
        SettingsDestination::Tmdb => Some(Service::Tmdb),
        _ => None,
    };
    if let Some(service) = service
        && let Some(handle) = cx.global::<SettingsWindows>().window
    {
        // Focus the row's action (Connect, Fix or ⋯) once it is drawn.
        let _ = handle.update(cx, |view, window, cx| {
            if let Some(focus) = view.service_focus.get(&service) {
                focus.focus(window, cx);
            }
            cx.notify();
        });
    }
}

/// Opens Settings on a section; at phone width the section page is shown.
pub fn open(coordinator: Entity<AppCoordinator>, section: Section, cx: &mut App) {
    open_with(coordinator, section, true, cx);
}

/// Opens Settings without a destination: Services on wide windows, the
/// section list at phone width.
pub fn open_home(coordinator: Entity<AppCoordinator>, cx: &mut App) {
    open_with(coordinator, Section::Services, false, cx);
}

fn open_with(coordinator: Entity<AppCoordinator>, section: Section, page: bool, cx: &mut App) {
    tracing::debug!(section = section.label(), "UI settings window requested");
    if !cx.has_global::<SettingsWindows>() {
        cx.set_global(SettingsWindows::default());
    }
    let handle = cx.global::<SettingsWindows>().window;
    let activated = handle.is_some_and(|handle| {
        handle
            .update(cx, |view, window, cx| {
                view.section = section;
                view.page_open = page;
                view.rescan_players(cx);
                if section == Section::Services {
                    view.load_opensubtitles(cx);
                    view.check_present(cx);
                }
                window.activate_window();
                view.sidebar.focus(window, cx);
                cx.notify();
            })
            .is_ok()
    });
    if open_decision(activated) == OpenDecision::Activate {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(
                theme::layout::settings::WINDOW_WIDTH,
                theme::layout::settings::WINDOW_HEIGHT,
            ),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Kinema Settings".into()),
            ..Default::default()
        }),
        window_min_size: Some(size(
            theme::layout::settings::MIN_WIDTH,
            theme::layout::settings::MIN_HEIGHT,
        )),
        ..Default::default()
    };
    let options = window_frame::client_decorated(options);
    match cx.open_window(options, |window, cx| {
        cx.new(|cx| {
            let mut view = SettingsWindow::new(coordinator, section, window, cx);
            view.page_open = page;
            view
        })
    }) {
        Ok(handle) => cx.global_mut::<SettingsWindows>().window = Some(handle),
        Err(error) => tracing::error!(%error, "Could not open Settings window"),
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
    /// "Search with": this provider goes first in the metadata priority.
    Primary(ProviderId),
    PersonalPicks(bool),
    Indexer(IndexerKind),
    Debrid(DebridKind),
    SubtitleAdd(&'static str),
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

pub struct SettingsWindow {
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
    /// OpenSubtitles presence (read when Services opens).
    opensubtitles: OpenSubtitlesPresence,
    players: playback::PlayerScan,
    player_scan_task: Option<Task<()>>,
    /// The open "Other" player file picker; dropping it ignores its answer.
    player_prompt: Option<Task<()>>,
    /// The open "Add language" menu.
    language_menu: Option<Entity<Menu>>,
    language_menu_subscription: Option<Subscription>,
    /// Problem marker on the Services sidebar entry (warn or error dot).
    services_attention: Option<Tone>,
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
    /// The section list scrolls when a short window cannot hold it.
    sidebar_scroll: ScrollHandle,
    /// The page's tab stop where it has static rows to scroll with keys.
    page_focus: FocusHandle,
    /// Set when this view hosts the welcome sheet instead of the Settings window.
    welcome: Option<welcome::Welcome>,
    environment: Environment,
    /// Dropping it cancels a check, so a replaced or closed view never applies it.
    environment_task: Option<Task<()>>,
    /// The open export save prompt, owned so closing Settings drops it.
    export_prompt: Option<Task<()>>,
}
impl SettingsWindow {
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
                CoordinatorEvent::CredentialCheck(_) => {
                    this.refresh_attention(cx);
                    cx.notify();
                }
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
            cx.subscribe(&secret, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted) {
                    this.submit_connect(true, cx);
                }
            }),
            cx.subscribe(&password, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted) {
                    this.submit_connect(true, cx);
                }
            }),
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
            services_attention: None,
            licenses_open: false,
            errors: HashMap::new(),
            pending: HashMap::new(),
            save_pending: false,
            fixture: false,
            fixture_commands: 0,
            subscriptions,
            scroll: ScrollHandle::new(),
            wheel: SmoothWheel::new(),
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
        // (the welcome sheet shows no OpenSubtitles row).
        if !welcome {
            this.load_opensubtitles(cx);
            this.sidebar.focus(window, cx);
        }
        this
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
        self.refresh_attention(cx);
        // Presence can arrive after Services opened (the first snapshot).
        if self.section == Section::Services || self.welcome.is_some() {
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
            if cx.has_global::<SettingsWindows>() {
                cx.global_mut::<SettingsWindows>().pending_save = Some(g);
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
            self.refresh_attention(cx);
            if self.section == Section::Services || self.welcome.is_some() {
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
                        self.refresh_attention(cx);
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
    /// Applies the Custom limit field (and the welcome's limit field).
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
    /// The Services sidebar entry shows a dot in this tone (`Warn` or
    /// `Error`), or none. Services sets it whenever its banner would show.
    pub(crate) fn set_services_attention(&mut self, tone: Option<Tone>, cx: &mut Context<Self>) {
        let tone = tone.filter(|tone| matches!(tone, Tone::Warn | Tone::Error));
        if self.services_attention != tone {
            self.services_attention = tone;
            cx.notify();
        }
    }
    pub(crate) fn services_attention(&self) -> Option<Tone> {
        self.services_attention
    }
    /// Shows `section` (on phones: opens its page).
    fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        if self.section != section {
            self.scroll.set_offset(Point::default());
        }
        self.section = section;
        self.page_open = true;
        if section == Section::Services {
            self.check_present(cx);
        }
        cx.notify();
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
        if self.section != Section::About {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(s::S8)
                    .mb(s::S16)
                    .child(
                        div()
                            .text_at(TextRole::Headline, &m)
                            .weight(Weight::Bold)
                            .child(self.section.label()),
                    )
                    .when(self.section == Section::Shortcuts, |el| {
                        el.child(rows::info(
                            "shortcuts-info",
                            "shortcuts",
                            keyboard::INTRO.into(),
                            &p,
                        ))
                    }),
            );
        }
        body = match self.section {
            Section::Services => self.services(body, compact, cx),
            Section::Playback => self.playback(body, p, compact, cx),
            Section::Shortcuts => self.shortcuts(body, compact, &p),
            Section::Storage => self.storage(body, p, cx),
            Section::Appearance => self.appearance(body, p, compact, cx),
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
    /// The section list: the sidebar, or at phone width the whole page.
    fn sections(&self, compact: bool, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = *theme::palette(cx);
        let sidebar_focus =
            crate::ui::motion::interaction::focus_visible(&self.sidebar, window, cx);
        let selected = self.section;
        let tv = theme::metrics(cx).density == Density::Tv;
        let attention = self.services_attention();
        let row_height = nav_row_height(compact, &theme::metrics(cx));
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
                let dot = (section == Section::Services)
                    .then_some(attention)
                    .flatten();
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
                    .child(div().flex_1().min_w_0().truncate().child(section.label()))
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

/// Space kept clear around the window's content: the TV overscan-safe inset,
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
impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.welcome.is_some() {
            return self.welcome_sheet(window, cx);
        }
        let p = *theme::palette(cx);
        let m = theme::metrics(cx);
        let _ = self.subscriptions.len(); // Own all subscriptions for the view lifetime.
        let compact = theme::layout::window_class(window).is_compact();
        let list_only = compact && !self.page_open;
        let back = compact && self.page_open;
        let wheel = self.wheel.listener(&self.scroll, Axis::Y, window, cx);
        let probe = self.wheel.probe(&self.scroll);
        let corners = window_frame::frame_corners(window, cx);
        let titlebar = window_frame::frame_kind(window, cx).header_is_titlebar();
        let back_button = |id: &'static str, cx: &mut Context<Self>| {
            Button::icon_button(id, IconName::ChevronLeft, "Back to Settings")
                .on_click(cx.listener(|this, _, window, cx| this.back_to_sections(window, cx)))
        };
        let mut body = div()
            .key_context("KinemaSettings")
            .on_action(|_: &NextFocus, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousFocus, window, cx| window.focus_prev(cx))
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .text_color(p.ink_1)
            .font_family(typography::UI_FAMILY)
            .text_at(TextRole::Body, &m);
        let safe = overscan(&m);
        if !back {
            let sections = self.sections(compact, window, cx);
            body = body.child(
                sections
                    .when(!list_only, |el| {
                        el.w(theme::layout::settings::SIDEBAR_WIDTH + safe.x)
                            .pl(s::S8.max(safe.x))
                            .py(s::S8.max(safe.y))
                            .bg(p.surface_1)
                            .rounded_bl(corners.bottom_left)
                            .when(!titlebar, |el| el.rounded_tl(corners.top_left))
                    })
                    .when(list_only, |el| el.flex_1().px(s::S12.max(safe.x))),
            );
        }
        if !list_only {
            let page_pad = if compact { s::S16 } else { s::S32 };
            // Pages of static rows have nothing to focus, so the page itself
            // takes a tab stop and scrolls with the arrows.
            let keys = matches!(self.section, Section::Shortcuts | Section::About);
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
                .px(page_pad)
                .pr(page_pad.max(safe.x))
                .pt(if compact { s::S16 } else { s::S24 }.max(safe.y))
                .pb(theme::layout::settings::PAGE_PAD_BOTTOM)
                // Without a title bar row, Back leads the page itself.
                .when(back && !titlebar, |el| {
                    el.child(
                        div()
                            .mb(s::S8)
                            .child(back_button("settings-back-inline", cx)),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .max_w(theme::layout::settings::PAGE_MAX_WIDTH)
                        .child(self.content(compact, cx)),
                );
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
        // With client decorations the title bar is a header row of its own:
        // the window name (or Back and the section on phones), the drag
        // region and the window controls.
        let header = titlebar.then(|| {
            let title = if back {
                self.section.label()
            } else {
                "Settings"
            };
            let leading = div()
                .flex()
                .items_center()
                .gap(s::S8)
                .when(back, |el| el.child(back_button("settings-back", cx)))
                .child(
                    div()
                        .text_at(TextRole::Title, &m)
                        .weight(Weight::Semibold)
                        .child(title),
                );
            div().relative().flex_none().h(m.toolbar_height()).child(
                Toolbar::new()
                    .leading(leading)
                    .window_controls(WindowControls::new()),
            )
        });
        WindowFrame::new()
            .child(
                window_frame::rounded_to_frame(div(), corners)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(p.canvas)
                    .children(header)
                    .child(body),
            )
            .into_any_element()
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
impl SettingsWindow {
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
        self.refresh_attention(cx);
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
    /// Offline welcome host: TMDB not connected, Real-Debrid connected.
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
        if let Some(welcome) = &mut view.welcome {
            welcome.step = step;
        }
        view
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
