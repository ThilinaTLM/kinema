//! Credential save, check and removal for the application worker. A pasted
//! credential can be verified with its service before anything is stored; every
//! failure keeps its meaning (refused, unreachable, storage, cancelled). Secrets and
//! account details are never logged or formatted.
use super::{ClientFactory, OpenSubtitlesAllowance};
use crate::{
    credentials::{CredentialError, CredentialSecret, CredentialTarget, Credentials, SecretString},
    providers::{
        AccountInfo, DebridError, account,
        opensubtitles::{OpenSubtitlesClient, OpenSubtitlesError, default_user_agent},
    },
    tmdb::{TmdbClient, TmdbError},
};
use std::{
    fmt,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

/// Why a credential could not be saved, checked or removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialFailure {
    /// The service refused this credential. Usually the target itself; an
    /// OpenSubtitles login check can find the saved API key refused instead.
    /// A refused pasted credential is never stored.
    Rejected(CredentialTarget),
    /// The service could not be reached (network failure, timeout, rate limit or
    /// a server error). Nothing was learned, and a pasted credential was not stored.
    Unreachable,
    /// Nothing is saved for the target (for the OpenSubtitles login: the API key it
    /// needs is not saved either).
    Missing,
    /// Secure storage is unavailable or access was denied (never `Missing`).
    Storage(CredentialError),
    Cancelled,
    /// Anything else, for example an invalid service response or a credential that
    /// changed while it was being checked.
    Other,
}
impl fmt::Display for CredentialFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(CredentialTarget::OpenSubtitlesLogin) => {
                f.write_str("The username or password was rejected.")
            }
            Self::Rejected(CredentialTarget::OpenSubtitlesKey) => {
                f.write_str("The API key was rejected.")
            }
            Self::Rejected(_) => f.write_str("The token was rejected."),
            Self::Unreachable => f.write_str("The service could not be reached. Try again."),
            Self::Missing => f.write_str("No credential is saved."),
            Self::Storage(error) => fmt::Display::fmt(error, f),
            Self::Cancelled => f.write_str("Operation canceled."),
            Self::Other => f.write_str("The service gave an unexpected answer. Try again."),
        }
    }
}
impl std::error::Error for CredentialFailure {}

/// What a successful check learned. Personal: never log it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct VerifiedAccount {
    /// Debrid: the account's username and premium end, from the service.
    /// OpenSubtitles login: the username as saved (display-safe). Empty for TMDB and
    /// the OpenSubtitles API key, whose checks return no account.
    pub account: AccountInfo,
    /// OpenSubtitles login only: today's download allowance.
    pub allowance: Option<OpenSubtitlesAllowance>,
}

type TmdbCheck = dyn Fn(SecretString) -> Result<(), TmdbError> + Send;
type Generation = dyn Fn(CredentialTarget) -> u64 + Send;
type OpenSubtitlesFactory =
    dyn Fn(SecretString) -> Result<OpenSubtitlesClient, OpenSubtitlesError> + Send;

/// Secure storage and service boundaries; tests replace them.
pub(super) struct CredentialIo {
    pub vault: Credentials,
    pub tmdb: Box<TmdbCheck>,
    pub opensubtitles: Box<OpenSubtitlesFactory>,
    /// [`crate::credentials::credential_generation`]; process-wide, so tests that
    /// run in parallel replace it.
    pub generation: Box<Generation>,
}
impl Default for CredentialIo {
    fn default() -> Self {
        Self {
            vault: Credentials::new(),
            tmdb: Box::new(|token| TmdbClient::new(token)?.check_account()),
            opensubtitles: Box::new(|key| OpenSubtitlesClient::new(key, default_user_agent())),
            generation: Box::new(crate::credentials::credential_generation),
        }
    }
}

fn cancelled(cancel: &AtomicBool) -> Result<(), CredentialFailure> {
    if cancel.load(Ordering::Acquire) {
        Err(CredentialFailure::Cancelled)
    } else {
        Ok(())
    }
}
fn storage(error: CredentialError) -> CredentialFailure {
    match error {
        CredentialError::Missing => CredentialFailure::Missing,
        other => CredentialFailure::Storage(other),
    }
}
fn copy(secret: &SecretString) -> SecretString {
    SecretString::new(secret.expose().to_owned())
}
fn debrid_failure(target: CredentialTarget, error: DebridError) -> CredentialFailure {
    match error {
        DebridError::CredentialRejected => CredentialFailure::Rejected(target),
        DebridError::Transport
        | DebridError::Service
        | DebridError::RateLimited
        | DebridError::PendingTimeout => CredentialFailure::Unreachable,
        DebridError::Canceled => CredentialFailure::Cancelled,
        _ => CredentialFailure::Other,
    }
}
fn tmdb_failure(error: TmdbError) -> CredentialFailure {
    match error {
        TmdbError::RejectedCredential | TmdbError::InvalidCredential => {
            CredentialFailure::Rejected(CredentialTarget::Tmdb)
        }
        TmdbError::Network | TmdbError::RateLimited | TmdbError::HttpStatus => {
            CredentialFailure::Unreachable
        }
        TmdbError::Malformed | TmdbError::TooLarge | TmdbError::InvalidQuery => {
            CredentialFailure::Other
        }
    }
}
fn opensubtitles_failure(error: OpenSubtitlesError) -> CredentialFailure {
    match error {
        OpenSubtitlesError::ApiKeyRejected => {
            CredentialFailure::Rejected(CredentialTarget::OpenSubtitlesKey)
        }
        OpenSubtitlesError::LoginRejected => {
            CredentialFailure::Rejected(CredentialTarget::OpenSubtitlesLogin)
        }
        OpenSubtitlesError::Network
        | OpenSubtitlesError::ServiceFailure
        | OpenSubtitlesError::RateLimited => CredentialFailure::Unreachable,
        OpenSubtitlesError::Cancelled => CredentialFailure::Cancelled,
        OpenSubtitlesError::Configuration
        | OpenSubtitlesError::QuotaExhausted { .. }
        | OpenSubtitlesError::SignInRequired
        | OpenSubtitlesError::SessionExpired
        | OpenSubtitlesError::InvalidResponse => CredentialFailure::Other,
    }
}

