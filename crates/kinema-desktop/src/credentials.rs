//! OS secure-storage access; never call from rendering or log backend errors.
//!
//! Keyring 4.2 caches its native store initialization result for the process.
//! If initialization failed, make secure storage available and restart Kinema
//! before retrying. Surface Unavailable; never fall back to ordinary files.
use kinema_core::sources::DebridKind;
use std::{
    fmt,
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(test)]
pub(crate) static METADATA_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Held by tests that change the AllDebrid generation or need it stable while
/// they run (generations are process-wide).
#[cfg(test)]
pub(crate) static GENERATION_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

static METADATA_GENERATION: AtomicU64 = AtomicU64::new(0);
static OPENSUBTITLES_GENERATION: AtomicU64 = AtomicU64::new(0);
static DEBRID_GENERATION: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
/// Advances whenever an OpenSubtitles credential is saved or removed; cached sessions
/// and in-flight searches made with older credentials are stale.
#[allow(dead_code, reason = "consumed by the subtitle search session")]
pub(crate) fn opensubtitles_generation() -> u64 {
    OPENSUBTITLES_GENERATION.load(Ordering::Acquire)
}
pub(crate) fn metadata_generation() -> u64 {
    METADATA_GENERATION.load(Ordering::Acquire)
}

/// One stored credential, as the Services page names it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CredentialTarget {
    Debrid(DebridKind),
    Tmdb,
    /// The user's own OpenSubtitles API key.
    OpenSubtitlesKey,
    /// The optional OpenSubtitles username and password (used with the key).
    OpenSubtitlesLogin,
}
impl CredentialTarget {
    pub const ALL: [Self; 5] = [
        Self::Debrid(DebridKind::RealDebrid),
        Self::Debrid(DebridKind::AllDebrid),
        Self::Tmdb,
        Self::OpenSubtitlesKey,
        Self::OpenSubtitlesLogin,
    ];
    /// Static diagnostics label; never a credential value.
    pub fn label(self) -> &'static str {
        match self {
            Self::Debrid(kind) => debrid_account(kind),
            Self::Tmdb => "tmdb",
            Self::OpenSubtitlesKey => "opensubtitles-api-key",
            Self::OpenSubtitlesLogin => "opensubtitles-login",
        }
    }
    /// Whether a change to `self` also changes `other`'s generation (the two
    /// OpenSubtitles parts share one, since a login is only used with the key).
    pub fn shares_generation(self, other: Self) -> bool {
        self == other || (self.is_opensubtitles() && other.is_opensubtitles())
    }
    fn is_opensubtitles(self) -> bool {
        matches!(self, Self::OpenSubtitlesKey | Self::OpenSubtitlesLogin)
    }
}

/// Process-wide counter that advances every time `target` is saved or removed (in
/// this process). A check result made at an older generation is stale.
pub fn credential_generation(target: CredentialTarget) -> u64 {
    match target {
        CredentialTarget::Debrid(kind) => {
            DEBRID_GENERATION[debrid_index(kind)].load(Ordering::Acquire)
        }
        CredentialTarget::Tmdb => metadata_generation(),
        CredentialTarget::OpenSubtitlesKey | CredentialTarget::OpenSubtitlesLogin => {
            OPENSUBTITLES_GENERATION.load(Ordering::Acquire)
        }
    }
}
fn debrid_index(kind: DebridKind) -> usize {
    match kind {
        DebridKind::RealDebrid => 0,
        DebridKind::AllDebrid => 1,
    }
}

/// A credential as pasted by the user. Values are secrets: `Debug` shows only the
/// target, and the values are zeroized on drop.
pub enum CredentialSecret {
    Debrid {
        provider: DebridKind,
        token: SecretString,
    },
    Tmdb(SecretString),
    OpenSubtitlesKey(SecretString),
    OpenSubtitlesLogin {
        username: SecretString,
        password: SecretString,
    },
}
impl CredentialSecret {
    pub fn target(&self) -> CredentialTarget {
        match self {
            Self::Debrid { provider, .. } => CredentialTarget::Debrid(*provider),
            Self::Tmdb(_) => CredentialTarget::Tmdb,
            Self::OpenSubtitlesKey(_) => CredentialTarget::OpenSubtitlesKey,
            Self::OpenSubtitlesLogin { .. } => CredentialTarget::OpenSubtitlesLogin,
        }
    }
    /// Trims surrounding whitespace (a pasted token often carries a newline) from
    /// tokens, keys and usernames; passwords are kept exactly. `None` when a
    /// required part is blank.
    pub fn normalized(self) -> Option<Self> {
        let trim = |secret: SecretString| {
            let trimmed = secret.expose().trim();
            (!trimmed.is_empty()).then(|| SecretString::new(trimmed.to_owned()))
        };
        Some(match self {
            Self::Debrid { provider, token } => Self::Debrid {
                provider,
                token: trim(token)?,
            },
            Self::Tmdb(token) => Self::Tmdb(trim(token)?),
            Self::OpenSubtitlesKey(key) => Self::OpenSubtitlesKey(trim(key)?),
            Self::OpenSubtitlesLogin { username, password } => {
                if password.expose().is_empty() {
                    return None;
                }
                Self::OpenSubtitlesLogin {
                    username: trim(username)?,
                    password,
                }
            }
        })
    }
}
impl fmt::Debug for CredentialSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("CredentialSecret")
            .field(&self.target())
            .field(&"[REDACTED]")
            .finish()
    }
}
use zeroize::Zeroizing;

