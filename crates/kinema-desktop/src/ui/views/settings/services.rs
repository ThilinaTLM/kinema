//! Services section: Cinemeta, TMDB, the stream source, Real-Debrid,
//! AllDebrid and OpenSubtitles on the row grid of [`rows`].
//!
//! A service row shows a status computed from two facts: whether its
//! credential is in the OS keyring (the coordinator's snapshots; for
//! OpenSubtitles this view's own read) and the coordinator's cached check
//! ([`CredentialCheck`]). Present credentials are checked when Services
//! opens (`check_present`); the coordinator runs each check at most once per
//! credential generation. **Connect** expands the row into a paste field
//! that verifies before saving. Values go straight to the application worker,
//! which writes only the keyring; this view never keeps a secret after a
//! successful save, a cancel or a change of row.
//!
//! The welcome sheet renders the same rows and panel (`service_row`).
use super::rows::{self, SettingRow, Status};
use super::*;
use crate::app::{CredentialFailure, CredentialSecret, CredentialTarget, VerifiedAccount};
use crate::controllers::coordinator::CredentialCheck;
use crate::credentials::OpenSubtitlesStatus;
use crate::ui::primitives::assets;
use crate::ui::primitives::button::ButtonSize;
use crate::ui::primitives::menu::MenuItem;
use crate::ui::primitives::overlay::{Anchored, Placement};

/// A service with a credential (Cinemeta needs none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Service {
    Tmdb,
    RealDebrid,
    AllDebrid,
    OpenSubtitles,
}
impl Service {
    pub(super) const ALL: [Self; 4] = [
        Self::Tmdb,
        Self::RealDebrid,
        Self::AllDebrid,
        Self::OpenSubtitles,
    ];
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Tmdb => "TMDB",
            Self::RealDebrid => "Real-Debrid",
            Self::AllDebrid => "AllDebrid",
            Self::OpenSubtitles => "OpenSubtitles",
        }
    }
    /// Stable element-id stem.
    fn key(self) -> &'static str {
        match self {
            Self::Tmdb => "tmdb",
            Self::RealDebrid => "rd",
            Self::AllDebrid => "ad",
            Self::OpenSubtitles => "os",
        }
    }
    fn logo(self) -> &'static str {
        match self {
            Self::Tmdb => assets::LOGO_TMDB,
            Self::RealDebrid => assets::LOGO_REAL_DEBRID,
            Self::AllDebrid => assets::LOGO_ALLDEBRID,
            Self::OpenSubtitles => assets::LOGO_OPENSUBTITLES,
        }
    }
    /// The name's tooltip and the row's description.
    fn tip(self) -> &'static str {
        match self {
            Self::Tmdb => {
                "Adds artwork, cast and episode details. Needs a free API read token from \
                 themoviedb.org."
            }
            Self::RealDebrid => {
                "Plays cached releases instantly. Needs an API token from real-debrid.com."
            }
            Self::AllDebrid => {
                "An alternative to Real-Debrid. Needs an API key from alldebrid.com."
            }
            Self::OpenSubtitles => {
                "Search subtitles online from the player. Needs your own API key. Signing in \
                 raises the daily download limit."
            }
        }
    }
    /// What the user pastes.
    pub(super) fn field(self) -> &'static str {
        match self {
            Self::Tmdb => "API read token",
            Self::RealDebrid => "API token",
            Self::AllDebrid | Self::OpenSubtitles => "API key",
        }
    }
    /// The link to the provider's key page.
    pub(super) fn get_label(self) -> &'static str {
        match self {
            Self::Tmdb | Self::RealDebrid => "Get token",
            Self::AllDebrid | Self::OpenSubtitles => "Get key",
        }
    }
    pub(super) fn key_page(self) -> &'static str {
        match self {
            Self::Tmdb => "https://www.themoviedb.org/settings/api",
            Self::RealDebrid => "https://real-debrid.com/apitoken",
            Self::AllDebrid => "https://alldebrid.com/apikeys/",
            Self::OpenSubtitles => "https://www.opensubtitles.com/en/consumers",
        }
    }
    /// The credential the paste field saves.
    pub(super) fn target(self) -> CredentialTarget {
        match self {
            Self::Tmdb => CredentialTarget::Tmdb,
            Self::RealDebrid => CredentialTarget::Debrid(DebridKind::RealDebrid),
            Self::AllDebrid => CredentialTarget::Debrid(DebridKind::AllDebrid),
            Self::OpenSubtitles => CredentialTarget::OpenSubtitlesKey,
        }
    }
    pub(super) fn debrid(self) -> Option<DebridKind> {
        match self {
            Self::RealDebrid => Some(DebridKind::RealDebrid),
            Self::AllDebrid => Some(DebridKind::AllDebrid),
            Self::Tmdb | Self::OpenSubtitles => None,
        }
    }
    pub(super) fn of_debrid(kind: DebridKind) -> Self {
        match kind {
            DebridKind::RealDebrid => Self::RealDebrid,
            DebridKind::AllDebrid => Self::AllDebrid,
        }
    }
}

const CINEMETA_TIP: &str = "Built-in catalog of movies and series. No account needed.";
const SEARCH_TIP: &str =
    "Search and browse use this service. The other one fills in anything it's missing.";
const PICKS_TIP: &str = "Discover suggests titles based on your collections and watch history. \
     Kinema picks them on this device, but TMDB can see which titles it asks about. Turn this \
     off to see only trending titles.";
const SOURCE_TIP: &str = "Public indexes that list releases. Neither needs an account. Try \
     Peerflix if Torrentio is missing a title.";
const KEYRING_TIP: &str = "Kinema keeps keys only in the system keyring. Unlock or start it, \
     then check again. If it still fails, restart Kinema.";
