use std::fmt;

use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::json;

const REDACTED: &str = "[redacted]";

/// The tokens of one profile. `Debug` and `Serialize` never show the secrets.
#[derive(Clone, PartialEq, Eq)]
pub struct TokenSet {
    access_token: String,
    refresh_token: Option<String>,
    expires_at: i64,
    authenticated: bool,
}

impl TokenSet {
    /// Creates a token set. `expires_at` is in unix seconds.
    #[must_use]
    pub fn new<S: Into<String>>(
        access_token: S,
        refresh_token: Option<String>,
        expires_at: i64,
        authenticated: bool,
    ) -> Self {
        Self {
            access_token: access_token.into(),
            refresh_token,
            expires_at,
            authenticated,
        }
    }

    /// Parses an AH token response: `access_token`, optional `refresh_token` (the previous one
    /// is kept when absent) and `expires_in` (an integer of at least 1).
    pub(crate) fn from_response(
        data: &Value,
        authenticated: bool,
        previous: Option<&Self>,
        now: i64,
    ) -> Result<Self> {
        let access_token = json::string(json::field(data, "access_token"))?;
        let refresh_token = match json::field(data, "refresh_token") {
            Some(value) => Some(json::string(Some(value))?.to_owned()),
            None => previous.and_then(|p| p.refresh_token.clone()),
        };
        let expires_in = json::unsigned(json::field(data, "expires_in"), 1)?;
        let expires_at = i64::try_from(expires_in)
            .ok()
            .and_then(|seconds| now.checked_add(seconds))
            .ok_or_else(|| Error::malformed(false))?;

        Ok(Self::new(
            access_token,
            refresh_token,
            expires_at,
            authenticated,
        ))
    }

    /// The bearer token.
    #[must_use]
    pub fn access_token(&self) -> &str {
        &self.access_token
    }

    /// The refresh token of a member profile.
    #[must_use]
    pub fn refresh_token(&self) -> Option<&str> {
        self.refresh_token.as_deref()
    }

    /// Expiry of the access token in unix seconds.
    #[must_use]
    pub const fn expires_at(&self) -> i64 {
        self.expires_at
    }

    /// True for member tokens, false for anonymous ones.
    #[must_use]
    pub const fn authenticated(&self) -> bool {
        self.authenticated
    }

    /// True when the access token is valid for more than 60 seconds after `now`.
    #[must_use]
    pub const fn usable(&self, now: i64) -> bool {
        self.expires_at > now.saturating_add(60)
    }

    pub(crate) fn expired(&self) -> Self {
        Self {
            expires_at: 0,
            ..self.clone()
        }
    }
}

impl fmt::Debug for TokenSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TokenSet")
            .field("access_token", &REDACTED)
            .field("refresh_token", &REDACTED)
            .field("expires_at", &self.expires_at)
            .field("authenticated", &self.authenticated)
            .finish()
    }
}

impl Serialize for TokenSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("TokenSet", 4)?;
        state.serialize_field("accessToken", REDACTED)?;
        state.serialize_field("refreshToken", REDACTED)?;
        state.serialize_field("expiresAt", &self.expires_at)?;
        state.serialize_field("authenticated", &self.authenticated)?;
        state.end()
    }
}