pub struct SecretString(Zeroizing<String>);
impl SecretString {
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }
    pub fn expose(&self) -> &str {
        self.0.as_str()
    }
}
impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([REDACTED])")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CredentialError {
    Missing,
    Unavailable,
    AccessDenied,
}
impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "credential is not configured",
            Self::Unavailable => "secure credential storage is unavailable; restore access and restart Kinema if it persists",
            Self::AccessDenied => "secure credential storage access was denied",
        })
    }
}
impl std::error::Error for CredentialError {}

trait Vault: Send + Sync {
    fn get(&self, account: &'static str) -> Result<SecretString, CredentialError>;
    fn set(&self, account: &'static str, secret: SecretString) -> Result<(), CredentialError>;
    fn delete(&self, account: &'static str) -> Result<(), CredentialError>;
}

#[derive(Clone, Copy)]
enum CredentialOperation {
    Get,
    OptionalGet,
    Status,
    Set,
    Delete,
}
impl CredentialOperation {
    fn label(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::OptionalGet => "optional_get",
            Self::Status => "status",
            Self::Set => "set",
            Self::Delete => "delete",
        }
    }
}

fn diagnose<T>(
    account: &'static str,
    operation: CredentialOperation,
    result: Result<T, CredentialError>,
) -> Result<T, CredentialError> {
    let label = operation.label();
    match &result {
        Err(CredentialError::Missing)
            if matches!(
                operation,
                CredentialOperation::Status | CredentialOperation::OptionalGet
            ) =>
        {
            tracing::debug!(
                provider = account,
                operation = label,
                category = ?CredentialError::Missing,
                "Optional secure credential is not configured"
            );
        }
        Ok(_) => tracing::debug!(
            provider = account,
            operation = label,
            "Secure credential operation completed"
        ),
        Err(category) => tracing::warn!(
            provider = account,
            operation = label,
            ?category,
            "Secure credential operation failed"
        ),
    }
    result
}

pub struct CredentialStore {
    vault: Box<dyn Vault>,
}
impl Default for CredentialStore {
    fn default() -> Self {
        Self::new()
    }
}
impl CredentialStore {
    /// Does not contact the OS until get/set/delete/status is called.
    pub fn new() -> Self {
        Self {
            vault: Box::new(OsVault),
        }
    }
    pub fn get(&self, kind: DebridKind) -> Result<SecretString, CredentialError> {
        diagnose(
            debrid_account(kind),
            CredentialOperation::Get,
            self.vault.get(debrid_account(kind)),
        )
    }
    pub fn set(&self, kind: DebridKind, secret: SecretString) -> Result<(), CredentialError> {
        diagnose(
            debrid_account(kind),
            CredentialOperation::Set,
            self.vault.set(debrid_account(kind), secret),
        )?;
        Self::mutated(kind);
        Ok(())
    }
    pub fn delete(&self, kind: DebridKind) -> Result<(), CredentialError> {
        diagnose(
            debrid_account(kind),
            CredentialOperation::Delete,
            self.vault.delete(debrid_account(kind)),
        )?;
        Self::mutated(kind);
        Ok(())
    }
    fn mutated(kind: DebridKind) {
        DEBRID_GENERATION[debrid_index(kind)].fetch_add(1, Ordering::AcqRel);
        tracing::debug!(
            provider = debrid_account(kind),
            reason = "credential_mutation",
            "Debrid credential generation advanced"
        );
    }
    /// Checks optional presence without exposing a token to the UI; any temporary is zeroized.
    /// Missing is expected absence, but secure-storage service failures remain errors.
    pub fn status(&self, kind: DebridKind) -> Result<bool, CredentialError> {
        match diagnose(
            debrid_account(kind),
            CredentialOperation::Status,
            self.vault.get(debrid_account(kind)),
        ) {
            Ok(_) => Ok(true),
            Err(CredentialError::Missing) => Ok(false),
            Err(error) => Err(error),
        }
    }
}
/// Separate TMDB credential namespace; never stores tokens in ordinary settings.
pub struct MetadataCredentialStore {
    vault: Box<dyn Vault>,
}
impl Default for MetadataCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}
impl MetadataCredentialStore {
    pub fn new() -> Self {
        Self {
            vault: Box::new(OsVault),
        }
    }
    pub fn get(&self) -> Result<SecretString, CredentialError> {
        diagnose("tmdb", CredentialOperation::Get, self.vault.get("tmdb"))
    }
    /// Optional provider discovery: absence is normal, service failures are not.
    pub fn get_optional(&self) -> Result<Option<SecretString>, CredentialError> {
        match diagnose(
            "tmdb",
            CredentialOperation::OptionalGet,
            self.vault.get("tmdb"),
        ) {
            Ok(secret) => Ok(Some(secret)),
            Err(CredentialError::Missing) => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub fn set(&self, secret: SecretString) -> Result<(), CredentialError> {
        diagnose(
            "tmdb",
            CredentialOperation::Set,
            self.vault.set("tmdb", secret),
        )?;
        METADATA_GENERATION.fetch_add(1, Ordering::AcqRel);
        tracing::debug!(
            provider = "tmdb",
            reason = "credential_mutation",
            "Metadata credential generation advanced"
        );
        Ok(())
    }
    pub fn delete(&self) -> Result<(), CredentialError> {
        diagnose(
            "tmdb",
            CredentialOperation::Delete,
            self.vault.delete("tmdb"),
        )?;
        METADATA_GENERATION.fetch_add(1, Ordering::AcqRel);
        tracing::debug!(
            provider = "tmdb",
            reason = "credential_mutation",
            "Metadata credential generation advanced"
        );
        Ok(())
    }
    /// Checks optional presence; missing is not a secure-storage service failure.
    pub fn status(&self) -> Result<bool, CredentialError> {
        match diagnose("tmdb", CredentialOperation::Status, self.vault.get("tmdb")) {
            Ok(_) => Ok(true),
            Err(CredentialError::Missing) => Ok(false),
            Err(error) => Err(error),
        }
    }
}
const OS_API_KEY: &str = "opensubtitles-api-key";
const OS_USERNAME: &str = "opensubtitles-username";
const OS_PASSWORD: &str = "opensubtitles-password";

/// What online subtitle search needs: the user's own API key, and optionally a login.
pub struct OpenSubtitlesCredentials {
    pub api_key: SecretString,
    /// Username and password; present only when both are stored.
    pub login: Option<(SecretString, SecretString)>,
}
impl fmt::Debug for OpenSubtitlesCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenSubtitlesCredentials")
            .field("login", &self.login.is_some())
            .finish_non_exhaustive()
    }
}

/// Which OpenSubtitles credentials exist; never exposes their values.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OpenSubtitlesStatus {
    pub api_key: bool,
    /// Both username and password are stored.
    pub login: bool,
}

