//! Accounts section: credentials, provider order and TMDB status.
use super::*;
use crate::app::{CredentialFailure, CredentialSecret, CredentialTarget};
use crate::providers::opensubtitles::OpenSubtitlesError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Account {
    Tmdb,
    RealDebrid,
    AllDebrid,
    OpenSubtitlesKey,
    OpenSubtitlesLogin,
}
impl Account {
    pub(super) const ALL: [Self; 5] = [
        Self::Tmdb,
        Self::RealDebrid,
        Self::AllDebrid,
        Self::OpenSubtitlesKey,
        Self::OpenSubtitlesLogin,
    ];
    pub(super) const OPENSUBTITLES: [Self; 2] = [Self::OpenSubtitlesKey, Self::OpenSubtitlesLogin];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Tmdb => "TMDB token",
            Self::RealDebrid => "Real-Debrid",
            Self::AllDebrid => "AllDebrid",
            Self::OpenSubtitlesKey => "OpenSubtitles API key",
            Self::OpenSubtitlesLogin => "OpenSubtitles login",
        }
    }
    pub(super) fn opensubtitles(self) -> Option<CredentialTarget> {
        matches!(self, Self::OpenSubtitlesKey | Self::OpenSubtitlesLogin).then(|| self.target())
    }
    pub(super) fn target(self) -> CredentialTarget {
        match self {
            Self::Tmdb => CredentialTarget::Tmdb,
            Self::RealDebrid => CredentialTarget::Debrid(DebridKind::RealDebrid),
            Self::AllDebrid => CredentialTarget::Debrid(DebridKind::AllDebrid),
            Self::OpenSubtitlesKey => CredentialTarget::OpenSubtitlesKey,
            Self::OpenSubtitlesLogin => CredentialTarget::OpenSubtitlesLogin,
        }
    }
    /// Entry-card text: field label, placeholder and the store button.
    pub(super) fn entry_text(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::OpenSubtitlesKey => ("OpenSubtitles API key", "API key", "Store key"),
            Self::OpenSubtitlesLogin => ("OpenSubtitles password", "Password", "Store login"),
            Self::Tmdb => (
                "TMDB token",
                "New token — stored only in OS secure storage",
                "Store token",
            ),
            Self::RealDebrid | Self::AllDebrid => (
                "Debrid API token",
                "New token — stored only in OS secure storage",
                "Store token",
            ),
        }
    }
    pub(super) fn provider(self) -> Option<DebridKind> {
        match self {
            Self::Tmdb | Self::OpenSubtitlesKey | Self::OpenSubtitlesLogin => None,
            Self::RealDebrid => Some(DebridKind::RealDebrid),
            Self::AllDebrid => Some(DebridKind::AllDebrid),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CredentialOperation {
    Save,
    Remove,
    Test,
}
#[derive(Clone, Copy)]
pub(super) enum Pending {
    Save(&'static str),
    Credential(Account, CredentialOperation),
    Cleanup,
    OpenSubtitlesLoad,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AccountStatus {
    Loading,
    Missing,
    Saved,
    Verified,
    Rejected,
    ServiceFailure,
    Unavailable,
}
impl AccountStatus {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Loading => "Loading status…",
            Self::Missing => "Missing",
            Self::Saved => "Saved (not verified)",
            Self::Verified => "Verified",
            Self::Rejected => "Rejected",
            Self::ServiceFailure => "Service failure",
            Self::Unavailable => "Secure storage unavailable",
        }
    }
    pub(super) fn snapshot(state: Option<&CredentialState>) -> Self {
        match state {
            None => Self::Loading,
            Some(CredentialState::Present) => Self::Saved,
            Some(CredentialState::Missing) => Self::Missing,
            Some(CredentialState::Unavailable(_)) => Self::Unavailable,
        }
    }
    pub(super) fn from_failure(failure: CredentialFailure) -> Self {
        match failure {
            CredentialFailure::Rejected(_) => Self::Rejected,
            CredentialFailure::Missing => Self::Missing,
            CredentialFailure::Storage(_) => Self::Unavailable,
            CredentialFailure::Unreachable
            | CredentialFailure::Cancelled
            | CredentialFailure::Other => Self::ServiceFailure,
        }
    }
    pub(super) fn failure(message: &str) -> Self {
        // The gateway currently returns text errors, not typed credential failures.
        // Compare exact public adapter messages; unknown errors remain failures.
        if message == crate::providers::DebridError::CredentialRejected.to_string()
            || message == crate::tmdb::TmdbError::RejectedCredential.to_string()
            || message == OpenSubtitlesError::ApiKeyRejected.to_string()
            || message == OpenSubtitlesError::LoginRejected.to_string()
        {
            Self::Rejected
        } else if message == crate::credentials::CredentialError::Missing.to_string() {
            Self::Missing
        } else if message == crate::credentials::CredentialError::Unavailable.to_string()
            || message == crate::credentials::CredentialError::AccessDenied.to_string()
        {
            Self::Unavailable
        } else {
            Self::ServiceFailure
        }
    }
}

impl SettingsWindow {
    pub(super) fn credential(
        &mut self,
        account: Account,
        operation: CredentialOperation,
        value: Option<SecretString>,
        username: Option<SecretString>,
        cx: &mut Context<Self>,
    ) {
        tracing::debug!(
            account = account.label(),
            operation = match operation {
                CredentialOperation::Save => "save",
                CredentialOperation::Remove => "remove",
                CredentialOperation::Test => "test",
            },
            "UI credential action requested"
        );
        if self.fixture {
            self.status.insert(
                account,
                match operation {
                    CredentialOperation::Save => AccountStatus::Saved,
                    CredentialOperation::Remove => AccountStatus::Missing,
                    CredentialOperation::Test => AccountStatus::Verified,
                },
            );
            cx.notify();
            return;
        }
        let Some(action) = credential_action(account, operation, value, username) else {
            return;
        };
        self.errors.remove(account.label());
        if let Some(g) = self
            .coordinator
            .update(cx, |state, cx| state.command(action, cx))
        {
            self.pending
                .insert(g, Pending::Credential(account, operation));
            self.latest_account.insert(account, g);
        } else {
            self.show_error(
                account.label(),
                "Application service unavailable or busy. Retry.".into(),
            );
        }
        cx.notify();
    }
    pub(super) fn submit_secret(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.editing.take() else {
            return;
        };
        let value = self.secret.update(cx, take_secret);
        let username = self.secret_user.update(cx, take_secret);
        let login = account == Account::OpenSubtitlesLogin;
        if value.expose().trim().is_empty() || (login && username.expose().trim().is_empty()) {
            self.show_error(
                account.label(),
                if login {
                    "Enter a username and a password."
                } else {
                    "Token cannot be empty."
                }
                .into(),
            );
            cx.notify();
            return;
        }
        let username = login.then(|| SecretString::new(username.expose().trim().to_owned()));
        self.credential(
            account,
            CredentialOperation::Save,
            Some(value),
            username,
            cx,
        );
    }
    pub(super) fn outcome(&mut self, event: &crate::app::AppEvent, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.remove(&event.generation) else {
            return;
        };
        tracing::debug!(generation = event.generation, "UI settings result received");
        let failure = match &event.outcome {
            AppOutcome::Failed { message } | AppOutcome::SettingsWarning { message, .. } => {
                Some(message.clone())
            }
            AppOutcome::Busy { label } => Some(format!("Busy: {label}")),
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
                theme::apply_preferences(self.settings.theme, self.settings.reduce_motion, cx);
            }
            Pending::Credential(account, operation) => {
                if self.latest_account.get(&account) != Some(&event.generation) {
                    tracing::debug!(
                        generation = event.generation,
                        outcome = "rejected_stale",
                        "UI credential result ignored"
                    );
                    return;
                }
                self.latest_account.remove(&account);
                let failure = match &event.outcome {
                    AppOutcome::CredentialFailed { failure, .. }
                    | AppOutcome::CredentialChecked {
                        result: Err(failure),
                        ..
                    } => Some((AccountStatus::from_failure(*failure), failure.to_string())),
                    _ => failure.map(|message| (AccountStatus::failure(&message), message)),
                };
                if account.opensubtitles().is_some() {
                    let status = self.opensubtitles_result(account, operation, event, failure);
                    self.status.insert(account, status);
                    cx.notify();
                    return;
                }
                let state = self.coordinator.read(cx);
                let snapshot = if let Some(provider) = account.provider() {
                    state
                        .credentials
                        .iter()
                        .find(|(p, _)| *p == provider)
                        .map(|(_, s)| s.clone())
                } else {
                    state.tmdb_credential.clone()
                };
                self.snapshots.insert(account, snapshot);
                let status = if let Some((status, message)) = failure {
                    self.show_error(account.label(), message);
                    status
                } else {
                    match operation {
                        CredentialOperation::Save => AccountStatus::Saved,
                        CredentialOperation::Remove => AccountStatus::Missing,
                        CredentialOperation::Test => AccountStatus::Verified,
                    }
                };
                self.status.insert(account, status);
            }
            Pending::OpenSubtitlesLoad => return self.opensubtitles_load_outcome(event, cx),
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
    pub(super) fn account_row(&self, account: Account, cx: &Context<Self>) -> AnyElement {
        let p = *theme::palette(cx);
        let status = self
            .status
            .get(&account)
            .copied()
            .unwrap_or(AccountStatus::Loading);
        let ink = match status {
            AccountStatus::Verified => p.ok,
            AccountStatus::Saved => p.warn,
            AccountStatus::Rejected
            | AccountStatus::ServiceFailure
            | AccountStatus::Unavailable => p.err,
            AccountStatus::Loading | AccountStatus::Missing => p.ink_3,
        };
        let pending = self.latest_account.contains_key(&account);
        let weak = cx.entity().downgrade();
        let remove = weak.clone();
        let test = weak.clone();
        div()
            .flex()
            .flex_col()
            .gap(s::S8)
            .pb(s::S16)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s::S8)
                    .child(
                        div()
                            .w(s::S48 * 3. + s::S16)
                            .flex_none()
                            .child(account.label()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(s::S8)
                            .text(TextRole::BodySm)
                            .text_color(ink)
                            .child(div().size(s::S8).flex_none().bg(ink))
                            .child(div().flex_1().min_w_0().child(status.label())),
                    )
                    .child(
                        Button::new(
                            ("credential-edit", account as usize),
                            if status == AccountStatus::Missing {
                                "Add"
                            } else {
                                "Replace"
                            },
                        )
                        .disabled(pending)
                        .focus_handle(self.account_focus[&account].clone())
                        .on_click(move |_, window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.editing = Some(account);
                                let (label, placeholder, _) = account.entry_text();
                                this.secret_user.update(cx, clear_secret);
                                this.secret.update(cx, |input, cx| {
                                    clear_secret(input, cx);
                                    input.set_label(label, cx);
                                    input.set_placeholder(placeholder, cx);
                                    if account != Account::OpenSubtitlesLogin {
                                        input.focus(window, cx);
                                    }
                                });
                                if account == Account::OpenSubtitlesLogin {
                                    this.secret_user
                                        .update(cx, |input, cx| input.focus(window, cx));
                                }
                                cx.notify();
                            });
                        }),
                    )
                    .child(
                        Button::new(("credential-remove", account as usize), "Remove")
                            .disabled(pending || status == AccountStatus::Missing)
                            .on_click(move |_, _, cx| {
                                let _ = remove.update(cx, |this, cx| {
                                    this.credential(
                                        account,
                                        CredentialOperation::Remove,
                                        None,
                                        None,
                                        cx,
                                    )
                                });
                            }),
                    )
                    .child(
                        Button::new(("credential-test", account as usize), "Test")
                            .disabled(
                                pending
                                    || matches!(
                                        status,
                                        AccountStatus::Missing | AccountStatus::Loading
                                    ),
                            )
                            .on_click(move |_, _, cx| {
                                let _ = test.update(cx, |this, cx| {
                                    this.credential(
                                        account,
                                        CredentialOperation::Test,
                                        None,
                                        None,
                                        cx,
                                    )
                                });
                            }),
                    ),
            )
            .when_some(
                self.unavailable_guidance(account, status),
                |el, guidance| {
                    el.child(
                        div()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_2)
                            .child(guidance),
                    )
                },
            )
            .into_any_element()
    }
    /// The keyring-unavailable guidance under a row, unless a field error already
    /// says it. The reason comes from the credential snapshot (no secret values).
    pub(super) fn unavailable_guidance(
        &self,
        account: Account,
        status: AccountStatus,
    ) -> Option<String> {
        if status != AccountStatus::Unavailable || self.errors.contains_key(account.label()) {
            return None;
        }
        let reason = match self.snapshots.get(&account) {
            Some(Some(CredentialState::Unavailable(reason))) => reason.clone(),
            _ => crate::credentials::CredentialError::Unavailable.to_string(),
        };
        Some(unavailable_text(&reason))
    }
    /// Whether the TMDB token is saved; a still-loading status counts as inactive.
    pub(super) fn tmdb_active(&self) -> bool {
        tmdb_token_active(self.status.get(&Account::Tmdb).copied())
    }
    pub(super) fn provider_priority(&self, cx: &Context<Self>) -> AnyElement {
        let p = *theme::palette(cx);
        let weak = cx.entity().downgrade();
        let roles = provider_roles(&self.settings.metadata_priority, self.tmdb_active());
        let last = roles.len().saturating_sub(1);
        let mut list = div()
            .flex()
            .flex_col()
            .gap(s::S4)
            .w(theme::layout::settings::LIST_WIDTH)
            .child(
                div()
                    .text(TextRole::BodySm)
                    .text_color(p.ink_2)
                    .child("Metadata providers, highest priority first"),
            );
        for (index, (id, role)) in roles.into_iter().enumerate() {
            let tmdb_hint = id == ProviderId::Tmdb
                && matches!(
                    self.status.get(&Account::Tmdb),
                    Some(AccountStatus::Missing | AccountStatus::Unavailable)
                );
            let ink = if role == ProviderRole::Inactive {
                p.ink_3
            } else {
                p.ink_1
            };
            let (up, down) = (weak.clone(), weak.clone());
            list = list.child(
                list_item(&p)
                    .min_h(theme::metrics(cx).control(theme::ControlSize::Sm) * 1.5)
                    .child(
                        div()
                            .w(s::S48 * 2.)
                            .flex_none()
                            .text(TextRole::BodySm)
                            .text_color(p.ink_2)
                            .child(role.label()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .text_color(ink)
                            .child(id.display_name())
                            .when(tmdb_hint, |el| {
                                el.child(
                                    div()
                                        .text(TextRole::BodySm)
                                        .text_color(p.warn)
                                        .child("Inactive — needs token"),
                                )
                            }),
                    )
                    .child(
                        Button::icon_button(
                            ("provider-up", index),
                            IconName::ChevronUp,
                            format!("Move {} up", id.display_name()),
                        )
                        .disabled(index == 0)
                        .on_click(move |_, _, cx| {
                            let _ = up.update(cx, |this, cx| {
                                this.change("Metadata", SettingChange::ProviderUp(id), cx)
                            });
                        }),
                    )
                    .child(
                        Button::icon_button(
                            ("provider-down", index),
                            IconName::ChevronDown,
                            format!("Move {} down", id.display_name()),
                        )
                        .disabled(index == last)
                        .on_click(move |_, _, cx| {
                            let _ = down.update(cx, |this, cx| {
                                this.change("Metadata", SettingChange::ProviderDown(id), cx)
                            });
                        }),
                    ),
            );
        }
        list.into_any_element()
    }
}
/// "Secure storage …" guidance; the reason is a reviewed credential error text.
pub(super) fn unavailable_text(reason: &str) -> String {
    let mut chars = reason.chars();
    let reason: String = chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default();
    format!(
        "{reason}. Kinema keeps keys only in the OS keyring (Secret Service, Keychain or \
         Credential Manager) and never in a file, so they cannot be saved until it is available."
    )
}
/// The application action for a row operation; `None` for a save without a value
/// (or, for the login, without a username). Saves store without checking.
pub(super) fn credential_action(
    account: Account,
    operation: CredentialOperation,
    value: Option<SecretString>,
    username: Option<SecretString>,
) -> Option<AppAction> {
    let target = account.target();
    Some(match operation {
        CredentialOperation::Save => {
            let value = value?;
            let secret = match target {
                CredentialTarget::Debrid(provider) => CredentialSecret::Debrid {
                    provider,
                    token: value,
                },
                CredentialTarget::Tmdb => CredentialSecret::Tmdb(value),
                CredentialTarget::OpenSubtitlesKey => CredentialSecret::OpenSubtitlesKey(value),
                CredentialTarget::OpenSubtitlesLogin => CredentialSecret::OpenSubtitlesLogin {
                    username: username?,
                    password: value,
                },
            };
            AppAction::SaveCredential {
                secret,
                verify: false,
            }
        }
        CredentialOperation::Remove => AppAction::DeleteCredential(target),
        CredentialOperation::Test => AppAction::CheckCredential(target),
    })
}
pub(super) fn take_secret(input: &mut TextInput, cx: &mut Context<TextInput>) -> SecretString {
    let value = SecretString::new(input.text().to_owned());
    clear_secret(input, cx);
    value
}
pub(super) fn clear_secret(input: &mut TextInput, cx: &mut Context<TextInput>) {
    // Force replacement even if the user deleted all text: set_text("") alone
    // is a no-op on an empty buffer and could leave secrets in undo history.
    input.set_text(" ", cx);
    input.set_text(String::new(), cx);
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProviderRole {
    Primary,
    Enrichment,
    Inactive,
}
impl ProviderRole {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Primary => "Primary",
            Self::Enrichment => "Enrichment",
            Self::Inactive => "Inactive",
        }
    }
}
/// TMDB is usable once a token exists in secure storage (even if untested).
pub(super) fn tmdb_token_active(status: Option<AccountStatus>) -> bool {
    matches!(
        status,
        Some(
            AccountStatus::Saved
                | AccountStatus::Verified
                | AccountStatus::Rejected
                | AccountStatus::ServiceFailure
        )
    )
}
pub(super) fn provider_roles(
    priority: &ProviderPriority,
    tmdb_active: bool,
) -> Vec<(ProviderId, ProviderRole)> {
    let active = |id: ProviderId| id != ProviderId::Tmdb || tmdb_active;
    let primary = priority.primary(active);
    priority
        .order()
        .iter()
        .map(|&id| {
            let role = if !active(id) {
                ProviderRole::Inactive
            } else if Some(id) == primary {
                ProviderRole::Primary
            } else {
                ProviderRole::Enrichment
            };
            (id, role)
        })
        .collect()
}