/// Exercises `secret` with its service without storing anything. Spends no
/// download allowance and adds nothing to a debrid account.
pub(super) fn verify(
    io: &CredentialIo,
    debrid: &ClientFactory,
    secret: &CredentialSecret,
    cancel: &AtomicBool,
) -> Result<VerifiedAccount, CredentialFailure> {
    let target = secret.target();
    cancelled(cancel)?;
    let started = Instant::now();
    let result = match secret {
        CredentialSecret::Debrid { provider, token } => debrid(*provider, copy(token))
            .and_then(|client| client.check_account(cancel))
            .map(|account| VerifiedAccount {
                account,
                allowance: None,
            })
            .map_err(|error| debrid_failure(target, error)),
        CredentialSecret::Tmdb(token) => (io.tmdb)(copy(token))
            .map(|()| VerifiedAccount::default())
            .map_err(tmdb_failure),
        CredentialSecret::OpenSubtitlesKey(key) => {
            use kinema_core::subtitle_search::SubtitleQuery;
            // One fixed, harmless search proves the key without spending allowance.
            let query = SubtitleQuery {
                target: None,
                text: Some("matrix".into()),
                languages: vec!["en".into()],
                moviehash: None,
            };
            (io.opensubtitles)(copy(key))
                .and_then(|client| client.search(&query, None, cancel))
                .map(|_| VerifiedAccount::default())
                .map_err(opensubtitles_failure)
        }
        CredentialSecret::OpenSubtitlesLogin { username, password } => {
            // A login is only usable with the saved API key.
            let key = io.vault.opensubtitles_key().map_err(storage)?;
            cancelled(cancel)?;
            (|| {
                let client = (io.opensubtitles)(key)?;
                let session = client.login(username.expose(), password, cancel)?;
                let info = client.user_info(&session, cancel)?;
                Ok(VerifiedAccount {
                    account: AccountInfo {
                        username: account::username(username.expose()),
                        premium_until: None,
                    },
                    allowance: Some(OpenSubtitlesAllowance {
                        remaining: info.remaining_downloads.or(session.remaining_downloads),
                        allowed: info.allowed_downloads.or(session.allowed_downloads),
                    }),
                })
            })()
            .map_err(opensubtitles_failure)
        }
    };
    let duration_ms = started.elapsed().as_millis() as u64;
    match &result {
        Ok(_) => tracing::debug!(
            provider = target.label(),
            duration_ms,
            "Credential verification completed"
        ),
        Err(CredentialFailure::Cancelled) => {
            tracing::debug!(
                provider = target.label(),
                "Credential verification canceled"
            )
        }
        Err(category) => tracing::warn!(
            provider = target.label(),
            ?category,
            duration_ms,
            "Credential verification failed"
        ),
    }
    let account = result?;
    // A cancellation that raced the answer wins: the caller no longer wants it.
    cancelled(cancel)?;
    Ok(account)
}

/// Stores a pasted credential. With `verify`, the service must accept it first;
/// a refused or unverifiable credential is never stored. Returns what the check
/// learned (`None` when stored without checking). `before_write` runs only when
/// secure storage is about to be written.
pub(super) fn save(
    io: &CredentialIo,
    debrid: &ClientFactory,
    secret: CredentialSecret,
    verify_first: bool,
    cancel: &AtomicBool,
    before_write: impl FnOnce(),
) -> Result<Option<VerifiedAccount>, CredentialFailure> {
    let target = secret.target();
    // A blank paste is refused without a network request and never stored.
    let secret = secret
        .normalized()
        .ok_or(CredentialFailure::Rejected(target))?;
    cancelled(cancel)?;
    let account = if verify_first {
        Some(verify(io, debrid, &secret, cancel)?)
    } else {
        None
    };
    cancelled(cancel)?;
    before_write();
    io.vault.store(secret).map_err(storage)?;
    Ok(account)
}

/// Checks the saved credential for `target` with its service.
pub(super) fn check(
    io: &CredentialIo,
    debrid: &ClientFactory,
    target: CredentialTarget,
    cancel: &AtomicBool,
) -> Result<VerifiedAccount, CredentialFailure> {
    cancelled(cancel)?;
    let secret = io.vault.read(target).map_err(storage)?;
    verify(io, debrid, &secret, cancel)
}

pub(super) fn delete(io: &CredentialIo, target: CredentialTarget) -> Result<(), CredentialFailure> {
    io.vault.delete(target).map_err(storage)
}