/// Separate OpenSubtitles credential namespace (API key, optional username and password).
pub struct OpenSubtitlesCredentialStore {
    vault: Box<dyn Vault>,
}
impl Default for OpenSubtitlesCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}
impl OpenSubtitlesCredentialStore {
    /// Does not contact the OS until a method is called.
    pub fn new() -> Self {
        Self {
            vault: Box::new(OsVault),
        }
    }
    /// `Missing` when there is no API key. A login is returned only when both parts
    /// exist; a half-stored login is ignored. Secure-storage failures stay errors.
    pub fn credentials(&self) -> Result<OpenSubtitlesCredentials, CredentialError> {
        let api_key = diagnose(
            OS_API_KEY,
            CredentialOperation::Get,
            self.vault.get(OS_API_KEY),
        )?;
        let username = self.optional(OS_USERNAME)?;
        let password = self.optional(OS_PASSWORD)?;
        Ok(OpenSubtitlesCredentials {
            api_key,
            login: username.zip(password),
        })
    }
    fn optional(&self, account: &'static str) -> Result<Option<SecretString>, CredentialError> {
        match diagnose(
            account,
            CredentialOperation::OptionalGet,
            self.vault.get(account),
        ) {
            Ok(secret) => Ok(Some(secret)),
            Err(CredentialError::Missing) => Ok(None),
            Err(error) => Err(error),
        }
    }
    pub fn status(&self) -> Result<OpenSubtitlesStatus, CredentialError> {
        let present = |account| match diagnose(
            account,
            CredentialOperation::Status,
            self.vault.get(account),
        ) {
            Ok(_) => Ok(true),
            Err(CredentialError::Missing) => Ok(false),
            Err(error) => Err(error),
        };
        Ok(OpenSubtitlesStatus {
            api_key: present(OS_API_KEY)?,
            login: present(OS_USERNAME)? && present(OS_PASSWORD)?,
        })
    }
    pub fn set_api_key(&self, secret: SecretString) -> Result<(), CredentialError> {
        diagnose(
            OS_API_KEY,
            CredentialOperation::Set,
            self.vault.set(OS_API_KEY, secret),
        )?;
        Self::mutated();
        Ok(())
    }
    pub fn delete_api_key(&self) -> Result<(), CredentialError> {
        diagnose(
            OS_API_KEY,
            CredentialOperation::Delete,
            self.vault.delete(OS_API_KEY),
        )?;
        Self::mutated();
        Ok(())
    }
    /// Stores both parts; a failure leaves no half-stored login behind.
    pub fn set_login(
        &self,
        username: SecretString,
        password: SecretString,
    ) -> Result<(), CredentialError> {
        let stored = diagnose(
            OS_USERNAME,
            CredentialOperation::Set,
            self.vault.set(OS_USERNAME, username),
        )
        .and_then(|()| {
            diagnose(
                OS_PASSWORD,
                CredentialOperation::Set,
                self.vault.set(OS_PASSWORD, password),
            )
        });
        if let Err(error) = stored {
            // Best effort: the original error is the one to report.
            let _ = self.vault.delete(OS_USERNAME);
            let _ = self.vault.delete(OS_PASSWORD);
            Self::mutated();
            return Err(error);
        }
        Self::mutated();
        Ok(())
    }
    /// Removes both parts; Missing only when neither existed.
    pub fn delete_login(&self) -> Result<(), CredentialError> {
        let username = diagnose(
            OS_USERNAME,
            CredentialOperation::Delete,
            self.vault.delete(OS_USERNAME),
        );
        let password = diagnose(
            OS_PASSWORD,
            CredentialOperation::Delete,
            self.vault.delete(OS_PASSWORD),
        );
        let result = match (username, password) {
            (Err(CredentialError::Missing), Err(CredentialError::Missing)) => {
                Err(CredentialError::Missing)
            }
            (Err(error), _) | (_, Err(error)) if error != CredentialError::Missing => Err(error),
            _ => Ok(()),
        };
        if result.is_ok() {
            Self::mutated();
        }
        result
    }
    fn mutated() {
        OPENSUBTITLES_GENERATION.fetch_add(1, Ordering::AcqRel);
        tracing::debug!(
            provider = "opensubtitles",
            reason = "credential_mutation",
            "Subtitle credential generation advanced"
        );
    }
}
/// Every Kinema credential, addressed by [`CredentialTarget`]. Blocking: call only
/// from an owned background worker.
pub struct Credentials {
    debrid: CredentialStore,
    metadata: MetadataCredentialStore,
    opensubtitles: OpenSubtitlesCredentialStore,
}
impl Default for Credentials {
    fn default() -> Self {
        Self::new()
    }
}
impl Credentials {
    /// Does not contact the OS until a method is called.
    pub fn new() -> Self {
        Self {
            debrid: CredentialStore::new(),
            metadata: MetadataCredentialStore::new(),
            opensubtitles: OpenSubtitlesCredentialStore::new(),
        }
    }
    /// Stores `secret` as is (callers verify and normalize first).
    pub fn store(&self, secret: CredentialSecret) -> Result<(), CredentialError> {
        match secret {
            CredentialSecret::Debrid { provider, token } => self.debrid.set(provider, token),
            CredentialSecret::Tmdb(token) => self.metadata.set(token),
            CredentialSecret::OpenSubtitlesKey(key) => self.opensubtitles.set_api_key(key),
            CredentialSecret::OpenSubtitlesLogin { username, password } => {
                self.opensubtitles.set_login(username, password)
            }
        }
    }
    /// Removing a credential that is already absent is success: the goal holds.
    pub fn delete(&self, target: CredentialTarget) -> Result<(), CredentialError> {
        let result = match target {
            CredentialTarget::Debrid(kind) => self.debrid.delete(kind),
            CredentialTarget::Tmdb => self.metadata.delete(),
            CredentialTarget::OpenSubtitlesKey => self.opensubtitles.delete_api_key(),
            CredentialTarget::OpenSubtitlesLogin => self.opensubtitles.delete_login(),
        };
        match result {
            Err(CredentialError::Missing) => Ok(()),
            other => other,
        }
    }
    /// The saved credential for `target`; `Missing` when it is not stored (for the
    /// login: unless both username and password are).
    pub fn read(&self, target: CredentialTarget) -> Result<CredentialSecret, CredentialError> {
        Ok(match target {
            CredentialTarget::Debrid(provider) => CredentialSecret::Debrid {
                provider,
                token: self.debrid.get(provider)?,
            },
            CredentialTarget::Tmdb => CredentialSecret::Tmdb(self.metadata.get()?),
            CredentialTarget::OpenSubtitlesKey => {
                CredentialSecret::OpenSubtitlesKey(self.opensubtitles.credentials()?.api_key)
            }
            CredentialTarget::OpenSubtitlesLogin => {
                let (username, password) = self
                    .opensubtitles
                    .credentials()?
                    .login
                    .ok_or(CredentialError::Missing)?;
                CredentialSecret::OpenSubtitlesLogin { username, password }
            }
        })
    }
    /// The saved OpenSubtitles API key, which every OpenSubtitles request needs.
    pub fn opensubtitles_key(&self) -> Result<SecretString, CredentialError> {
        Ok(self.opensubtitles.credentials()?.api_key)
    }
}
fn debrid_account(kind: DebridKind) -> &'static str {
    match kind {
        DebridKind::RealDebrid => "real-debrid",
        DebridKind::AllDebrid => "all-debrid",
    }
}
struct OsVault;
/// Persisted contract: renaming orphans every stored credential. It is the
/// app ID; the startup cleanup removes entries under the earlier `kinema`.
pub(crate) const SERVICE: &str = kinema_core::data_cleanup::APP_ID;
/// The service name that releases up to v0.5 used.
pub(crate) const PREVIOUS_SERVICE: &str = "kinema";
/// Every account name this app has stored, under either service.
pub(crate) const ACCOUNTS: [&str; 6] = [
    "real-debrid",
    "all-debrid",
    "tmdb",
    OS_API_KEY,
    OS_USERNAME,
    OS_PASSWORD,
];
fn entry(account: &str) -> Result<keyring::Entry, CredentialError> {
    keyring::Entry::new(SERVICE, account).map_err(safe_error)
}
fn safe_error(error: keyring::Error) -> CredentialError {
    match error {
        keyring::Error::NoEntry => CredentialError::Missing,
        keyring::Error::NoStorageAccess(_) => CredentialError::AccessDenied,
        // Some backends attach raw credential bytes to errors. Zeroize before dropping.
        keyring::Error::BadEncoding(mut bytes) | keyring::Error::BadDataFormat(mut bytes, _) => {
            zeroize::Zeroize::zeroize(&mut bytes);
            CredentialError::Unavailable
        }
        _ => CredentialError::Unavailable,
    }
}
impl Vault for OsVault {
    fn get(&self, account: &'static str) -> Result<SecretString, CredentialError> {
        entry(account)?
            .get_password()
            .map(SecretString::new)
            .map_err(safe_error)
    }
    fn set(&self, account: &'static str, secret: SecretString) -> Result<(), CredentialError> {
        entry(account)?
            .set_password(secret.expose())
            .map_err(safe_error)
    }
    fn delete(&self, account: &'static str) -> Result<(), CredentialError> {
        entry(account)?.delete_credential().map_err(safe_error)
    }
}