const UNCHECKED_TIP: &str = "Stores it as is. Kinema checks it the next time it's used.";

/// Whether a credential is in the keyring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Presence {
    /// Not read yet.
    #[default]
    Loading,
    Missing,
    Present,
    /// The keyring is unavailable or refused access.
    Unavailable,
}
impl Presence {
    pub(super) fn of(state: Option<&CredentialState>) -> Self {
        match state {
            None => Self::Loading,
            Some(CredentialState::Present) => Self::Present,
            Some(CredentialState::Missing) => Self::Missing,
            Some(CredentialState::Unavailable(_)) => Self::Unavailable,
        }
    }
    fn stored(present: bool) -> Self {
        if present {
            Self::Present
        } else {
            Self::Missing
        }
    }
}

/// What a service row says, from its presence and cached check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ServiceState {
    Loading,
    Missing,
    Unavailable,
    Checking,
    /// Saved without checking, or not checked yet.
    NotChecked,
    /// Verified; the account text when the service told us one.
    Connected(Option<String>),
    /// The service refused this credential (the target says which part).
    Rejected(CredentialTarget),
    Unreachable,
    /// The check failed for another reason (an unexpected answer).
    CheckFailed,
}
impl ServiceState {
    pub(super) fn status(&self, service: Service) -> Status {
        match self {
            Self::Loading | Self::Checking => Status::new(Tone::Busy, "Checking"),
            Self::Missing => Status::new(Tone::Off, "Not connected"),
            Self::Unavailable => Status::new(Tone::Off, "Unavailable"),
            Self::NotChecked => Status::new(Tone::Warn, "Not checked"),
            Self::Connected(account) => Status::new(
                Tone::Ok,
                account.clone().unwrap_or_else(|| "Connected".into()),
            ),
            Self::Rejected(CredentialTarget::OpenSubtitlesLogin) => {
                Status::new(Tone::Error, "Sign-in rejected")
            }
            Self::Rejected(_) => Status::new(Tone::Error, "Token rejected"),
            Self::Unreachable => {
                Status::new(Tone::Warn, format!("Couldn't reach {}", service.name()))
            }
            Self::CheckFailed => Status::new(Tone::Warn, "Check failed"),
        }
    }
    /// The row's one action; none while its connect panel is open.
    pub(super) fn action(&self, open: bool) -> RowAction {
        match self {
            _ if open => RowAction::None,
            Self::Loading | Self::Unavailable => RowAction::None,
            Self::Missing => RowAction::Connect,
            Self::Rejected(_) => RowAction::Fix,
            _ => RowAction::Menu,
        }
    }
}

/// The trailing action of a service row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowAction {
    None,
    Connect,
    /// Primary: the token was rejected.
    Fix,
    Menu,
}

/// The state of a saved or missing credential and its cached check.
pub(super) fn service_state(presence: Presence, check: Option<&CredentialCheck>) -> ServiceState {
    use CredentialFailure as F;
    // A finished check proves the credential is stored, even when the
    // snapshot still says the keyring was unavailable (it came back).
    let presence = match (presence, check) {
        (
            Presence::Unavailable,
            Some(
                CredentialCheck::Verified(_)
                | CredentialCheck::NotChecked
                | CredentialCheck::Failed(F::Rejected(_) | F::Unreachable | F::Other),
            ),
        ) => Presence::Present,
        (presence, _) => presence,
    };
    match (presence, check) {
        (Presence::Missing, _) => ServiceState::Missing,
        (_, Some(CredentialCheck::Checking)) => ServiceState::Checking,
        (Presence::Loading, _) => ServiceState::Loading,
        (Presence::Unavailable, _) => ServiceState::Unavailable,
        (Presence::Present, None | Some(CredentialCheck::NotChecked)) => ServiceState::NotChecked,
        (Presence::Present, Some(CredentialCheck::Verified(account))) => {
            ServiceState::Connected(account_text(account))
        }
        (Presence::Present, Some(CredentialCheck::Failed(failure))) => match failure {
            F::Rejected(target) => ServiceState::Rejected(*target),
            F::Unreachable => ServiceState::Unreachable,
            F::Missing => ServiceState::Missing,
            F::Storage(_) => ServiceState::Unavailable,
            F::Cancelled | F::Other => ServiceState::CheckFailed,
        },
    }
}

/// OpenSubtitles is one row over two credentials: the key decides whether it
/// is connected; with a login saved, the login check (which also proves the
/// key) speaks for the row, unless the key itself was refused.
pub(super) fn opensubtitles_state(
    key: (Presence, Option<&CredentialCheck>),
    login: (Presence, Option<&CredentialCheck>),
) -> ServiceState {
    let key_state = service_state(key.0, key.1);
    if key.0 != Presence::Present || matches!(key_state, ServiceState::Rejected(_)) {
        return key_state;
    }
    match login.0 {
        Presence::Present => match service_state(login.0, login.1) {
            // A login check that found no key: the key row's answer stands.
            ServiceState::Missing => key_state,
            login_state => login_state,
        },
        _ => key_state,
    }
}

