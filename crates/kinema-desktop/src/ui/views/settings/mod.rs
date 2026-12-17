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
    settings::{MotionChoice, PosterSize, Settings, ThemeChoice},
    ui::primitives::Pressable,
    ui::primitives::button::{Button, ButtonVariant},
    ui::primitives::icon::{Icon, IconName},
    ui::primitives::menu::{Menu, Select, SelectEvent},
    ui::primitives::segmented::{self, Segmented},
    ui::primitives::switch::Switch,
    ui::primitives::text_input::{TextInput, TextInputEvent},
    ui::theme::typography::{self, TextRole, TypeExt, Weight},
    ui::theme::{self, space as s},
};
mod about;
mod accounts;
mod appearance;
#[cfg(all(test, feature = "ui-probe-test"))]
mod interaction_tests;
mod keyboard;
mod opensubtitles;
mod playback;
pub(crate) mod rows;
mod storage;
mod subtitles;
#[cfg(test)]
mod tests;
mod welcome;
pub use welcome::{WelcomeClosed, WelcomeStep};

use crate::ui::blocks::toolbar::Toolbar;
use crate::ui::blocks::window_frame::{self, WindowControls, WindowFrame};
use crate::ui::motion::{Axis, SmoothWheel, interaction::StateFill};
use accounts::*;
use gpui::{prelude::*, *};
use kinema_core::provider::{ProviderId, ProviderPriority};
use kinema_core::sources::{DebridKind, IndexerKind};
use rows::Tone;
use std::collections::HashMap;
use storage::bytes_label;

