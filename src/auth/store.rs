use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::Profile;
use crate::data::TokenSet;
use crate::error::{Error, Reason, Result};
use crate::support::BoxFuture;

/// Persistence of the tokens of each profile.
///
/// The crate never logs or prints tokens, but it does hand them to the store in clear text.
/// Encryption at rest is the job of the store. Wrap a store in a decorator to add it:
///
/// ```
/// use albert_heijn::auth::{MemoryTokenStore, Profile, TokenStore};
/// use albert_heijn::support::BoxFuture;
/// use albert_heijn::{Result, TokenSet};
///
/// /// Applies a reversible transformation to the secrets before they reach the inner store.
/// struct Sealed<S> {
///     inner: S,
/// }
///
/// fn seal(value: &str) -> String {
///     value.chars().rev().collect()
/// }
///
/// impl<S: TokenStore> TokenStore for Sealed<S> {
///     fn get<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<Option<TokenSet>>> {
///         Box::pin(async move {
///             Ok(self.inner.get(profile).await?.map(|t| {
///                 TokenSet::new(
///                     seal(t.access_token()),
///                     t.refresh_token().map(seal),
///                     t.expires_at(),
///                     t.authenticated(),
///                 )
///             }))
///         })
///     }
///
///     fn put<'a>(&'a self, profile: &'a Profile, token: TokenSet) -> BoxFuture<'a, Result<()>> {
///         let sealed = TokenSet::new(
///             seal(token.access_token()),
///             token.refresh_token().map(seal),
///             token.expires_at(),
///             token.authenticated(),
///         );
///         Box::pin(async move { self.inner.put(profile, sealed).await })
///     }
///
///     fn forget<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<()>> {
///         self.inner.forget(profile)
///     }
/// }
///
/// # #[tokio::main(flavor = "current_thread")]
/// # async fn main() -> Result<()> {
/// let store = Sealed { inner: MemoryTokenStore::new() };
/// let profile = Profile::new("personal")?;
/// store.put(&profile, TokenSet::new("abc", None, 10, true)).await?;
///
/// assert_eq!(store.get(&profile).await?.map(|t| t.access_token().to_owned()), Some("abc".to_owned()));
/// # Ok(())
/// # }
/// ```
pub trait TokenStore: Send + Sync {
    /// Returns the stored tokens of a profile.
    fn get<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<Option<TokenSet>>>;

    /// Stores the tokens of a profile.
    fn put<'a>(&'a self, profile: &'a Profile, token: TokenSet) -> BoxFuture<'a, Result<()>>;

    /// Removes the tokens of a profile.
    fn forget<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<()>>;

    /// Optional cross-process lock. When this returns a [`Locker`], token acquisition, refresh
    /// and logout hold its lock in addition to the in-process lock.
    fn locker(&self) -> Option<&dyn Locker> {
        None
    }
}

/// Optional hook of a [`TokenStore`] that serialises token operations across processes.
///
/// Rotating refresh tokens must have one owner process; without a locker, two processes
/// refreshing the same profile can invalidate each other's refresh token.
pub trait Locker: Send + Sync {
    /// Acquires the lock of a profile. Dropping the returned [`LockRelease`] releases it.
    fn lock<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<LockRelease>>;
}

/// Guard returned by [`Locker::lock`]; runs the release callback when dropped.
#[must_use = "the lock is released when this guard is dropped"]
pub struct LockRelease {
    release: Option<Box<dyn FnOnce() + Send>>,
}

impl LockRelease {
    /// Creates a guard that calls `release` when dropped.
    pub fn new<F: FnOnce() + Send + 'static>(release: F) -> Self {
        Self {
            release: Some(Box::new(release)),
        }
    }
}

impl std::fmt::Debug for LockRelease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LockRelease").finish_non_exhaustive()
    }
}

impl Drop for LockRelease {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}

/// In-memory token store, the default. Tokens are lost when the process ends.
#[derive(Debug, Default)]
pub struct MemoryTokenStore {
    tokens: Mutex<BTreeMap<String, TokenSet>>,
}

impl MemoryTokenStore {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl MemoryTokenStore {
    /// Reads the tokens of a profile without awaiting, for test assertions.
    #[must_use]
    pub fn get_now(&self, profile: &Profile) -> Option<TokenSet> {
        self.tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(profile.as_str())
            .cloned()
    }

    /// Stores the tokens of a profile without awaiting, for test setup.
    pub fn insert(&self, profile: &Profile, token: TokenSet) {
        self.tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(profile.as_str().to_owned(), token);
    }
}

impl TokenStore for MemoryTokenStore {
    fn get<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<Option<TokenSet>>> {
        let token = self
            .tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(profile.as_str())
            .cloned();

        Box::pin(async move { Ok(token) })
    }