/// "tlm · Premium to Mar 2027", "tlm · 18 downloads left today"; `None`
/// when the check learned nothing to show.
pub(super) fn account_text(account: &VerifiedAccount) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(name) = &account.account.username {
        parts.push(name.clone());
    }
    if let Some(until) = account.account.premium_until {
        parts.push(format!("Premium to {}", month_year(until)));
    }
    if let Some(left) = account.allowance.and_then(|allowance| allowance.remaining) {
        parts.push(if left == 1 {
            "1 download left today".into()
        } else {
            format!("{left} downloads left today")
        });
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// "Mar 2027" for Unix seconds (UTC).
pub(super) fn month_year(secs: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // Howard Hinnant's civil_from_days.
    let days = (secs / 86_400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{} {year}", MONTHS[(month - 1) as usize])
}

/// The problem banner at the top of Services.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Banner {
    Keyring,
    Rejected(Service),
    NoDebrid,
}
impl Banner {
    pub(super) fn tone(self) -> Tone {
        match self {
            Self::Keyring | Self::Rejected(_) => Tone::Error,
            Self::NoDebrid => Tone::Warn,
        }
    }
}

/// The banner Services shows, if any: an unavailable keyring first, then the
/// first rejected credential (streams before titles and subtitles), then no
/// debrid service connected. Nothing while presence is still loading.
pub(super) fn banner(states: &[(Service, ServiceState)]) -> Option<Banner> {
    let state = |service: Service| {
        states
            .iter()
            .find(|(s, _)| *s == service)
            .map(|(_, state)| state)
    };
    if states
        .iter()
        .any(|(_, state)| *state == ServiceState::Unavailable)
    {
        return Some(Banner::Keyring);
    }
    let order = [
        Service::RealDebrid,
        Service::AllDebrid,
        Service::Tmdb,
        Service::OpenSubtitles,
    ];
    if let Some(service) = order
        .into_iter()
        .find(|s| matches!(state(*s), Some(ServiceState::Rejected(_))))
    {
        return Some(Banner::Rejected(service));
    }
    let no_debrid = [Service::RealDebrid, Service::AllDebrid]
        .into_iter()
        .all(|s| state(s) == Some(&ServiceState::Missing));
    no_debrid.then_some(Banner::NoDebrid)
}

/// One entry of a service's ⋯ menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuEntry {
    UseForStreams,
    CheckAgain,
    Replace,
    SignOut,
    GetToken,
    Disconnect,
}
/// The ⋯ menu of a connected service: `in_use` is the debrid service streams
/// use; `signed_in` an OpenSubtitles login is saved.
pub(super) fn menu_entries(service: Service, in_use: bool, signed_in: bool) -> Vec<MenuEntry> {
    let mut entries = Vec::new();
    if service.debrid().is_some() && !in_use {
        entries.push(MenuEntry::UseForStreams);
    }
    entries.extend([MenuEntry::CheckAgain, MenuEntry::Replace]);
    if service == Service::OpenSubtitles && signed_in {
        entries.push(MenuEntry::SignOut);
    }
    entries.extend([MenuEntry::GetToken, MenuEntry::Disconnect]);
    entries
}

/// "Search with": the effective primary metadata provider.
pub(super) fn search_with(priority: &ProviderPriority, tmdb_connected: bool) -> ProviderId {
    priority
        .primary(|id| id != ProviderId::Tmdb || tmdb_connected)
        .unwrap_or(ProviderId::Cinemeta)
}

/// The connect panel under a service row.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ConnectPanel {
    pub(super) service: Service,
    /// The save in flight: its command generation and what it saves.
    pub(super) pending: Option<(u64, CredentialTarget)>,
    /// Connect (verify first) or Save without checking.
    pub(super) verify: bool,
    /// The one error line under the field.
    pub(super) error: Option<SharedString>,
}

/// The error line for a failed save; `None` for a cancelled one.
pub(super) fn connect_error(
    service: Service,
    target: CredentialTarget,
    failure: CredentialFailure,
) -> Option<String> {
    Some(match failure {
        CredentialFailure::Rejected(CredentialTarget::OpenSubtitlesLogin) => {
            "OpenSubtitles didn't accept this username or password.".into()
        }
        CredentialFailure::Rejected(_) => {
            format!("{} didn't accept this {}.", service.name(), service.field())
        }
        CredentialFailure::Unreachable => format!("Couldn't reach {}.", service.name()),
        CredentialFailure::Missing if target == CredentialTarget::OpenSubtitlesLogin => {
            "Add the API key first.".into()
        }
        CredentialFailure::Storage(_) => "Can't reach your system keyring.".into(),
        CredentialFailure::Cancelled => return None,
        CredentialFailure::Missing | CredentialFailure::Other => {
            format!("{} gave an unexpected answer. Try again.", service.name())
        }
    })
}