impl SettingsWindow {
    pub(super) fn accounts_section(
        &self,
        mut body: Div,
        p: theme::Palette,
        weak: WeakEntity<Self>,
        cx: &Context<Self>,
    ) -> Div {
        body = body
            .child(self.provider_priority(cx))
            .child(row("Streams", self.indexer.clone()))
            .child(row("Debrid", self.debrid.clone()));
        let mut accounts = settings_group(&p).gap(Pixels::ZERO).child(
            div()
                .mb(s::S8)
                .text(TextRole::BodySm)
                .weight(Weight::Medium)
                .text_color(p.ink_2)
                .child("Credentials"),
        );
        for account in Account::ALL {
            accounts = accounts.child(self.account_row(account, cx));
        }
        body = body.child(accounts).child(text(
            "Online subtitle search needs your own OpenSubtitles API key: create one at opensubtitles.com → API Consumers. A login is optional.",
            p.ink_3,
        ));
        if let Some(note) = &self.os_note {
            body = body.child(text(note.clone(), p.ok));
        }
        if let Some(entry) = self.secret_entry(None, p, weak) {
            body = body.child(entry);
        }
        body
    }
}

impl SettingsWindow {
    /// The Add/Replace entry card for the account being edited; `only` limits
    /// it to the accounts a surface shows (the welcome steps).
    pub(super) fn secret_entry(
        &self,
        only: Option<&[Account]>,
        p: theme::Palette,
        weak: WeakEntity<Self>,
    ) -> Option<AnyElement> {
        let account = self
            .editing
            .filter(|account| only.is_none_or(|only| only.contains(account)))?;
        let cancel = weak.clone();
        Some(
            settings_group(&p)
                // Same verb as the row button that opened this card.
                .child(format!(
                    "{} {}",
                    if self.status.get(&account) == Some(&AccountStatus::Missing) {
                        "Add"
                    } else {
                        "Replace"
                    },
                    account.label()
                ))
                .when(account == Account::OpenSubtitlesLogin, |el| {
                    el.child(
                        div()
                            .w(theme::layout::settings::CONTROL_WIDTH)
                            .child(self.secret_user.clone()),
                    )
                })
                .child(
                    div()
                        .w(theme::layout::settings::CONTROL_WIDTH)
                        .child(self.secret.clone()),
                )
                .child(
                    div()
                        .flex()
                        .gap(s::S8)
                        .child(
                            Button::new("submit-secret", account.entry_text().2).on_click(
                                move |_, _, cx| {
                                    let _ = weak.update(cx, |this, cx| this.submit_secret(cx));
                                },
                            ),
                        )
                        .child(
                            Button::new("cancel-secret", "Cancel").on_click(move |_, _, cx| {
                                let _ = cancel.update(cx, |this, cx| {
                                    this.editing = None;
                                    this.secret.update(cx, clear_secret);
                                    this.secret_user.update(cx, clear_secret);
                                    cx.notify();
                                });
                            }),
                        ),
                )
                .into_any_element(),
        )
    }
}