    fn put<'a>(&'a self, profile: &'a Profile, token: TokenSet) -> BoxFuture<'a, Result<()>> {
        self.tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(profile.as_str().to_owned(), token);

        Box::pin(async { Ok(()) })
    }

    fn forget<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<()>> {
        self.tokens
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(profile.as_str());

        Box::pin(async { Ok(()) })
    }
}

#[derive(Serialize, Deserialize)]
struct StoredTokens {
    access_token: String,
    refresh_token: Option<String>,
    expires_at: i64,
    authenticated: bool,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// File token store: one JSON file per profile in a directory.
///
/// The directory is created with mode `0700`, files are written with mode `0600` through a
/// temporary file and an atomic rename. The file name is the hex SHA-256 of
/// `clientId:profile` plus `.json`. The contents are plain JSON: encrypt at rest with a
/// decorator if that matters for your threat model.
#[derive(Debug, Clone)]
pub struct FileTokenStore {
    directory: PathBuf,
    client_id: String,
}

impl FileTokenStore {
    /// Creates a store in `directory` for the given client id (see
    /// [`Config::client_id`](crate::Config::client_id)). The directory is created on first
    /// write.
    #[must_use]
    pub fn new<P: Into<PathBuf>, S: Into<String>>(directory: P, client_id: S) -> Self {
        Self {
            directory: directory.into(),
            client_id: client_id.into(),
        }
    }

    /// The directory holding the token files.
    #[must_use]
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// The path of the file of a profile.
    #[must_use]
    pub fn path(&self, profile: &Profile) -> PathBuf {
        let digest = Sha256::digest(format!("{}:{}", self.client_id, profile).as_bytes());
        let mut name = String::with_capacity(70);
        for byte in digest {
            let _ = write!(name, "{byte:02x}");
        }
        name.push_str(".json");

        self.directory.join(name)
    }

    async fn read(&self, profile: &Profile) -> Result<Option<TokenSet>> {
        let bytes = match tokio::fs::read(self.path(profile)).await {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(unreadable()),
        };
        let stored: StoredTokens = serde_json::from_slice(&bytes).map_err(|_error| unreadable())?;

        Ok(Some(TokenSet::new(
            stored.access_token,
            stored.refresh_token,
            stored.expires_at,
            stored.authenticated,
        )))
    }

    async fn write(&self, profile: &Profile, token: &TokenSet) -> Result<()> {
        let stored = StoredTokens {
            access_token: token.access_token().to_owned(),
            refresh_token: token.refresh_token().map(str::to_owned),
            expires_at: token.expires_at(),
            authenticated: token.authenticated(),
        };
        let bytes = serde_json::to_vec(&stored).map_err(|_error| write_failed())?;
        create_directory(&self.directory).await?;
        let target = self.path(profile);
        let temporary = self.directory.join(format!(
            ".{}.{}.{}.tmp",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.subsec_nanos())
        ));
        if let Err(error) = write_private_file(&temporary, &bytes, &target).await {
            tokio::fs::remove_file(&temporary).await.ok();
            return Err(error);
        }

        Ok(())
    }

    async fn remove(&self, profile: &Profile) -> Result<()> {
        match tokio::fs::remove_file(self.path(profile)).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(write_failed()),
        }
    }
}

impl TokenStore for FileTokenStore {
    fn get<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<Option<TokenSet>>> {
        Box::pin(self.read(profile))
    }

    fn put<'a>(&'a self, profile: &'a Profile, token: TokenSet) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move { self.write(profile, &token).await })
    }

    fn forget<'a>(&'a self, profile: &'a Profile) -> BoxFuture<'a, Result<()>> {
        Box::pin(self.remove(profile))
    }
}

fn unreadable() -> Error {
    Error::new(
        Reason::TokenStorage,
        "Stored AH credentials cannot be read. Reconnect this profile.",
    )
}

fn write_failed() -> Error {
    Error::new(
        Reason::TokenStorage,
        "AH credentials cannot be written to the token store.",
    )
}

async fn create_directory(directory: &Path) -> Result<()> {
    let mut builder = tokio::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    builder.mode(0o700);

    builder
        .create(directory)
        .await
        .map_err(|_error| write_failed())
}

async fn write_private_file(temporary: &Path, bytes: &[u8], target: &Path) -> Result<()> {
    use tokio::io::AsyncWriteExt;

    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);

    let mut file = options
        .open(temporary)
        .await
        .map_err(|_error| write_failed())?;
    file.write_all(bytes)
        .await
        .map_err(|_error| write_failed())?;
    file.sync_all().await.map_err(|_error| write_failed())?;
    drop(file);

    tokio::fs::rename(temporary, target)
        .await
        .map_err(|_error| write_failed())
}
