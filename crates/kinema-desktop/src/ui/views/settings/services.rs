//! The Streaming and Catalog sections, and the service rows (Real-Debrid,
//! AllDebrid, TMDB, OpenSubtitles) every section and the welcome page share.
//!
//! A service row shows a status computed from two facts: whether its
//! credential is in the OS keyring (the coordinator's snapshots; for
//! OpenSubtitles this view's own read) and the coordinator's cached check
//! ([`CredentialCheck`]). Present credentials are checked when a section
//! with services opens (`check_present`); the coordinator runs each check at most once per
//! credential generation. **Connect** expands the row into a paste field
//! that verifies before saving. Values go straight to the application worker,
//! which writes only the keyring; this view never keeps a secret after a
//! successful save, a cancel or a change of row.
//!
//! The welcome page renders the same rows and panel.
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
    pub(super) fn logo(self) -> &'static str {
        match self {
            Self::Tmdb => assets::LOGO_TMDB,
            Self::RealDebrid => assets::LOGO_REAL_DEBRID,
            Self::AllDebrid => assets::LOGO_ALLDEBRID,
            Self::OpenSubtitles => assets::LOGO_OPENSUBTITLES,
        }
    }
    /// The line under the name.
    pub(super) fn help(self) -> &'static str {
        match self {
            Self::RealDebrid | Self::AllDebrid => "Paid account.",
            Self::Tmdb => "Adds cast, artwork, better search and Discover. Free account.",
            Self::OpenSubtitles => "Finds subtitles while you watch. Free account.",
        }
    }
    /// The service's site, as the user knows it.
    pub(super) fn site(self) -> &'static str {
        match self {
            Self::Tmdb => "themoviedb.org",
            Self::RealDebrid => "real-debrid.com",
            Self::AllDebrid => "alldebrid.com",
            Self::OpenSubtitles => "opensubtitles.com",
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

const DEBRID_HELP: &str =
    "A debrid service fetches a release on its own servers and sends it to you. You only need one.";
const PICKS_INFO: &str = "Based on your collections and watch history. Kinema picks them on this \
     device. Turn this off to see only trending titles.";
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

/// The problem banner at the top of a section.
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

/// The banner for a section's services, if any: an unavailable keyring first, then the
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
    /// The service could not be asked, so saving without checking is offered.
    pub(super) offer_unchecked: bool,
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
            format!(
                "{} didn't accept this {}. Copy it again and check that nothing is missing.",
                service.name(),
                service.field()
            )
        }
        CredentialFailure::Unreachable => format!(
            "Couldn't reach {}. Check your connection, then try again.",
            service.name()
        ),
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
impl SettingsView {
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
    /// The states of `section`'s services.
    fn states(&self, section: Section, cx: &App) -> Vec<(Service, ServiceState)> {
        section
            .services()
            .iter()
            .map(|service| (*service, self.service_state(*service, cx)))
            .collect()
    }
    /// The problem `section` shows at its top, if any.
    fn problem(&self, section: Section, cx: &App) -> Option<Banner> {
        banner(&self.states(section, cx))
    }
    /// The dot on `section`'s entry: it follows the section's banner.
    pub(super) fn attention(&self, section: Section, cx: &App) -> Option<Tone> {
        self.problem(section, cx).map(Banner::tone)
    }
    /// The debrid account streams use was verified.
    pub(super) fn debrid_verified(&self, cx: &App) -> bool {
        let service = Service::of_debrid(self.settings.debrid);
        matches!(self.service_state(service, cx), ServiceState::Connected(_))
    }
    /// Streaming and Catalog in the phone list: the problem, or what is set up.
    pub(super) fn services_summary(&self, section: Section, cx: &App) -> SharedString {
        match self.problem(section, cx) {
            Some(Banner::Keyring) => return "Can't reach your system keyring".into(),
            Some(Banner::Rejected(service)) => {
                return format!("{} rejected its {}", service.name(), service.field()).into();
            }
            Some(Banner::NoDebrid) => return "Connect an account to play".into(),
            None => {}
        }
        let connected: Vec<_> = section
            .services()
            .iter()
            .filter(|service| self.presence(service.target(), cx) == Presence::Present)
            .map(|service| service.name())
            .collect();
        match (section, connected.is_empty()) {
            (Section::Catalog, true) => "Cinemeta".into(),
            (Section::Catalog, false) => "Cinemeta and TMDB".into(),
            (_, true) => "Checking".into(),
            (_, false) => format!("{} connected", connected.join(" and ")).into(),
        }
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
    pub(super) fn recheck_all(&mut self, cx: &mut Context<Self>) {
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
            offer_unchecked: false,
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
            panel.offer_unchecked = false;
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
                    self.connected(service, cx);
                }
            }
            AppOutcome::CredentialFailed { failure, .. } => {
                if let Some(panel) = &mut self.connect {
                    panel.offer_unchecked = matches!(
                        failure,
                        CredentialFailure::Unreachable | CredentialFailure::Other
                    );
                }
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

    /// A connect panel finished: focus the row it belonged to, or let the
    /// welcome page go on.
    fn connected(&mut self, service: Service, cx: &mut Context<Self>) {
        if !self.welcome_connected(service, cx) {
            self.pending_focus = self.service_focus.get(&service).cloned();
        }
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

    pub(super) fn streaming(&self, body: Div, compact: bool, cx: &Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let row = |service| self.service_row(service, compact, cx);
        body.children(self.section_banner(Section::Streaming, cx))
            .child(rows::group_label(
                "Debrid account",
                Some(DEBRID_HELP),
                false,
                &p,
            ))
            .child(rows::list(
                "services-debrid",
                "Debrid account",
                [row(Service::RealDebrid), row(Service::AllDebrid)],
                &p,
            ))
            .child(rows::group_label("Stream list", None, false, &p))
            .child(rows::list(
                "services-streams",
                "Stream list",
                [self.source_row(cx)],
                &p,
            ))
    }

    pub(super) fn catalog(&self, body: Div, compact: bool, cx: &Context<Self>) -> Div {
        let p = *theme::palette(cx);
        let tmdb_connected = self.presence(CredentialTarget::Tmdb, cx) == Presence::Present;
        body.children(self.section_banner(Section::Catalog, cx))
            .child(rows::group_label("Sources", None, false, &p))
            .child(rows::list(
                "services-titles",
                "Sources",
                [cinemeta_row(), self.service_row(Service::Tmdb, compact, cx)],
                &p,
            ))
            .child(rows::group_label("Browsing", None, false, &p))
            .child(rows::list(
                "services-browsing",
                "Browsing",
                [
                    self.search_with_row(tmdb_connected, cx),
                    self.personal_picks_row(cx),
                ],
                &p,
            ))
    }

    /// The problem at the top of a section, spaced from the headline.
    pub(super) fn section_banner(&self, section: Section, cx: &Context<Self>) -> Option<Div> {
        self.problem(section, cx)
            .map(|problem| div().mt(s::S20).child(self.banner(problem, cx)))
    }

    pub(super) fn banner(&self, banner: Banner, cx: &Context<Self>) -> AnyElement {
        let p = theme::palette(cx);
        let weak = cx.entity().downgrade();
        let (text, detail, action): (String, String, Option<AnyElement>) = match banner {
            Banner::Keyring => (
                "Can't reach your system keyring".into(),
                "Kinema keeps sign-ins there. Unlock it, then check again. If it still fails, \
                 restart Kinema."
                    .into(),
                Some(
                    Button::new("services-keyring-recheck", "Check again")
                        .size(ButtonSize::Md)
                        .on_click(move |_, _, cx| {
                            let _ = weak.update(cx, |this, cx| this.recheck_all(cx));
                        })
                        .into_any_element(),
                ),
            ),
            Banner::Rejected(service) => {
                let blocks = service.debrid() == Some(self.settings.debrid);
                (
                    format!("{} rejected its {}", service.name(), service.field()),
                    if blocks {
                        "Streams won't play until you replace it.".into()
                    } else {
                        "Paste a new one, or disconnect it.".into()
                    },
                    Some(
                        Button::new("services-banner-fix", "Fix")
                            .variant(ButtonVariant::Primary)
                            .size(ButtonSize::Md)
                            .name(format!("Fix {}", service.name()))
                            .on_click(move |_, window, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.open_connect(service, Some(window), cx)
                                });
                            })
                            .into_any_element(),
                    ),
                )
            }
            // The choice is right below: naming one service here would favour it.
            Banner::NoDebrid => (
                "Finish setup: connect a debrid account".into(),
                "You need one to play streams. Choose yours below. Browsing works without it."
                    .into(),
                None,
            ),
        };
        let m = theme::metrics(cx);
        rows::banner(
            "services-banner",
            banner.tone(),
            text,
            detail,
            action,
            p,
            &m,
        )
        .into_any_element()
    }

    fn search_with_row(&self, tmdb_connected: bool, cx: &Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        let current = search_with(&self.settings.metadata_priority, tmdb_connected);
        SettingRow::new("services-search-with", "Main catalog")
            .icon(IconName::Search)
            .help(if tmdb_connected {
                "Used for Browse and Search. The other one fills in what is missing."
            } else {
                "Used for Browse and Search. Connect TMDB to choose it here."
            })
            .wrap(true)
            .control(
                Segmented::new(
                    "services-search-with-choice",
                    [
                        (ProviderId::Cinemeta, "Cinemeta".into()),
                        (ProviderId::Tmdb, "TMDB".into()),
                    ],
                    current,
                )
                .label("Main catalog")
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
            .help("Suggests titles from your history. TMDB can see which titles Kinema asks about.")
            .info(PICKS_INFO)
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
        SettingRow::new("services-source", "Find streams with")
            .icon(IconName::Layers)
            .help("No account needed. Try the other one if a title is missing.")
            .wrap(true)
            .control(
                Segmented::new(
                    "services-source-choice",
                    [
                        (IndexerKind::Torrentio, "Torrentio".into()),
                        (IndexerKind::Peerflix, "Peerflix".into()),
                    ],
                    self.settings.indexer,
                )
                .label("Find streams with")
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

    /// One service row and, when open, its connect panel.
    pub(super) fn service_row(
        &self,
        service: Service,
        compact: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let state = self.service_state(service, cx);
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
        .map(|row| match service {
            // Its logo is white: drawn in ink, it shows on Light too.
            Service::OpenSubtitles => row.mark(service.logo()),
            _ => row.logo(service.logo()),
        })
        .help(service.help())
        .status(status)
        .open(panel.is_some());
        if in_use {
            row = row.tag("In use");
        }
        if let Some(action) = action {
            row = row.action(action);
        }
        if let Some(panel) = panel {
            row = row.below(
                div()
                    .pl(if compact {
                        theme::layout::settings::ROW_PAD_LEAD
                    } else {
                        theme::layout::settings::PANEL_INDENT
                    })
                    .pr(s::S12)
                    .pb(theme::layout::settings::PANEL_PAD_BOTTOM)
                    .child(self.connect_panel(panel, true, compact, &p, cx)),
            );
        }
        row.into_any_element()
    }

    /// The three steps, the paste field and Connect. `cancel` is off on the
    /// welcome page, whose own Back leaves.
    pub(super) fn connect_panel(
        &self,
        panel: &ConnectPanel,
        cancel: bool,
        compact: bool,
        p: &theme::Palette,
        cx: &Context<Self>,
    ) -> AnyElement {
        let m = theme::metrics(cx);
        let service = panel.service;
        let key = service.key();
        let busy = panel.pending.is_some();
        let weak = cx.entity().downgrade();
        let (connect, unchecked, close) = (weak.clone(), weak.clone(), weak);
        let url = service.key_page();
        let page = format!("your {} {} page", service.name(), service.field());
        let link = Pressable::new(
            SharedString::from(format!("services-{key}-get")),
            Role::Link,
        )
        .name(format!("Open {page} (in your browser)"))
        .hover_ink(p.accent_text, p.accent)
        .flex()
        .items_center()
        .gap(s::S4)
        .min_h(m.min_target)
        .text_at(TextRole::Body, &m)
        .weight(Weight::Semibold)
        .child(div().min_w_0().child(format!("Open {page}")))
        .child(Icon::new(IconName::ExternalLink).size(m.icon_sm).inherit())
        .on_click(move |_, _, cx| cx.open_url(url));
        let step = |number: usize, content: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(s::S12)
                .child(
                    div()
                        .flex_none()
                        .size(theme::layout::settings::STEP_BADGE)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme::radius::PILL)
                        .bg(p.surface_4)
                        .text_at(TextRole::Label, &m)
                        .text_color(p.ink_1)
                        .child(number.to_string()),
                )
                .child(div().flex_1().min_w_0().child(content))
        };
        let steps = div()
            .flex()
            .flex_col()
            .gap(s::S8)
            .mb(s::S12)
            .text_at(TextRole::Body, &m)
            .text_color(p.ink_2)
            .child(step(1, link.into_any_element()))
            .child(step(
                2,
                text(
                    format!("Sign in if asked, then copy the {}.", service.field()),
                    p.ink_2,
                ),
            ))
            .child(step(3, text("Paste it here.", p.ink_2)));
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
                    if panel.offer_unchecked {
                        "Try again"
                    } else {
                        "Connect"
                    },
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
            .when(panel.offer_unchecked, |el| {
                el.child(
                    Button::new(
                        SharedString::from(format!("services-{key}-unchecked")),
                        "Save without checking",
                    )
                    .size(ButtonSize::Md)
                    .tooltip(UNCHECKED_TIP)
                    .on_click(move |_, _, cx| {
                        let _ = unchecked.update(cx, |this, cx| this.submit_connect(false, cx));
                    }),
                )
            })
            .when(cancel, |el| {
                el.child(
                    Button::new(
                        SharedString::from(format!("services-{key}-cancel")),
                        "Cancel",
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Md)
                    .name(format!("Cancel connecting {}", service.name()))
                    .on_click(move |_, _, cx| {
                        let _ = close.update(cx, |this, cx| this.close_connect(cx));
                    }),
                )
            });
        div()
            .id(SharedString::from(format!("services-{key}-panel")))
            .role(Role::Group)
            .aria_label(SharedString::from(format!("Connect {}", service.name())))
            .child(steps)
            .child(self.secret.clone())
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
        .help("Built-in catalog. No account needed.")
        .status(Status::new(Tone::Ok, "Ready"))
        .into_any_element()
}

pub(super) fn clear_secret(input: &mut TextInput, cx: &mut Context<TextInput>) {
    // Force replacement even if the user deleted all text: set_text("") alone
    // is a no-op on an empty buffer and could leave secrets in undo history.
    input.set_text(" ", cx);
    input.set_text(String::new(), cx);
}

impl SettingsView {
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