#[cfg(test)]
pub(crate) fn test_metadata_store() -> MetadataCredentialStore {
    MetadataCredentialStore {
        vault: Box::<tests::FakeVault>::default(),
    }
}

/// An in-memory credential set for tests; `failure` makes every vault call fail.
#[cfg(test)]
pub(crate) fn test_credentials(failure: Option<CredentialError>) -> Credentials {
    let vault = tests::FakeVault::default();
    let boxed = || -> Box<dyn Vault> {
        match failure {
            Some(category) => Box::new(tests::FailedVault(category)),
            None => Box::new(vault.clone()),
        }
    };
    Credentials {
        debrid: CredentialStore { vault: boxed() },
        metadata: MetadataCredentialStore { vault: boxed() },
        opensubtitles: OpenSubtitlesCredentialStore { vault: boxed() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashMap,
        sync::{Arc, Mutex},
    };
    #[derive(Clone, Default)]
    pub(super) struct FakeVault(Arc<Mutex<HashMap<&'static str, SecretString>>>);
    impl Vault for FakeVault {
        fn get(&self, account: &'static str) -> Result<SecretString, CredentialError> {
            self.0
                .lock()
                .map_err(|_| CredentialError::Unavailable)?
                .get(account)
                .map(|secret| SecretString::new(secret.expose().into()))
                .ok_or(CredentialError::Missing)
        }
        fn set(&self, account: &'static str, secret: SecretString) -> Result<(), CredentialError> {
            self.0
                .lock()
                .map_err(|_| CredentialError::Unavailable)?
                .insert(account, secret);
            Ok(())
        }
        fn delete(&self, account: &'static str) -> Result<(), CredentialError> {
            self.0
                .lock()
                .map_err(|_| CredentialError::Unavailable)?
                .remove(account)
                .map(|_| ())
                .ok_or(CredentialError::Missing)
        }
    }
    #[test]
    fn credentials_diagnostics_never_format_tokens_or_backend_payloads()
    -> Result<(), CredentialError> {
        if !crate::providers::test_logging::isolated(
            module_path!(),
            "credentials_diagnostics_never_format_tokens_or_backend_payloads",
        ) {
            return Ok(());
        }

        use crate::providers::test_logging::{capture, excludes};
        let store = CredentialStore {
            vault: Box::<FakeVault>::default(),
        };
        let (result, output) = capture(|| {
            store.set(
                DebridKind::RealDebrid,
                SecretString::new("debrid-token-secret".into()),
            )?;
            let _secret = store.get(DebridKind::RealDebrid)?;
            let category = safe_error(keyring::Error::BadEncoding(
                b"backend-token-secret".to_vec(),
            ));
            assert_eq!(
                diagnose::<()>("tmdb", CredentialOperation::Get, Err(category)),
                Err(CredentialError::Unavailable)
            );
            let category = safe_error(keyring::Error::NoStorageAccess(Box::new(
                std::io::Error::other(
                    "backend-error-marker https://fixture.invalid/private?token=url-secret /synthetic/private/keyring",
                ),
            )));
            assert_eq!(
                diagnose::<()>("tmdb", CredentialOperation::Status, Err(category)),
                Err(CredentialError::AccessDenied)
            );
            store.delete(DebridKind::RealDebrid)?;
            Ok(())
        });
        result?;
        assert!(output.contains("Unavailable"));
        assert!(output.contains("AccessDenied"));
        excludes(
            &output,
            &[
                "debrid-token-secret",
                "backend-token-secret",
                "backend-error-marker",
                "fixture.invalid",
                "url-secret",
                "/synthetic/private/keyring",
            ],
        );
        Ok(())
    }

    pub(super) struct FailedVault(pub(super) CredentialError);
    impl Vault for FailedVault {
        fn get(&self, _: &'static str) -> Result<SecretString, CredentialError> {
            Err(self.0)
        }
        fn set(&self, _: &'static str, _: SecretString) -> Result<(), CredentialError> {
            Err(self.0)
        }
        fn delete(&self, _: &'static str) -> Result<(), CredentialError> {
            Err(self.0)
        }
    }

    #[test]
    fn optional_presence_and_required_operations_have_distinct_severity() {
        if !crate::providers::test_logging::isolated(
            module_path!(),
            "optional_presence_and_required_operations_have_distinct_severity",
        ) {
            return;
        }
        use crate::providers::test_logging::capture;
        for category in [
            CredentialError::Missing,
            CredentialError::Unavailable,
            CredentialError::AccessDenied,
        ] {
            let debrid = CredentialStore {
                vault: Box::new(FailedVault(category)),
            };
            let metadata = MetadataCredentialStore {
                vault: Box::new(FailedVault(category)),
            };
            let (results, output) = capture(|| {
                match metadata.get_optional() {
                    Ok(None) => assert_eq!(category, CredentialError::Missing),
                    Err(error) => {
                        assert_ne!(category, CredentialError::Missing);
                        assert_eq!(error, category);
                    }
                    Ok(Some(_)) => panic!("failing fixture vault returned a credential"),
                }
                [
                    debrid.status(DebridKind::RealDebrid),
                    debrid.status(DebridKind::AllDebrid),
                    metadata.status(),
                ]
            });
            let missing = category == CredentialError::Missing;
            let expected = if missing { Ok(false) } else { Err(category) };
            assert_eq!(results, [expected; 3]);
            assert_eq!(output.matches("WARN").count(), if missing { 0 } else { 4 });
            assert_eq!(output.matches("DEBUG").count(), if missing { 4 } else { 0 });
            assert_eq!(output.matches("operation=\"status\"").count(), 3);
            assert_eq!(output.matches("operation=\"optional_get\"").count(), 1);
            assert!(output.contains("real-debrid"));
            assert!(output.contains("all-debrid"));
            assert!(output.contains("tmdb"));

            let (_, output) = capture(|| {
                assert_eq!(debrid.get(DebridKind::RealDebrid).err(), Some(category));
                assert_eq!(metadata.get().err(), Some(category));
                assert_eq!(debrid.delete(DebridKind::RealDebrid), Err(category));
                assert_eq!(metadata.delete(), Err(category));
                assert_eq!(
                    debrid.set(
                        DebridKind::RealDebrid,
                        SecretString::new("fixture-secret".into())
                    ),
                    Err(category)
                );
                assert_eq!(
                    metadata.set(SecretString::new("fixture-secret".into())),
                    Err(category)
                );
            });
            assert_eq!(output.matches("WARN").count(), 6);
            assert!(!output.contains("fixture-secret"));
        }
    }

    #[test]
    fn fake_roundtrip_and_status() -> Result<(), CredentialError> {
        let store = CredentialStore {
            vault: Box::<FakeVault>::default(),
        };
        assert!(!store.status(DebridKind::RealDebrid)?);
        store.set(
            DebridKind::RealDebrid,
            SecretString::new("private token".into()),
        )?;
        assert!(store.status(DebridKind::RealDebrid)?);
        assert!(!store.status(DebridKind::AllDebrid)?);
        assert_eq!(store.get(DebridKind::RealDebrid)?.expose(), "private token");
        store.delete(DebridKind::RealDebrid)?;
        assert!(!store.status(DebridKind::RealDebrid)?);
        Ok(())
    }
    #[test]
    fn metadata_bearer_stays_in_vault_not_settings() -> Result<(), Box<dyn std::error::Error>> {
        let _guard = METADATA_TEST_LOCK
            .lock()
            .map_err(|_| "metadata test lock")?;
        use crate::{
            paths::AppPaths,
            settings::{Settings, SettingsStore},
        };
        let vault = FakeVault::default();
        let metadata = MetadataCredentialStore {
            vault: Box::new(vault.clone()),
        };
        let debrid = CredentialStore {
            vault: Box::new(vault),
        };
        assert!(!metadata.status()?);
        assert!(metadata.get_optional()?.is_none());
        let token = "tmdb-private-bearer-fixture";
        let before = metadata_generation();
        metadata.set(SecretString::new(token.into()))?;
        assert_eq!(metadata_generation(), before + 1);
        assert_eq!(metadata.get()?.expose(), token);
        assert_eq!(
            metadata.get_optional()?.as_ref().map(SecretString::expose),
            Some(token)
        );
        assert!(metadata.status()?);
        assert!(!debrid.status(DebridKind::RealDebrid)?);
        debrid.set(
            DebridKind::RealDebrid,
            SecretString::new("separate debrid fixture".into()),
        )?;
        let root = tempfile::tempdir()?;
        let paths = AppPaths {
            data: root.path().into(),
            config: root.path().into(),
            cache: root.path().into(),
            logs: root.path().join("logs"),
        };
        let store = SettingsStore::open(&paths)?;
        store.save(&Settings {
            metadata_priority: kinema_core::provider::ProviderPriority::new([
                kinema_core::provider::ProviderId::Tmdb,
            ]),
            ..Settings::default()
        })?;
        let text = std::fs::read_to_string(root.path().join("settings.toml"))?;
        assert!(text.contains("metadata_providers = [\"tmdb\", \"cinemeta\"]"));
        assert!(!text.contains(token));
        assert!(!text.contains("bearer"));
        assert!(!format!("{:?}", metadata.get()?).contains(token));
        let before = metadata_generation();
        metadata.delete()?;
        assert_eq!(metadata_generation(), before + 1);
        assert!(!metadata.status()?);
        assert!(metadata.get_optional()?.is_none());
        assert_eq!(metadata.delete(), Err(CredentialError::Missing));
        assert_eq!(metadata_generation(), before + 1);
        assert!(debrid.status(DebridKind::RealDebrid)?);
        Ok(())
    }

    fn opensubtitles(vault: FakeVault) -> OpenSubtitlesCredentialStore {
        OpenSubtitlesCredentialStore {
            vault: Box::new(vault),
        }
    }

    #[test]
    fn opensubtitles_roundtrip_status_and_generation() -> Result<(), CredentialError> {
        let vault = FakeVault::default();
        let store = opensubtitles(vault.clone());
        assert_eq!(store.status()?, OpenSubtitlesStatus::default());
        assert_eq!(store.credentials().err(), Some(CredentialError::Missing));
        let before = opensubtitles_generation();
        store.set_api_key(SecretString::new("own-api-key".into()))?;
        assert!(opensubtitles_generation() > before);
        let credentials = store.credentials()?;
        assert_eq!(credentials.api_key.expose(), "own-api-key");
        assert!(credentials.login.is_none());
        assert!(!format!("{credentials:?}").contains("own-api-key"));
        assert_eq!(
            store.status()?,
            OpenSubtitlesStatus {
                api_key: true,
                login: false
            }
        );
        let before = opensubtitles_generation();
        store.set_login(
            SecretString::new("someone".into()),
            SecretString::new("hunter2".into()),
        )?;
        assert!(opensubtitles_generation() > before);
        let login = store.credentials()?.login;
        let (user, pass) = login.as_ref().ok_or(CredentialError::Missing)?;
        assert_eq!((user.expose(), pass.expose()), ("someone", "hunter2"));
        assert!(store.status()?.login);
        // Debrid and TMDB accounts are untouched by this namespace.
        let debrid = CredentialStore {
            vault: Box::new(vault),
        };
        assert!(!debrid.status(DebridKind::RealDebrid)?);
        let before = opensubtitles_generation();
        store.delete_login()?;
        assert!(opensubtitles_generation() > before);
        assert!(store.credentials()?.login.is_none());
        assert_eq!(store.delete_login(), Err(CredentialError::Missing));
        store.delete_api_key()?;
        assert_eq!(store.delete_api_key(), Err(CredentialError::Missing));
        assert_eq!(store.status()?, OpenSubtitlesStatus::default());
        Ok(())
    }

    #[test]
    fn opensubtitles_half_stored_login_is_ignored_and_failures_stay_distinct()
    -> Result<(), CredentialError> {
        let vault = FakeVault::default();
        let store = opensubtitles(vault.clone());
        store.set_api_key(SecretString::new("key".into()))?;
        vault.set(OS_USERNAME, SecretString::new("only-user".into()))?;
        assert!(store.credentials()?.login.is_none());
        assert!(!store.status()?.login);
        for category in [CredentialError::Unavailable, CredentialError::AccessDenied] {
            let failing = OpenSubtitlesCredentialStore {
                vault: Box::new(FailedVault(category)),
            };
            assert_eq!(failing.credentials().err(), Some(category));
            assert_eq!(failing.status(), Err(category));
            assert_eq!(
                failing.set_api_key(SecretString::new("key".into())),
                Err(category)
            );
            assert_eq!(
                failing.set_login(SecretString::new("u".into()), SecretString::new("p".into())),
                Err(category)
            );
            assert_eq!(failing.delete_login(), Err(category));
        }
        // Missing API key is a distinct, expected state, not a storage failure.
        let missing = OpenSubtitlesCredentialStore {
            vault: Box::new(FailedVault(CredentialError::Missing)),
        };
        assert_eq!(missing.status()?, OpenSubtitlesStatus::default());
        Ok(())
    }

    #[test]
    fn every_target_stores_reads_and_deletes_in_its_own_namespace() -> Result<(), CredentialError> {
        let _guard = GENERATION_TEST_LOCK
            .lock()
            .map_err(|_| CredentialError::Unavailable)?;
        let store = test_credentials(None);
        let value = |s: &str| SecretString::new(s.into());
        for target in CredentialTarget::ALL {
            assert_eq!(store.read(target).err(), Some(CredentialError::Missing));
            // Removing what is absent already satisfies the request.
            assert_eq!(store.delete(target), Ok(()));
        }
        let ad = CredentialTarget::Debrid(DebridKind::AllDebrid);
        let before = credential_generation(ad);
        store.store(CredentialSecret::Debrid {
            provider: DebridKind::AllDebrid,
            token: value("ad-token"),
        })?;
        assert!(credential_generation(ad) > before);
        store.store(CredentialSecret::OpenSubtitlesKey(value("key")))?;
        store.store(CredentialSecret::OpenSubtitlesLogin {
            username: value("alice"),
            password: value("pw"),
        })?;
        assert!(matches!(
            store.read(ad)?,
            CredentialSecret::Debrid { provider: DebridKind::AllDebrid, token } if token.expose() == "ad-token"
        ));
        assert_eq!(
            store
                .read(CredentialTarget::Debrid(DebridKind::RealDebrid))
                .err(),
            Some(CredentialError::Missing)
        );
        assert!(matches!(
            store.read(CredentialTarget::OpenSubtitlesLogin)?,
            CredentialSecret::OpenSubtitlesLogin { username, password }
                if username.expose() == "alice" && password.expose() == "pw"
        ));
        assert_eq!(store.opensubtitles_key()?.expose(), "key");
        let before = credential_generation(ad);
        store.delete(ad)?;
        assert!(credential_generation(ad) > before);
        assert_eq!(store.read(ad).err(), Some(CredentialError::Missing));
        // A failed removal is not success, and leaves the generation alone.
        let before = credential_generation(ad);
        let failing = test_credentials(Some(CredentialError::AccessDenied));
        assert_eq!(failing.delete(ad), Err(CredentialError::AccessDenied));
        assert_eq!(credential_generation(ad), before);
        Ok(())
    }

    #[test]
    fn pasted_secrets_are_trimmed_redacted_and_blank_is_refused() {
        let value = |s: &str| SecretString::new(s.into());
        let pasted = CredentialSecret::Debrid {
            provider: DebridKind::RealDebrid,
            token: value("  token-secret\n"),
        };
        assert!(!format!("{pasted:?}").contains("token-secret"));
        assert!(matches!(
            pasted.normalized(),
            Some(CredentialSecret::Debrid { token, .. }) if token.expose() == "token-secret"
        ));
        assert!(
            CredentialSecret::Tmdb(value(" \t\n"))
                .normalized()
                .is_none()
        );
        assert!(
            CredentialSecret::OpenSubtitlesKey(value(""))
                .normalized()
                .is_none()
        );
        // Passwords are kept exactly; usernames are trimmed.
        assert!(matches!(
            CredentialSecret::OpenSubtitlesLogin {
                username: value(" alice "),
                password: value(" pw "),
            }
            .normalized(),
            Some(CredentialSecret::OpenSubtitlesLogin { username, password })
                if username.expose() == "alice" && password.expose() == " pw "
        ));
        assert!(
            CredentialSecret::OpenSubtitlesLogin {
                username: value("alice"),
                password: value(""),
            }
            .normalized()
            .is_none()
        );
    }

    #[test]
    fn only_the_opensubtitles_parts_share_a_generation() {
        let key = CredentialTarget::OpenSubtitlesKey;
        let login = CredentialTarget::OpenSubtitlesLogin;
        assert!(key.shares_generation(login) && login.shares_generation(key));
        assert!(CredentialTarget::Tmdb.shares_generation(CredentialTarget::Tmdb));
        assert!(!CredentialTarget::Tmdb.shares_generation(key));
        assert!(
            !CredentialTarget::Debrid(DebridKind::RealDebrid)
                .shares_generation(CredentialTarget::Debrid(DebridKind::AllDebrid))
        );
        assert_eq!(credential_generation(key), credential_generation(login));
    }

    #[test]
    fn debug_and_errors_never_include_backend_payload() {
        let secret = SecretString::new("private token".into());
        assert_eq!(format!("{secret:?}"), "SecretString([REDACTED])");
        let error = safe_error(keyring::Error::Invalid(
            "private token".into(),
            "private token".into(),
        ));
        assert!(!format!("{error:?}: {error}").contains("private token"));
        assert_eq!(
            safe_error(keyring::Error::NoEntry),
            CredentialError::Missing
        );
        assert_eq!(
            safe_error(keyring::Error::NoStorageAccess(Box::new(
                std::io::Error::other("private token")
            ))),
            CredentialError::AccessDenied
        );
    }
}
