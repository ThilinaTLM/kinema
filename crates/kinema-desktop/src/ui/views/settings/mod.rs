//! Direct-GPUI Settings/About. Bootstrap calls `install` once with the shared
//! main-window coordinator. No worker, keyring or player is created by this view; the
//! only filesystem access is external player discovery on the background executor.
use crate::controllers::coordinator::{AppCoordinator, CoordinatorEvent};
use crate::{
    app::{AppAction, AppOutcome, CredentialState},
    credentials::SecretString,
    player::PlayerChoice,
    settings::{MotionChoice, PosterSize, Settings, ThemeChoice},
    ui::primitives::Pressable,
    ui::primitives::button::Button,
    ui::primitives::icon::IconName,
    ui::primitives::menu::{Select, SelectEvent},
    ui::primitives::segmented::{self, Segmented},
    ui::primitives::switch::Switch,
    ui::primitives::text_input::{TextInput, TextInputEvent},
    ui::theme::typography::{self, TextRole, TypeExt, Weight},
    ui::theme::{self, space as s},
};
mod about;
mod accounts;
mod appearance;
mod general;
#[cfg(all(test, feature = "ui-probe-test"))]
mod interaction_tests;
mod keyboard;
mod opensubtitles;
mod playback;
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
    General,
    Accounts,
    Playback,
    KeyboardMouse,
    Storage,
    Appearance,
    About,
}
impl Section {
    pub const ALL: [Self; 7] = [
        Self::General,
        Self::Accounts,
        Self::Playback,
        Self::KeyboardMouse,
        Self::Storage,
        Self::Appearance,
        Self::About,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Accounts => "Accounts",
            Self::Playback => "Playback",
            Self::KeyboardMouse => "Keyboard & Mouse",
            Self::Storage => "Storage",
            Self::Appearance => "Appearance",
            Self::About => "About",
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
        CoordinatorEvent::OpenSettings => open(coordinator, Section::General, cx),
        CoordinatorEvent::OpenSettingsAt(destination) => open_at(coordinator, *destination, cx),
        CoordinatorEvent::About => open(coordinator, Section::About, cx),
        CoordinatorEvent::OpenStreamPicker
        | CoordinatorEvent::OpenWelcome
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

pub fn open_at(
    coordinator: Entity<AppCoordinator>,
    destination: crate::controllers::coordinator::SettingsDestination,
    cx: &mut App,
) {
    use crate::controllers::coordinator::SettingsDestination;
    let section = match destination {
        SettingsDestination::General => Section::General,
        SettingsDestination::Account(_) | SettingsDestination::Subtitles => Section::Accounts,
        SettingsDestination::Storage => Section::Storage,
        SettingsDestination::Playback => Section::Playback,
    };
    open(coordinator, section, cx);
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

pub fn open(coordinator: Entity<AppCoordinator>, section: Section, cx: &mut App) {
    tracing::debug!(section = section.label(), "UI settings window requested");
    if !cx.has_global::<SettingsWindows>() {
        cx.set_global(SettingsWindows::default());
    }
    let handle = cx.global::<SettingsWindows>().window;
    let activated = handle.is_some_and(|handle| {
        handle
            .update(cx, |view, window, cx| {
                view.section = section;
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
        cx.new(|cx| SettingsWindow::new(coordinator, section, window, cx))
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
    }
}

pub struct SettingsWindow {
    coordinator: Entity<AppCoordinator>,
    section: Section,
    sidebar: FocusHandle,
    account_focus: HashMap<Account, FocusHandle>,
    settings: Settings,
    settings_loaded: bool,
    indexer: Entity<Select<IndexerKind>>,
    debrid: Entity<Select<DebridKind>>,
    limit: Entity<TextInput>,
    secret: Entity<TextInput>,
    secret_user: Entity<TextInput>,
    custom_player: Entity<TextInput>,
    players: playback::PlayerScan,
    player_scan_task: Option<Task<()>>,
    /// Last OpenSubtitles login test result (allowance), shown under the rows.
    os_note: Option<String>,
    language_add: Option<Entity<Select<subtitles::LanguageChoice>>>,
    /// The list the add menu was built for; it is rebuilt when the list changes.
    language_add_for: Option<kinema_core::subtitle_languages::SubtitleLanguages>,
    language_add_subscription: Option<Subscription>,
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
            input.set_label("Media cache limit (GB)", cx);
            input.set_text(
                (settings.media_limit_bytes / 1024 / 1024 / 1024).to_string(),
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
        let custom_player = cx.new(|cx| {
            let mut input = TextInput::new(window, cx);
            input.set_label("Custom player path", cx);
            input.set_placeholder("Absolute path to a player executable", cx);
            if let PlayerChoice::Custom(path) = &settings.player {
                input.set_text(path.to_string_lossy(), cx);
            }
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
            cx.subscribe(&custom_player, |this, _, event, cx| {
                if matches!(event, TextInputEvent::Submitted) {
                    this.apply_custom_player(cx);
                }
            }),
            theme::observe_appearance(window),
        ];
        let settings_loaded = coordinator.read(cx).settings.is_some();
        let mut this = Self {
            coordinator,
            section,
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
            secret,
            secret_user,
            custom_player,
            players: playback::PlayerScan::default(),
            player_scan_task: None,
            os_note: None,
            language_add: None,
            language_add_for: None,
            language_add_subscription: None,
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
                self.limit.update(cx, |input, cx| {
                    input.set_text(
                        (self.settings.media_limit_bytes / 1024 / 1024 / 1024).to_string(),
                        cx,
                    )
                });
                if let PlayerChoice::Custom(path) = &self.settings.player {
                    let path = path.to_string_lossy().into_owned();
                    self.custom_player
                        .update(cx, |input, cx| input.set_text(path, cx));
                }
            }
            self.indexer
                .update(cx, |select, cx| select.set_value(self.settings.indexer, cx));
            self.debrid
                .update(cx, |select, cx| select.set_value(self.settings.debrid, cx));
        }
        if self.language_add_for.as_ref() != Some(&self.settings.subtitle_languages) {
            self.rebuild_language_add(cx);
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
        if let Err(error) = crate::player::validate_choice(&choice) {
            self.show_error("Player", error.to_string());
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
    fn apply_limit(&mut self, cx: &mut Context<Self>) {
        let bytes = self
            .limit
            .read(cx)
            .text()
            .parse::<u64>()
            .ok()
            .and_then(|v| v.checked_mul(1024 * 1024 * 1024))
            .filter(|v| *v > 0);
        let Some(bytes) = bytes else {
            self.show_error(
                "Cache limit",
                "Enter a positive whole number of GiB.".into(),
            );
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
    fn content(&self, cx: &Context<Self>) -> AnyElement {
        let p = *theme::palette(cx);
        let weak = cx.entity().downgrade();
        let mut body = div().flex().flex_col().gap(s::S24).child(
            div()
                .text(TextRole::Headline)
                .weight(Weight::Semibold)
                .child(self.section.label()),
        );
        body = match self.section {
            Section::General => self.general(body, p, weak, cx),
            Section::Accounts => self.accounts_section(body, p, weak, cx),
            Section::Playback => self.playback(body, p, weak, cx),
            Section::KeyboardMouse => self.keyboard_mouse(body, p),
            Section::Storage => self.storage(body, p, weak, cx),
            Section::Appearance => self.appearance(body, p, weak, cx),
            Section::About => self.about(body, p),
        };
        for (field, message) in &self.errors {
            body = body.child(
                div()
                    .text(TextRole::BodySm)
                    .text_color(if *field == "Cleanup" { p.ink_2 } else { p.err })
                    .child(format!("{field}: {message}")),
            );
        }
        if self.save_pending {
            body = body.child(text("Applying settings…", p.ink_3));
        }
        body.into_any_element()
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
/// One entry of an ordered list (providers, subtitle languages).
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
        let sidebar_focus = self.sidebar.is_focused(window) && window.last_input_was_keyboard();
        let _ = self.subscriptions.len(); // Own all subscriptions for the view lifetime.
        let selected = self.section;
        let wheel = self.wheel.listener(&self.scroll, Axis::Y, window, cx);
        let probe = self.wheel.probe(&self.scroll);
        let corners = window_frame::frame_corners(window, cx);
        let titlebar = window_frame::frame_kind(window, cx).header_is_titlebar();
        let body = div()
            .key_context("KinemaSettings")
            .on_action(|_: &NextFocus, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousFocus, window, cx| window.focus_prev(cx))
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .text_color(p.ink_1)
            .font_family(typography::UI_FAMILY)
            .text(TextRole::Body)
            .child(
                div()
                    .id("settings-sidebar")
                    .track_focus(&self.sidebar)
                    .tab_stop(true)
                    .role(Role::TabList)
                    .aria_label("Settings sections")
                    .w(s::S48 * 3. + s::S32)
                    .h_full()
                    .flex_none()
                    .py(s::S16)
                    .px(s::S8)
                    .flex()
                    .flex_col()
                    .gap(s::S2)
                    .bg(p.surface_1)
                    .rounded_bl(corners.bottom_left)
                    .when(!titlebar, |el| el.rounded_tl(corners.top_left))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        if let Some(section) = this.section.navigate(&event.keystroke.key) {
                            this.section = section;
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .children(Section::ALL.into_iter().map(|section| {
                        let current = section == selected;
                        Pressable::new(("settings-section", section as usize), Role::Tab)
                            .name(section.label())
                            .selected(current)
                            .tab_stop(false)
                            .show_ring(current && sidebar_focus)
                            .fill(if current {
                                StateFill::fixed(p.surface_3)
                            } else {
                                StateFill::hover(transparent_black(), p.surface_2)
                            })
                            .h(m.row)
                            .px(s::S12)
                            .flex()
                            .items_center()
                            .rounded(theme::radius::ROW)
                            .when(current, |el| {
                                el.weight(Weight::Semibold).child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .top(theme::layout::controls::LIST_MARKER_INSET)
                                        .bottom(theme::layout::controls::LIST_MARKER_INSET)
                                        .w(theme::layout::controls::LIST_MARKER)
                                        .rounded(theme::radius::PILL)
                                        .bg(p.accent)
                                        .shadow(theme::lighting::marker(&p)),
                                )
                            })
                            .child(section.label())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.section = section;
                                this.sidebar.focus(window, cx);
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div()
                    .id("settings-content")
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .on_scroll_wheel(wheel)
                    .child(probe)
                    .p(s::S32)
                    .child(self.content(cx)),
            );
        // With client decorations the title bar is a header row of its own:
        // the window name, the drag region and the window controls.
        let header = titlebar.then(|| {
            div().relative().flex_none().h(m.toolbar_height()).child(
                Toolbar::new()
                    .leading(
                        div()
                            .text(TextRole::Title)
                            .weight(Weight::Semibold)
                            .child("Settings"),
                    )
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