/// OpenSubtitles presence, read on demand (the coordinator does not keep it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct OpenSubtitlesPresence {
    pub(super) key: Presence,
    pub(super) login: Presence,
}
impl OpenSubtitlesPresence {
    fn part(&mut self, target: CredentialTarget) -> Option<&mut Presence> {
        match target {
            CredentialTarget::OpenSubtitlesKey => Some(&mut self.key),
            CredentialTarget::OpenSubtitlesLogin => Some(&mut self.login),
            _ => None,
        }
    }
    /// Follows any credential outcome, whoever issued it.
    pub(super) fn apply(&mut self, outcome: &AppOutcome) {
        match outcome {
            AppOutcome::OpenSubtitles {
                status: OpenSubtitlesStatus { api_key, login },
            } => {
                self.key = Presence::stored(*api_key);
                self.login = Presence::stored(*login);
            }
            AppOutcome::CredentialSaved { target, .. } => {
                if let Some(part) = self.part(*target) {
                    *part = Presence::Present;
                }
            }
            AppOutcome::CredentialRemoved { target, .. } => {
                if let Some(part) = self.part(*target) {
                    *part = Presence::Missing;
                }
            }
            AppOutcome::CredentialChecked {
                target,
                result: Ok(_),
                ..
            } => {
                if let Some(part) = self.part(*target) {
                    *part = Presence::Present;
                }
            }
            AppOutcome::CredentialChecked {
                target,
                result: Err(failure),
                ..
            }
            | AppOutcome::CredentialFailed { target, failure } => {
                let presence = match failure {
                    CredentialFailure::Storage(_) => Presence::Unavailable,
                    CredentialFailure::Missing
                        if matches!(outcome, AppOutcome::CredentialChecked { .. }) =>
                    {
                        Presence::Missing
                    }
                    _ => return,
                };
                if let Some(part) = self.part(*target) {
                    *part = presence;
                }
            }
            _ => {}
        }
    }
}
impl SettingsWindow {
    /// The coordinator's snapshot (or this view's, for OpenSubtitles) and the
    /// cached check of `target`.
    fn presence(&self, target: CredentialTarget, cx: &App) -> Presence {
        let state = self.coordinator.read(cx);
        match target {
            CredentialTarget::Tmdb => Presence::of(state.tmdb_credential.as_ref()),
            CredentialTarget::Debrid(kind) => Presence::of(
                state
                    .credentials
                    .iter()
                    .find(|(k, _)| *k == kind)
                    .map(|(_, s)| s),
            ),
            CredentialTarget::OpenSubtitlesKey => self.opensubtitles.key,
            CredentialTarget::OpenSubtitlesLogin => self.opensubtitles.login,
        }
    }
    pub(super) fn service_state(&self, service: Service, cx: &App) -> ServiceState {
        let coordinator = self.coordinator.read(cx);
        let part = |target| {
            (
                self.presence(target, cx),
                coordinator.credential_check(target),
            )
        };
        match service {
            Service::OpenSubtitles => opensubtitles_state(
                part(CredentialTarget::OpenSubtitlesKey),
                part(CredentialTarget::OpenSubtitlesLogin),
            ),
            _ => {
                let (presence, check) = part(service.target());
                service_state(presence, check)
            }
        }
    }
    fn states(&self, cx: &App) -> Vec<(Service, ServiceState)> {
        Service::ALL
            .into_iter()
            .map(|service| (service, self.service_state(service, cx)))
            .collect()
    }
    /// The credential a check of `service` reads: the OpenSubtitles login
    /// when one is saved (it proves the key too), else the main credential.
    fn check_target(&self, service: Service, cx: &App) -> CredentialTarget {
        if service == Service::OpenSubtitles
            && self.presence(CredentialTarget::OpenSubtitlesLogin, cx) == Presence::Present
        {
            CredentialTarget::OpenSubtitlesLogin
        } else {
            service.target()
        }
    }
    /// Checks every saved credential that has no result for its current
    /// generation (the coordinator caches results).
    pub(super) fn check_present(&mut self, cx: &mut Context<Self>) {
        if self.fixture {
            return;
        }
        let targets: Vec<_> = Service::ALL
            .into_iter()
            .map(|service| (service.target(), self.check_target(service, cx)))
            .filter(|(main, _)| self.presence(*main, cx) == Presence::Present)
            .map(|(_, check)| check)
            .collect();
        self.coordinator.update(cx, |state, cx| {
            for target in targets {
                state.check_credential(target, false, cx);
            }
        });
    }
    /// Keyring banner › Check again: reread OpenSubtitles and check every
    /// credential that is not known to be missing.
    fn recheck_all(&mut self, cx: &mut Context<Self>) {
        self.load_opensubtitles(cx);
        if self.fixture {
            return;
        }
        let targets: Vec<_> = CredentialTarget::ALL
            .into_iter()
            .filter(|target| self.presence(*target, cx) != Presence::Missing)
            .collect();
        self.coordinator.update(cx, |state, cx| {
            for target in targets {
                state.check_credential(target, true, cx);
            }
        });
    }
    /// Keeps the Services sidebar dot in step with the banner.
    pub(super) fn refresh_attention(&mut self, cx: &mut Context<Self>) {
        let tone = banner(&self.states(cx)).map(Banner::tone);
        self.set_services_attention(tone, cx);
    }

    /// Reads which OpenSubtitles credentials exist, on demand (never at startup).
    pub(super) fn load_opensubtitles(&mut self, cx: &mut Context<Self>) {
        if self.fixture {
            return;
        }
        if let Some(g) = self.coordinator.update(cx, |state, cx| {
            state.command(AppAction::LoadOpenSubtitles, cx)
        }) {
            self.pending.insert(g, Pending::OpenSubtitlesLoad);
        }
    }

    // ── Connect panel ───────────────────────────────────────────────────

