use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use super::{Profile, TokenStore};
use crate::api::{Call, HttpApi, Payload};
use crate::data::TokenSet;
use crate::error::{Error, Reason, Result};
use crate::json::rfc3986;
use crate::support::Method;

type ProfileLocks = Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>;

const LOCK_WAIT: Duration = Duration::from_secs(5);

/// Login, refresh and logout of AH profiles, and the token cache behind every request.
///
/// Token acquisition, refresh and logout are serialised per profile inside the process. Across
/// processes only a store that implements [`Locker`](super::Locker) serialises them, so a
/// profile with a rotating refresh token must have one owner process.
pub struct Authentication {
    store: Arc<dyn TokenStore>,
    http: Arc<HttpApi>,
    locks: ProfileLocks,
}

impl fmt::Debug for Authentication {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authentication").finish_non_exhaustive()
    }
}

impl Authentication {
    pub(crate) fn new(store: Arc<dyn TokenStore>, http: Arc<HttpApi>) -> Self {
        Self {
            store,
            http,
            locks: Mutex::new(BTreeMap::new()),
        }
    }

    /// The URL to open in a browser to obtain a one-time authorisation code.
    #[must_use]
    pub fn login_url(&self) -> String {
        format!(
            "https://login.ah.nl/login?client_id={}&response_type=code&redirect_uri={}",
            rfc3986(self.http.config().client_id()),
            rfc3986("appie://login-exit"),
        )
    }

    /// Exchanges the one-time code of the `appie://login-exit?code=...` redirect for tokens and
    /// stores them for the profile.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an invalid or anonymous profile, a blank code or a code
    /// containing `://`; otherwise the errors of the token endpoint or the store.
    pub async fn login(&self, profile: &str, code: &str) -> Result<()> {
        let profile = personal_profile(profile)?;
        if code.trim().is_empty() || code.contains("://") {
            return Err(Error::invalid_argument(
                "Supply the one-time code value from the AH redirect, not the full URL.",
            ));
        }
        let _guard = self.lock(&profile).await?;
        let body = json!({"clientId": self.http.config().client_id(), "code": code});
        let response = self.post("/mobile-auth/v1/auth/token", body).await?;
        let token = TokenSet::from_response(&response, true, None, self.http.clock().now())?;

        self.store.put(&profile, token).await
    }

    /// Stores a refresh token issued for the configured client id after exchanging it for an
    /// access token.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an invalid or anonymous profile or a blank token;
    /// otherwise the errors of the token endpoint or the store.
    pub async fn import_refresh_token(&self, profile: &str, refresh_token: &str) -> Result<()> {
        let profile = personal_profile(profile)?;
        if refresh_token.trim().is_empty() {
            return Err(Error::invalid_argument("A refresh token is required."));
        }
        let _guard = self.lock(&profile).await?;
        let previous = TokenSet::new("", Some(refresh_token.to_owned()), 0, true);
        let token = self.refresh(&previous).await?;

        self.store.put(&profile, token).await
    }

    /// Returns a usable token for the profile, refreshing or re-acquiring it when needed.
    ///
    /// Anonymous profiles fetch an anonymous token. Member profiles must hold an authenticated
    /// token and are never downgraded to anonymous.
    ///
    /// # Errors
    ///
    /// Returns `authentication` when a member token is required but the profile is anonymous
    /// or not connected, or when the credentials expired; `token_busy` when the profile lock
    /// is held for more than five seconds; otherwise the errors of the token endpoint or the
    /// store.
    pub async fn token(&self, profile: &Profile, require_member: bool) -> Result<TokenSet> {
        if require_member && profile.is_anonymous() {
            return Err(Error::new(
                Reason::Authentication,
                "Connect an AH account and select its profile for this operation.",
            ));
        }
        let _guard = self.lock(profile).await?;
        let now = self.http.clock().now();
        let stored = self.store.get(profile).await?;
        if !profile.is_anonymous() && !stored.as_ref().is_some_and(TokenSet::authenticated) {
            return Err(Error::new(
                Reason::Authentication,
                "This AH profile is not connected. Log in or import a refresh token first.",
            ));
        }
        if let Some(token) = stored.as_ref().filter(|t| t.usable(now)) {
            return Ok(token.clone());
        }
        let token = match stored {
            Some(previous) if previous.authenticated() => self.refresh(&previous).await?,
            _ => {
                let body = json!({"clientId": self.http.config().client_id()});
                let response = self
                    .post("/mobile-auth/v1/auth/token/anonymous", body)
                    .await?;
                TokenSet::from_response(&response, false, None, now)?
            }
        };
        self.store.put(profile, token.clone()).await?;

        Ok(token)
    }

    /// Marks the access token as expired, but only when the stored token is the rejected one.
    ///
    /// # Errors
    ///
    /// Returns `token_busy` or the errors of the store.
    pub async fn invalidate(&self, profile: &Profile, rejected_token: &str) -> Result<()> {
        let _guard = self.lock(profile).await?;
        if let Some(token) = self.store.get(profile).await?
            && token.access_token() == rejected_token
        {
            self.store.put(profile, token.expired()).await?;
        }

        Ok(())
    }

    /// Removes the stored credentials of the profile. Other profiles are untouched.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for an invalid profile name, `token_busy` or the errors of
    /// the store.
    pub async fn logout(&self, profile: &str) -> Result<()> {
        let profile = Profile::new(profile)?;
        let _guard = self.lock(&profile).await?;

        self.store.forget(&profile).await
    }

    async fn refresh(&self, previous: &TokenSet) -> Result<TokenSet> {
        let Some(refresh_token) = previous.refresh_token() else {
            return Err(Error::new(
                Reason::Authentication,
                "AH credentials expired. Reconnect this profile.",
            ));
        };
        let body =
            json!({"clientId": self.http.config().client_id(), "refreshToken": refresh_token});
        let response = self
            .post("/mobile-auth/v1/auth/token/refresh", body)
            .await?;

        TokenSet::from_response(&response, true, Some(previous), self.http.clock().now())
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        let payload = Payload::Json(body);

        self.http
            .send(
                &Call {
                    method: Method::Post,
                    path,
                    payload: &payload,
                    safe: false,
                },
                None,
            )
            .await
    }

    async fn lock(&self, profile: &Profile) -> Result<Guard> {
        let mutex = Arc::clone(
            self.locks
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(profile.as_str().to_owned())
                .or_default(),
        );
        let busy = || {
            Error::new(
                Reason::TokenBusy,
                "Another request is refreshing this AH profile. Try again shortly.",
            )
        };
        let local = tokio::time::timeout(LOCK_WAIT, mutex.lock_owned())
            .await
            .map_err(|_error| busy())?;
        let release = match self.store.locker() {
            Some(locker) => Some(
                tokio::time::timeout(LOCK_WAIT, locker.lock(profile))
                    .await
                    .map_err(|_error| busy())??,
            ),
            None => None,
        };

        Ok(Guard {
            _local: local,
            _release: release,
        })
    }
}

struct Guard {
    _local: tokio::sync::OwnedMutexGuard<()>,
    _release: Option<super::LockRelease>,
}

fn personal_profile(name: &str) -> Result<Profile> {
    let profile = Profile::new(name)?;
    if profile.is_anonymous() {
        return Err(Error::invalid_argument(
            "The anonymous profile is reserved for public browsing.",
        ));
    }

    Ok(profile)
}
