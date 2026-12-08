use std::fmt;
use std::str::FromStr;

use crate::error::{Error, Result};

/// A validated profile name: 1 through 64 letters, digits, underscores or hyphens.
///
/// `anonymous` is the default profile for public reads. It cannot hold member credentials.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Profile(String);

impl Profile {
    /// The reserved name of the anonymous profile.
    pub const ANONYMOUS: &'static str = "anonymous";

    /// Validates a profile name.
    ///
    /// # Errors
    ///
    /// Returns an error with reason `invalid_argument` when the name does not match
    /// `^[a-zA-Z0-9_-]{1,64}$`.
    pub fn new(name: &str) -> Result<Self> {
        let valid = (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !valid {
            return Err(Error::invalid_argument(
                "Profile names must contain 1–64 letters, digits, underscores or hyphens.",
            ));
        }

        Ok(Self(name.to_owned()))
    }

    /// The anonymous profile.
    #[must_use]
    pub fn anonymous() -> Self {
        Self(Self::ANONYMOUS.to_owned())
    }

    /// True for the anonymous profile.
    #[must_use]
    pub fn is_anonymous(&self) -> bool {
        self.0 == Self::ANONYMOUS
    }

    /// The profile name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Profile {
    type Err = Error;

    fn from_str(name: &str) -> Result<Self> {
        Self::new(name)
    }
}