    /// Opens the connect panel under `service` (Connect, Fix, Replace),
    /// dropping anything typed for another row.
    pub(super) fn open_connect(
        &mut self,
        service: Service,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.close_connect(cx);
        self.service_menu = None;
        let (name, field) = (service.name(), service.field());
        self.secret.update(cx, |input, cx| {
            input.set_label(format!("{name} {field}"), cx);
            input.set_placeholder(format!("Paste {field}"), cx);
            input.set_invalid(false, cx);
        });
        self.connect = Some(ConnectPanel {
            service,
            pending: None,
            verify: true,
            error: None,
        });
        if let Some(window) = window {
            self.secret.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }
    /// Closes the panel and drops what was typed in it.
    pub(super) fn close_connect(&mut self, cx: &mut Context<Self>) {
        if self.connect.take().is_some() {
            for input in [&self.secret, &self.username, &self.password] {
                input.update(cx, |input, cx| {
                    clear_secret(input, cx);
                    input.set_invalid(false, cx);
                });
            }
            cx.notify();
        }
    }
    fn panel_error(&mut self, error: impl Into<SharedString>, cx: &mut Context<Self>) {
        if let Some(panel) = &mut self.connect {
            panel.pending = None;
            panel.error = Some(error.into());
        }
        cx.notify();
    }
    /// Connect (`verify`) or Save without checking. Nothing is cleared until
    /// the save succeeds, so a rejected or unreachable paste can be corrected.
    pub(super) fn submit_connect(&mut self, verify: bool, cx: &mut Context<Self>) {
        let Some(panel) = &self.connect else {
            return;
        };
        if panel.pending.is_some() {
            return;
        }
        let service = panel.service;
        let key_given = !self.secret.read(cx).text().trim().is_empty();
        let target = if service == Service::OpenSubtitles {
            let user = !self.username.read(cx).text().trim().is_empty();
            let password = !self.password.read(cx).text().is_empty();
            if user != password {
                return self.panel_error("Enter both a username and a password.", cx);
            }
            if key_given {
                CredentialTarget::OpenSubtitlesKey
            } else if user && self.opensubtitles.key == Presence::Present {
                CredentialTarget::OpenSubtitlesLogin
            } else {
                return self.panel_error("Paste the API key first.", cx);
            }
        } else if key_given {
            service.target()
        } else {
            return self.panel_error(format!("Paste the {} first.", service.field()), cx);
        };
        self.save_credential(service, target, verify, cx);
    }
    fn save_credential(
        &mut self,
        service: Service,
        target: CredentialTarget,
        verify: bool,
        cx: &mut Context<Self>,
    ) {
        let copy = |input: &Entity<TextInput>, cx: &App| {
            SecretString::new(input.read(cx).text().to_owned())
        };
        let secret = match target {
            CredentialTarget::Debrid(provider) => CredentialSecret::Debrid {
                provider,
                token: copy(&self.secret, cx),
            },
            CredentialTarget::Tmdb => CredentialSecret::Tmdb(copy(&self.secret, cx)),
            CredentialTarget::OpenSubtitlesKey => {
                CredentialSecret::OpenSubtitlesKey(copy(&self.secret, cx))
            }
            CredentialTarget::OpenSubtitlesLogin => CredentialSecret::OpenSubtitlesLogin {
                username: copy(&self.username, cx),
                password: copy(&self.password, cx),
            },
        };
        tracing::debug!(
            provider = target.label(),
            verify,
            "UI credential save requested"
        );
        let generation = if self.fixture {
            drop(secret);
            Some(self.fixture_generation())
        } else {
            self.coordinator.update(cx, |state, cx| {
                state.command(AppAction::SaveCredential { secret, verify }, cx)
            })
        };
        let Some(generation) = generation else {
            return self.panel_error("Kinema is busy. Try again.", cx);
        };
        self.pending
            .insert(generation, Pending::Connect { service, target });
        if let Some(panel) = &mut self.connect {
            panel.pending = Some((generation, target));
            panel.verify = verify;
            panel.error = None;
        }
        self.secret
            .update(cx, |input, cx| input.set_invalid(false, cx));
        if self.fixture {
            // Offline: the save succeeds at once, through the same outcome path.
            let account = verify.then(|| VerifiedAccount {
                account: crate::providers::AccountInfo {
                    username: Some("tlm".into()),
                    premium_until: None,
                },
                allowance: None,
            });
            self.fixture_event(
                generation,
                AppOutcome::CredentialSaved {
                    target,
                    generation: 1,
                    account,
                },
                cx,
            );
        }
        cx.notify();
    }
    /// The answer to a connect-panel save.
    pub(super) fn connect_outcome(
        &mut self,
        generation: u64,
        service: Service,
        target: CredentialTarget,
        outcome: &AppOutcome,
        cx: &mut Context<Self>,
    ) {
        let current = self
            .connect
            .as_ref()
            .is_some_and(|panel| panel.pending.map(|(g, _)| g) == Some(generation));
        if !current {
            tracing::debug!(generation, "UI credential save result for a closed panel");
            return;
        }
        match outcome {
            AppOutcome::CredentialSaved { .. } => {
                let verify = self.connect.as_ref().is_some_and(|panel| panel.verify);
                let login_typed = !self.username.read(cx).text().trim().is_empty();
                if target == CredentialTarget::OpenSubtitlesKey && login_typed {
                    // The key is in; now the login, which needs it.
                    self.secret.update(cx, clear_secret);
                    if let Some(panel) = &mut self.connect {
                        panel.pending = None;
                    }
                    self.save_credential(service, CredentialTarget::OpenSubtitlesLogin, verify, cx);
                } else {
                    self.close_connect(cx);
                }
            }
            AppOutcome::CredentialFailed { failure, .. } => {
                match connect_error(service, target, *failure) {
                    Some(error) => {
                        let field = if target == CredentialTarget::OpenSubtitlesLogin {
                            &self.password
                        } else {
                            &self.secret
                        };
                        field.update(cx, |input, cx| input.set_invalid(true, cx));
                        self.panel_error(error, cx);
                    }
                    None => {
                        if let Some(panel) = &mut self.connect {
                            panel.pending = None;
                        }
                    }
                }
            }
            AppOutcome::Failed { message } => self.panel_error(message.clone(), cx),
            AppOutcome::Busy { .. } => self.panel_error("Kinema is busy. Try again.", cx),
            _ => {
                if let Some(panel) = &mut self.connect {
                    panel.pending = None;
                }
            }
        }
        cx.notify();
    }

    // ── Row actions ─────────────────────────────────────────────────────

    pub(super) fn use_for_streams(&mut self, service: Service, cx: &mut Context<Self>) {
        if let Some(kind) = service.debrid()
            && self.settings.debrid != kind
        {
            self.change("Debrid", SettingChange::Debrid(kind), cx);
        }
    }
    fn check_again(&mut self, service: Service, cx: &mut Context<Self>) {
        let target = self.check_target(service, cx);
        if self.fixture {
            return;
        }
        let started = self
            .coordinator
            .update(cx, |state, cx| state.check_credential(target, true, cx));
        if !started {
            self.show_error(service.name(), "Kinema is busy. Try again.".into());
        }
        cx.notify();
    }
    /// Removes credentials (Disconnect removes an OpenSubtitles login too).
    fn remove(&mut self, service: Service, targets: &[CredentialTarget], cx: &mut Context<Self>) {
        self.errors.remove(service.name());
        for &target in targets {
            tracing::debug!(provider = target.label(), "UI credential removal requested");
            let generation = if self.fixture {
                Some(self.fixture_generation())
            } else {
                self.coordinator.update(cx, |state, cx| {
                    state.command(AppAction::DeleteCredential(target), cx)
                })
            };
            match generation {
                Some(generation) => {
                    self.pending.insert(generation, Pending::Remove(service));
                    if self.fixture {
                        self.fixture_event(
                            generation,
                            AppOutcome::CredentialRemoved {
                                target,
                                generation: 2,
                            },
                            cx,
                        );
                    }
                }
                None => {
                    self.show_error(service.name(), "Kinema is busy. Try again.".into());
                }
            }
        }
        cx.notify();
    }
    pub(super) fn disconnect(&mut self, service: Service, cx: &mut Context<Self>) {
        match service {
            Service::OpenSubtitles => self.remove(
                service,
                &[
                    CredentialTarget::OpenSubtitlesLogin,
                    CredentialTarget::OpenSubtitlesKey,
                ],
                cx,
            ),
            _ => self.remove(service, &[service.target()], cx),
        }
    }
    fn run_menu_entry(
        &mut self,
        service: Service,
        entry: MenuEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match entry {
            MenuEntry::UseForStreams => self.use_for_streams(service, cx),
            MenuEntry::CheckAgain => self.check_again(service, cx),
            MenuEntry::Replace => self.open_connect(service, Some(window), cx),
            MenuEntry::SignOut => self.remove(service, &[CredentialTarget::OpenSubtitlesLogin], cx),
            MenuEntry::GetToken => cx.open_url(service.key_page()),
            MenuEntry::Disconnect => self.disconnect(service, cx),
        }
    }
    fn open_service_menu(
        &mut self,
        service: Service,
        pointer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let in_use = service.debrid() == Some(self.settings.debrid);
        let signed_in = self.opensubtitles.login == Presence::Present;
        let weak = cx.entity().downgrade();
        let mut items = Vec::new();
        for entry in menu_entries(service, in_use, signed_in) {
            let label: SharedString = match entry {
                MenuEntry::UseForStreams => "Use for streams".into(),
                MenuEntry::CheckAgain => "Check again".into(),
                MenuEntry::Replace => format!("Replace {}", service.field()).into(),
                MenuEntry::SignOut => "Sign out".into(),
                MenuEntry::GetToken => format!("{} ↗", service.get_label()).into(),
                MenuEntry::Disconnect => "Disconnect".into(),
            };
            if entry == MenuEntry::Disconnect {
                items.push(MenuItem::Separator);
            }
            let weak = weak.clone();
            items.push(
                MenuItem::action(label, move |window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.run_menu_entry(service, entry, window, cx)
                    });
                })
                .danger(entry == MenuEntry::Disconnect),
            );
        }
        let menu = cx.new(|cx| {
            Menu::new(items, window, cx)
                .label(format!("{} actions", service.name()))
                .opened_by_pointer(pointer)
        });
        let subscription = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.service_menu = None;
            cx.notify();
        });
        self.service_menu = Some((service, menu, subscription));
        cx.notify();
    }

    // ── Rendering ───────────────────────────────────────────────────────

    pub(super) fn services(&self, body: Div, compact: bool, cx: &Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let states = self.states(cx);
        let state = |service: Service| {
            states
                .iter()
                .find(|(s, _)| *s == service)
                .map(|(_, state)| state.clone())
                .unwrap_or(ServiceState::Loading)
        };
        let banner = banner(&states).map(|banner| self.banner(banner, &p, cx));
        let tmdb_connected = self.presence(CredentialTarget::Tmdb, cx) == Presence::Present;
        let titles = [
            cinemeta_row(),
            self.service_row(Service::Tmdb, &state(Service::Tmdb), compact, cx),
            self.search_with_row(tmdb_connected, cx),
            self.personal_picks_row(cx),
        ];
        let streams = [
            self.source_row(cx),
            self.service_row(
                Service::RealDebrid,
                &state(Service::RealDebrid),
                compact,
                cx,
            ),
            self.service_row(Service::AllDebrid, &state(Service::AllDebrid), compact, cx),
        ];
        let subtitles = [self.service_row(
            Service::OpenSubtitles,
            &state(Service::OpenSubtitles),
            compact,
            cx,
        )];
        body.children(banner.map(|banner| div().mb(s::S20).child(banner)))
            .child(rows::group_label("Titles", true, &p))
            .child(rows::list("services-titles", "Titles", titles, &p))
            .child(rows::group_label("Streams", false, &p))
            .child(rows::list("services-streams", "Streams", streams, &p))
            .child(rows::group_label("Subtitles", false, &p))
            .child(rows::list("services-subtitles", "Subtitles", subtitles, &p))
    }

    fn banner(&self, banner: Banner, p: &theme::Palette, cx: &Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        let (text, action): (String, AnyElement) = match banner {
            Banner::Keyring => (
                "Can't reach your system keyring".into(),
                div()
                    .flex()
                    .items_center()
                    .gap(s::S8)
                    .child(rows::info(
                        "services-keyring-info",
                        "the system keyring",
                        KEYRING_TIP.into(),
                        p,
                    ))
                    .child(
                        Button::new("services-keyring-recheck", "Check again")
                            .size(ButtonSize::Md)
                            .on_click(move |_, _, cx| {
                                let _ = weak.update(cx, |this, cx| this.recheck_all(cx));
                            }),
                    )
                    .into_any_element(),
            ),
            Banner::Rejected(service) => (
                format!("{} rejected its token", service.name()),
                Button::new("services-banner-fix", "Fix")
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Md)
                    .name(format!("Fix {}", service.name()))
                    .on_click(move |_, window, cx| {
                        let _ = weak
                            .update(cx, |this, cx| this.open_connect(service, Some(window), cx));
                    })
                    .into_any_element(),
            ),
            Banner::NoDebrid => (
                "Connect a debrid service to play streams".into(),
                Button::new("services-banner-connect", "Connect Real-Debrid")
                    .variant(ButtonVariant::Primary)
                    .size(ButtonSize::Md)
                    .on_click(move |_, window, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.open_connect(Service::RealDebrid, Some(window), cx)
                        });
                    })
                    .into_any_element(),
            ),
        };
        let m = theme::metrics(cx);
        rows::banner("services-banner", banner.tone(), text, action, p, &m).into_any_element()
    }

    fn search_with_row(&self, tmdb_connected: bool, cx: &Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        let current = search_with(&self.settings.metadata_priority, tmdb_connected);
        SettingRow::new("services-search-with", "Search with")
            .icon(IconName::Search)
            .info(SEARCH_TIP)
            .control(
                Segmented::new(
                    "services-search-with-choice",
                    [
                        (ProviderId::Cinemeta, "Cinemeta".into()),
                        (ProviderId::Tmdb, "TMDB".into()),
                    ],
                    current,
                )
                .label("Search with")
                .size(theme::ControlSize::Md)
                .disabled([
                    None,
                    (!tmdb_connected).then(|| "Connect TMDB first.".into()),
                ])
                .on_change(move |id, _, cx| {
                    let id = *id;
                    let _ = weak.update(cx, |this, cx| {
                        if this.settings.metadata_priority.order().first() != Some(&id) {
                            this.change("Search with", SettingChange::Primary(id), cx);
                        }
                    });
                }),
            )
            .into_any_element()
    }

    fn personal_picks_row(&self, cx: &Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        let on = self.settings.personal_picks;
        SettingRow::new("services-personal-picks", "Personal picks")
            .icon(IconName::Compass)
            .info(PICKS_TIP)
            .control(
                Switch::new("services-personal-picks-switch", "Personal picks", on)
                    .label_hidden(true)
                    .on_change(move |on, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.change("Personal picks", SettingChange::PersonalPicks(on), cx)
                        });
                    }),
            )
            .into_any_element()
    }

    fn source_row(&self, cx: &Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        SettingRow::new("services-source", "Source")
            .icon(IconName::Layers)
            .info(SOURCE_TIP)
            .control(
                Segmented::new(
                    "services-source-choice",
                    [
                        (IndexerKind::Torrentio, "Torrentio".into()),
                        (IndexerKind::Peerflix, "Peerflix".into()),
                    ],
                    self.settings.indexer,
                )
                .label("Stream source")
                .size(theme::ControlSize::Md)
                .on_change(move |kind, _, cx| {
                    let kind = *kind;
                    let _ = weak.update(cx, |this, cx| {
                        if this.settings.indexer != kind {
                            this.change("Streams", SettingChange::Indexer(kind), cx);
                        }
                    });
                }),
            )
            .into_any_element()
    }

    /// One service row and, when open, its connect panel. Shared with the
    /// welcome sheet.
    pub(super) fn service_row(
        &self,
        service: Service,
        state: &ServiceState,
        compact: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let p = *theme::palette(cx);
        let panel = self
            .connect
            .as_ref()
            .filter(|panel| panel.service == service);
        let checking = panel.is_some_and(|panel| panel.pending.is_some() && panel.verify);
        let status = if checking {
            Status::new(Tone::Busy, "Checking")
        } else {
            state.status(service)
        };
        let in_use = service.debrid() == Some(self.settings.debrid)
            && !matches!(state, ServiceState::Missing | ServiceState::Loading);
        let focus = self.service_focus.get(&service).cloned();
        let weak = cx.entity().downgrade();
        let key = service.key();
        let action = match state.action(panel.is_some()) {
            RowAction::None => None,
            RowAction::Connect | RowAction::Fix => {
                let fix = state.action(false) == RowAction::Fix;
                Some(
                    Button::new(
                        SharedString::from(format!("services-{key}-connect")),
                        if fix { "Fix" } else { "Connect" },
                    )
                    .variant(if fix {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ButtonSize::Md)
                    .name(format!(
                        "{} {}",
                        if fix { "Fix" } else { "Connect" },
                        service.name()
                    ))
                    .when_some(focus, |button, focus| button.focus_handle(focus))
                    .on_click(move |_, window, cx| {
                        let _ = weak
                            .update(cx, |this, cx| this.open_connect(service, Some(window), cx));
                    })
                    .into_any_element(),
                )
            }
            RowAction::Menu => {
                let menu = self
                    .service_menu
                    .as_ref()
                    .filter(|(s, _, _)| *s == service)
                    .map(|(_, menu, _)| menu.clone());
                Some(
                    div()
                        .relative()
                        .child(
                            Button::icon_button(
                                SharedString::from(format!("services-{key}-more")),
                                IconName::MoreHorizontal,
                                format!("More for {}", service.name()),
                            )
                            .when_some(focus, |button, focus| button.focus_handle(focus))
                            .on_click(move |event, window, cx| {
                                let pointer = !event.is_keyboard();
                                let _ = weak.update(cx, |this, cx| {
                                    this.open_service_menu(service, pointer, window, cx)
                                });
                            }),
                        )
                        .when_some(menu, |el, menu| {
                            el.child(
                                Anchored::parent(SharedString::from(format!(
                                    "services-{key}-menu"
                                )))
                                .placement(Placement::BOTTOM_END)
                                .presentation(menu.read(cx).presentation())
                                .child(menu),
                            )
                        })
                        .into_any_element(),
                )
            }
        };
        let mut row = SettingRow::new(
            SharedString::from(format!("services-{key}")),
            service.name(),
        )
        .logo(service.logo())
        .tip(service.tip())
        .status(status)
        .open(panel.is_some());
        if in_use {
            row = row.tag("In use");
        }
        if let Some(action) = action {
            row = row.action(action);
        }
        if let Some(panel) = panel {
            row = row.below(self.connect_panel(panel, compact, &p, cx));
        }
        row.into_any_element()
    }

    fn connect_panel(
        &self,
        panel: &ConnectPanel,
        compact: bool,
        p: &theme::Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let m = theme::metrics(cx);
        let service = panel.service;
        let key = service.key();
        let busy = panel.pending.is_some();
        let weak = cx.entity().downgrade();
        let (connect, unchecked, cancel) = (weak.clone(), weak.clone(), weak);
        let url = service.key_page();
        let link = Pressable::new(
            SharedString::from(format!("services-{key}-get")),
            Role::Link,
        )
        .name(format!("{} (opens in your browser)", service.get_label()))
        .hover_ink(p.accent_text, p.accent)
        .flex_none()
        .flex()
        .items_center()
        .gap(s::S4)
        .px(s::S4)
        .min_h(theme::metrics(cx).min_target)
        .text_at(TextRole::Body, &m)
        .weight(Weight::Semibold)
        .child(service.get_label())
        .child(
            Icon::new(IconName::ExternalLink)
                .size(theme::metrics(cx).icon_sm)
                .inherit(),
        )
        .on_click(move |_, _, cx| cx.open_url(url));
        let field_line = div()
            .flex()
            .items_center()
            .gap(s::S8)
            .child(div().flex_1().min_w_0().child(self.secret.clone()))
            .child(link);
        let error = panel.error.clone().map(|error| {
            div()
                .id(SharedString::from(format!("services-{key}-error")))
                .role(Role::Alert)
                .aria_label(error.clone())
                .mt(s::S8)
                .text_at(TextRole::Body, &m)
                .text_color(p.err)
                .child(error)
        });
        let login = (service == Service::OpenSubtitles).then(|| {
            div()
                .mt(s::S8)
                .flex()
                .gap(s::S8)
                .when(compact, |el| el.flex_col())
                .child(div().flex_1().min_w_0().child(self.username.clone()))
                .child(div().flex_1().min_w_0().child(self.password.clone()))
        });
        let buttons = div()
            .mt(s::S12)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(s::S8)
            .child(
                Button::new(
                    SharedString::from(format!("services-{key}-submit")),
                    "Connect",
                )
                .variant(ButtonVariant::Primary)
                .size(ButtonSize::Md)
                .name(format!("Connect {}", service.name()))
                .busy(busy && panel.verify)
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    let _ = connect.update(cx, |this, cx| this.submit_connect(true, cx));
                }),
            )
            .child(
                Button::new(
                    SharedString::from(format!("services-{key}-unchecked")),
                    "Save without checking",
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Md)
                .name("Save without checking")
                .tooltip(UNCHECKED_TIP)
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    let _ = unchecked.update(cx, |this, cx| this.submit_connect(false, cx));
                }),
            )
            .child(div().flex_1())
            .child(
                Button::new(
                    SharedString::from(format!("services-{key}-cancel")),
                    "Cancel",
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Md)
                .name(format!("Cancel connecting {}", service.name()))
                .on_click(move |_, _, cx| {
                    let _ = cancel.update(cx, |this, cx| this.close_connect(cx));
                }),
            );
        div()
            .id(SharedString::from(format!("services-{key}-panel")))
            .role(Role::Group)
            .aria_label(SharedString::from(format!("Connect {}", service.name())))
            .pl(if compact {
                theme::layout::settings::ROW_PAD_LEAD
            } else {
                theme::layout::settings::PANEL_INDENT
            })
            .pr(s::S12)
            .pb(theme::layout::settings::PANEL_PAD_BOTTOM)
            .child(field_line)
            .children(error)
            .children(login)
            .child(buttons)
            .into_any_element()
    }
}

