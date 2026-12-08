use std::fmt;

use thiserror::Error;

/// Machine readable cause of an [`struct@Error`].
///
/// The `snake_case` name returned by [`Reason::as_str`] is identical in the PHP, Go and Rust
/// packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Reason {
    /// HTTP 401, a GraphQL authentication error, or a profile without usable credentials.
    Authentication,
    /// HTTP 403, or a website challenge or non-200 answer.
    AccessDenied,
    /// HTTP 404, or a requested favourite list that does not exist.
    NotFound,
    /// HTTP 429.
    RateLimited,
    /// Any other non-2xx HTTP status.
    Upstream,
    /// AH could not be reached.
    Connection,
    /// The website fetcher failed.
    Transport,
    /// AH answered with a shape this crate does not understand.
    InvalidResponse,
    /// AH answered a GraphQL operation with errors.
    Graphql,
    /// AH answered a mutation without confirming it.
    MutationRejected,
    /// The token store failed or holds unreadable data.
    TokenStorage,
    /// Another operation holds the lock of this profile.
    TokenBusy,
    /// The website redirected too often.
    Redirect,
    /// The basket is linked to an order; changes are blocked.
    OrderProtected,
    /// The caller supplied an invalid value; nothing was sent.
    InvalidArgument,
    /// The configuration is invalid.
    Configuration,
}

impl Reason {
    /// The `snake_case` name of the reason.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Authentication => "authentication",
            Self::AccessDenied => "access_denied",
            Self::NotFound => "not_found",
            Self::RateLimited => "rate_limited",
            Self::Upstream => "upstream",
            Self::Connection => "connection",
            Self::Transport => "transport",
            Self::InvalidResponse => "invalid_response",
            Self::Graphql => "graphql",
            Self::MutationRejected => "mutation_rejected",
            Self::TokenStorage => "token_storage",
            Self::TokenBusy => "token_busy",
            Self::Redirect => "redirect",
            Self::OrderProtected => "order_protected",
            Self::InvalidArgument => "invalid_argument",
            Self::Configuration => "configuration",
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The single error type of this crate.
///
/// Messages are fixed English sentences. They never contain response bodies, headers, tokens or
/// URLs with secrets.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
#[non_exhaustive]
pub struct Error {
    reason: Reason,
    message: String,
    status: Option<u16>,
    retry_after: Option<u64>,
    outcome_unknown: bool,
}

/// Convenient result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Creates an error with a reason and a message.
    #[must_use]
    pub fn new<S: Into<String>>(reason: Reason, message: S) -> Self {
        Self {
            reason,
            message: message.into(),
            status: None,
            retry_after: None,
            outcome_unknown: false,
        }
    }

    /// Creates the standard `invalid_response` error.
    #[must_use]
    pub fn malformed(outcome_unknown: bool) -> Self {
        Self::new(
            Reason::InvalidResponse,
            "AH returned an unexpected response shape. The upstream contract may have changed.",
        )
        .with_outcome_unknown(outcome_unknown)
    }

    /// Creates an `invalid_argument` error.
    #[must_use]
    pub fn invalid_argument<S: Into<String>>(message: S) -> Self {
        Self::new(Reason::InvalidArgument, message)
    }

    /// Creates a `configuration` error.
    #[must_use]
    pub fn configuration<S: Into<String>>(message: S) -> Self {
        Self::new(Reason::Configuration, message)
    }

    /// Sets the HTTP status.
    #[must_use]
    pub const fn with_status(mut self, status: u16) -> Self {
        self.status = Some(status);
        self
    }

    /// Sets the `Retry-After` value in seconds.
    #[must_use]
    pub const fn with_retry_after(mut self, retry_after: Option<u64>) -> Self {
        self.retry_after = retry_after;
        self
    }

    /// Marks whether the outcome of a write is unknown.
    #[must_use]
    pub const fn with_outcome_unknown(mut self, outcome_unknown: bool) -> Self {
        self.outcome_unknown = outcome_unknown;
        self
    }

    /// The machine readable reason.
    #[must_use]
    pub const fn reason(&self) -> Reason {
        self.reason
    }

    /// The human readable message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The HTTP status, when the error came from an HTTP answer.
    #[must_use]
    pub const fn status(&self) -> Option<u16> {
        self.status
    }

    /// The `Retry-After` value in seconds, when AH sent one. It is never slept when longer than
    /// two seconds; callers decide what to do with it.
    #[must_use]
    pub const fn retry_after(&self) -> Option<u64> {
        self.retry_after
    }

    /// True when a write may or may not have been applied. Read the basket or list before
    /// trying again.
    #[must_use]
    pub const fn outcome_unknown(&self) -> bool {
        self.outcome_unknown
    }
}