actions!(settings_window, [NextFocus, PreviousFocus]);
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextFocus, Some("KinemaSettings")),
        KeyBinding::new("shift-tab", PreviousFocus, Some("KinemaSettings")),
        // The welcome sheet traps Tab and handles Esc itself; host-window
        // bindings (main window focus and Back) must not resolve first.
        KeyBinding::new("tab", NoAction, Some("KinemaWelcome")),
        KeyBinding::new("shift-tab", NoAction, Some("KinemaWelcome")),
        KeyBinding::new("escape", NoAction, Some("KinemaWelcome")),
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
        | CoordinatorEvent::DirectPlay { .. } => {}
        CoordinatorEvent::App(event) => {
            if cx.global::<SettingsWindows>().pending_save == Some(event.generation) {
                cx.global_mut::<SettingsWindows>().pending_save = None;
                // This survives closing Settings while a save is in flight.
                if let Some(settings) = &coordinator.read(cx).settings {
                    theme::apply_preferences(settings.theme, settings.reduce_motion, cx);
                }
            }
        }
    })
    .detach();
    let mut previous = coordinator
        .read(cx)
        .settings
        .as_ref()
        .map(|s| (s.theme, s.reduce_motion));
    cx.observe(coordinator, move |coordinator, cx| {
        if cx.global::<SettingsWindows>().pending_save.is_some() {
            return;
        }
        if let Some(settings) = &coordinator.read(cx).settings {
            let preferences = (settings.theme, settings.reduce_motion);
            if previous != Some(preferences) {
                previous = Some(preferences);
                theme::apply_preferences(preferences.0, preferences.1, cx);
            }
        }
    })
    .detach();
    if let Some(settings) = &coordinator.read(cx).settings {
        theme::apply_preferences(settings.theme, settings.reduce_motion, cx);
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
    let account = match destination {
        SettingsDestination::Account(DebridKind::RealDebrid) => Some(Account::RealDebrid),
        SettingsDestination::Account(DebridKind::AllDebrid) => Some(Account::AllDebrid),
        SettingsDestination::Subtitles => Some(Account::OpenSubtitlesKey),
        _ => None,
    };
    if let Some(account) = account
        && let Some(handle) = cx.global::<SettingsWindows>().window
    {
        let _ = handle.update(cx, |view, window, cx| {
            if let Some(focus) = view.account_focus.get(&account) {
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

#[derive(Clone, Copy)]
enum SettingChange {
    Theme(ThemeChoice),
    Poster(PosterSize),
    Motion(MotionChoice),
    ProviderUp(ProviderId),
    ProviderDown(ProviderId),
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
        SettingChange::ProviderUp(id) => settings.metadata_priority.move_up(id),
        SettingChange::ProviderDown(id) => settings.metadata_priority.move_down(id),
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
    account_focus: HashMap<Account, FocusHandle>,
    settings: Settings,
    settings_loaded: bool,
    indexer: Entity<Select<IndexerKind>>,
    debrid: Entity<Select<DebridKind>>,
    limit: Entity<TextInput>,
    /// The Custom limit field is shown (chosen, or the limit is not a preset).
    custom_limit: bool,
    secret: Entity<TextInput>,
    secret_user: Entity<TextInput>,
    players: playback::PlayerScan,
    player_scan_task: Option<Task<()>>,
    /// The open "Other" player file picker; dropping it ignores its answer.
    player_prompt: Option<Task<()>>,
    /// Last OpenSubtitles login test result (allowance), shown under the rows.
    os_note: Option<String>,
    /// The open "Add language" menu.
    language_menu: Option<Entity<Menu>>,
    language_menu_subscription: Option<Subscription>,
    /// Problem marker on the Services sidebar entry (warn or error dot).
    services_attention: Option<Tone>,
    /// About › Licenses is expanded.
    licenses_open: bool,
    editing: Option<Account>,
    status: HashMap<Account, AccountStatus>,
    snapshots: HashMap<Account, Option<CredentialState>>,
    errors: HashMap<&'static str, String>,
    pending: HashMap<u64, Pending>,
    latest_account: HashMap<Account, u64>,
    save_pending: bool,
    fixture: bool,
    subscriptions: Vec<Subscription>,
    scroll: ScrollHandle,
    wheel: SmoothWheel,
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
        let indexer = cx.new(|cx| {
            Select::new(
                settings.indexer,
                vec![
                    (IndexerKind::Torrentio, "Torrentio".into()),
                    (IndexerKind::Peerflix, "Peerflix".into()),
                ],
                cx,
            )
        });
        let debrid = cx.new(|cx| {
            Select::new(
                settings.debrid,
                vec![
                    (DebridKind::RealDebrid, "Real-Debrid".into()),
                    (DebridKind::AllDebrid, "AllDebrid".into()),
                ],
                cx,
            )
        });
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
            input.set_label("Debrid API token", cx);
            input.set_placeholder("New token — stored only in OS secure storage", cx);
            input
        });
        let secret_user = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("OpenSubtitles username", cx);
            input.set_placeholder("Username", cx);
            input
        });
        let subscriptions = vec![
            cx.subscribe(&coordinator, |this, _, event, cx| {
                if let CoordinatorEvent::App(event) = event {
                    this.outcome(event, cx);
                }
            }),
            cx.observe(&coordinator, |this, _, cx| {
                this.sync(cx);
                cx.notify();
            }),
            cx.subscribe(&indexer, |this, _, event, cx| {
                let SelectEvent::Changed(value) = event;
                this.change("Streams", SettingChange::Indexer(*value), cx);
            }),
            cx.subscribe(&debrid, |this, _, event, cx| {
                let SelectEvent::Changed(value) = event;
                this.change("Debrid", SettingChange::Debrid(*value), cx);
            }),
            cx.subscribe(&limit, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted | TextInputEvent::Blurred) {
                    this.apply_limit(cx);
                }
            }),
            cx.subscribe(&secret, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted) {
                    this.submit_secret(cx);
                }
            }),
            cx.subscribe(&secret_user, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted) {
                    this.submit_secret(cx);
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
            account_focus: Account::ALL
                .into_iter()
                .map(|account| (account, cx.focus_handle().tab_stop(true)))
                .collect(),
            settings,
            settings_loaded,
            indexer,
            debrid,
            limit,
            custom_limit,
            secret,
            secret_user,
            players: playback::PlayerScan::default(),
            player_scan_task: None,
            player_prompt: None,
            os_note: None,
            language_menu: None,
            language_menu_subscription: None,
            services_attention: None,
            licenses_open: false,
            editing: None,
            status: HashMap::new(),
            snapshots: HashMap::new(),
            errors: HashMap::new(),
            pending: HashMap::new(),
            latest_account: HashMap::new(),
            save_pending: false,
            fixture: false,
            subscriptions,
            scroll: ScrollHandle::new(),
            wheel: SmoothWheel::new(),
            welcome: None,
            environment: Environment::default(),
            environment_task: None,
            export_prompt: None,
        };
        this.sync(cx);
        this.check_environment(cx);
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
        for account in Account::ALL {
            // OpenSubtitles rows have no coordinator snapshot; see `load_opensubtitles`.
            if account.opensubtitles().is_some() || self.latest_account.contains_key(&account) {
                continue;
            }
            let snapshot = if let Some(provider) = account.provider() {
                state
                    .credentials
                    .iter()
                    .find(|(p, _)| *p == provider)
                    .map(|(_, s)| s)
            } else {
                state.tmdb_credential.as_ref()
            };
            let snapshot = snapshot.cloned();
            if self.snapshots.get(&account) != Some(&snapshot) {
                self.status
                    .insert(account, AccountStatus::snapshot(snapshot.as_ref()));
                self.snapshots.insert(account, snapshot);
            }
        }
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
            self.indexer
                .update(cx, |select, cx| select.set_value(self.settings.indexer, cx));
            self.debrid
                .update(cx, |select, cx| select.set_value(self.settings.debrid, cx));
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
        theme::apply_preferences(self.settings.theme, self.settings.reduce_motion, cx);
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
    #[allow(dead_code, reason = "API for the Services rows, which set it")]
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
        cx.notify();
    }
    /// Phone width: back from a section page to the section list.
    fn back_to_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page_open = false;
        self.sidebar.focus(window, cx);
        cx.notify();
    }
    fn content(&self, compact: bool, cx: &Context<Self>) -> AnyElement {
        let p = *theme::palette(cx);
        let weak = cx.entity().downgrade();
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
                            .text(TextRole::Headline)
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
            Section::Services => self.accounts_section(body.gap(s::S12), p, weak, cx),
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
                    .text(TextRole::Body)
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
        let sidebar_focus = self.sidebar.is_focused(window) && window.last_input_was_keyboard();
        let selected = self.section;
        let attention = self.services_attention();
        let row_height = if compact {
            theme::layout::settings::NAV_ROW_COMPACT
        } else {
            theme::layout::settings::NAV_ROW
        };
        div()
            .id("settings-sidebar")
            .track_focus(&self.sidebar)
            .tab_stop(true)
            .role(Role::TabList)
            .aria_label("Settings sections")
            .h_full()
            .flex_none()
            .py(s::S8)
            .px(s::S8)
            .flex()
            .flex_col()
            .gap(s::S2)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if let Some(section) = this.section.navigate(key) {
                    this.section = section;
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
fn text(value: impl Into<SharedString>, color: Hsla) -> AnyElement {
    div()
        .text_color(color)
        .child(value.into())
        .into_any_element()
}
/// A group of related settings: a raised panel (tone and rim), not a rule.
fn settings_group(p: &theme::Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(s::S8)
        .p(s::S16)
        .rounded(theme::radius::PANEL)
        .bg(p.surface_1)
        .shadow(theme::lighting::rim(p))
}
/// One entry of an ordered list (metadata providers).
fn list_item(p: &theme::Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(s::S8)
        .px(s::S12)
        .py(s::S4)
        .rounded(theme::radius::ROW)
        .bg(p.surface_2)
        .shadow(theme::lighting::rim(p))
}
/// A label/control form row (the welcome sheet and Services).
fn row(label: &'static str, control: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(s::S16)
        .child(div().w(s::S48 * 2. + s::S16).flex_none().child(label))
        .child(
            div()
                .w(theme::layout::settings::CONTROL_WIDTH)
                .flex_none()
                .child(control),
        )
        .into_any_element()
}
impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.welcome.is_some() {
            return self.welcome_sheet(cx);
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
            .text(TextRole::Body);
        if !back {
            let sections = self.sections(compact, window, cx);
            body = body.child(
                sections
                    .when(!list_only, |el| {
                        el.w(theme::layout::settings::SIDEBAR_WIDTH)
                            .bg(p.surface_1)
                            .rounded_bl(corners.bottom_left)
                            .when(!titlebar, |el| el.rounded_tl(corners.top_left))
                    })
                    .when(list_only, |el| el.flex_1().px(s::S12)),
            );
        }
        if !list_only {
            let page_pad = if compact { s::S16 } else { s::S32 };
            body = body.child(
                div()
                    .id("settings-content")
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .on_scroll_wheel(wheel)
                    .child(probe)
                    .px(page_pad)
                    .pt(if compact { s::S16 } else { s::S24 })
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
                    ),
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
                        .text(TextRole::Title)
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
        // Deterministic discovery; fixtures never probe the filesystem.
        let generation = view.players.begin();
        view.players.finish(
            generation,
            crate::player::PlayerDiscovery {
                mpv: Some(crate::player::Discovered {
                    path: "/usr/bin/mpv".into(),
                    source: crate::player::DiscoverySource::Path,
                }),
                vlc: None,
            },
        );
        view.status.insert(Account::Tmdb, AccountStatus::Saved);
        view.status
            .insert(Account::RealDebrid, AccountStatus::Verified);
        view.status
            .insert(Account::AllDebrid, AccountStatus::Missing);
        view.status
            .insert(Account::OpenSubtitlesKey, AccountStatus::Saved);
        view.status
            .insert(Account::OpenSubtitlesLogin, AccountStatus::Missing);
        view
    }
    /// Fixture variant: the login entry card is open.
    pub fn fixture_login_entry(&mut self, cx: &mut Context<Self>) {
        let account = Account::OpenSubtitlesLogin;
        let (label, placeholder, _) = account.entry_text();
        self.secret.update(cx, |input, cx| {
            input.set_label(label, cx);
            input.set_placeholder(placeholder, cx);
        });
        self.editing = Some(account);
    }
    /// Fixture variant: no OpenSubtitles API key yet.
    pub fn fixture_opensubtitles_missing(&mut self) {
        for account in Account::OPENSUBTITLES {
            self.status.insert(account, AccountStatus::Missing);
        }
    }
    /// Offline welcome host with the same fixture statuses as `fixture`.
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
        view.status.insert(Account::Tmdb, AccountStatus::Missing);
        view.status
            .insert(Account::RealDebrid, AccountStatus::Verified);
        view.status
            .insert(Account::AllDebrid, AccountStatus::Missing);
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
    /// Fixture variant: the OS keyring is unavailable for every credential.
    pub fn fixture_keyring_unavailable(&mut self) {
        for account in Account::ALL {
            self.status.insert(account, AccountStatus::Unavailable);
        }
    }
    /// Fixture variant: no saved TMDB token.
    pub fn fixture_tmdb_missing(&mut self) {
        self.status.insert(Account::Tmdb, AccountStatus::Missing);
    }
}