/// Cinemeta: built in, always ready.
pub(super) fn cinemeta_row() -> AnyElement {
    SettingRow::new("services-cinemeta", "Cinemeta")
        .logo(assets::LOGO_CINEMETA)
        .tip(CINEMETA_TIP)
        .status(Status::new(Tone::Ok, "Ready"))
        .into_any_element()
}

pub(super) fn clear_secret(input: &mut TextInput, cx: &mut Context<TextInput>) {
    // Force replacement even if the user deleted all text: set_text("") alone
    // is a no-op on an empty buffer and could leave secrets in undo history.
    input.set_text(" ", cx);
    input.set_text(String::new(), cx);
}

impl SettingsWindow {
    /// Offline (fixture) views get generations no worker would issue.
    fn fixture_generation(&mut self) -> u64 {
        self.fixture_commands += 1;
        u64::MAX / 2 + self.fixture_commands
    }
    /// Offline: deliver `outcome` as the worker would, through the coordinator.
    fn fixture_event(&mut self, generation: u64, outcome: AppOutcome, cx: &mut Context<Self>) {
        let event = crate::app::AppEvent {
            generation,
            outcome,
        };
        #[cfg(feature = "ui-probe")]
        self.coordinator
            .update(cx, |state, cx| state.fixture_app_event(&event, cx));
        // Fixture views exist only with `ui-probe`; keep the path total anyway.
        #[cfg(not(feature = "ui-probe"))]
        self.outcome(&event, cx);
    }
}
