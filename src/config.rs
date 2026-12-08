use std::time::Duration;

use crate::error::{Error, Result};

/// Client configuration. Invalid values are rejected when the client is built, with reason
/// `configuration`.
///
/// ```
/// use std::time::Duration;
///
/// use albert_heijn::Config;
///
/// let config = Config::new()
///     .with_timeout(Duration::from_secs(10))
///     .with_read_attempts(3);
///
/// assert_eq!(config.read_attempts(), 3);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    client_id: String,
    user_agent: String,
    timeout: Duration,
    connect_timeout: Duration,
    read_attempts: u32,
    base_url: String,
    curl_binary: String,
    browser_profile: String,
    proxy: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_id: "appie-ios".to_owned(),
            user_agent: "Appie/9.28".to_owned(),
            timeout: Duration::from_secs(20),
            connect_timeout: Duration::from_secs(5),
            read_attempts: 2,
            base_url: "https://api.ah.nl".to_owned(),
            curl_binary: "curl-impersonate".to_owned(),
            browser_profile: "chrome142".to_owned(),
            proxy: None,
        }
    }
}

impl Config {
    /// Creates a configuration with the defaults: client id `appie-ios`, user agent
    /// `Appie/9.28`, timeout 20 s, connect timeout 5 s, 2 read attempts,
    /// `https://api.ah.nl`, `curl-impersonate` with profile `chrome142` and no proxy.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the OAuth client id sent to the AH auth endpoints.
    #[must_use]
    pub fn with_client_id<S: Into<String>>(mut self, client_id: S) -> Self {
        self.client_id = client_id.into();
        self
    }

    /// Sets the `User-Agent` of API requests.
    #[must_use]
    pub fn with_user_agent<S: Into<String>>(mut self, user_agent: S) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Sets the total request timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Sets the connect timeout.
    #[must_use]
    pub const fn with_connect_timeout(mut self, connect_timeout: Duration) -> Self {
        self.connect_timeout = connect_timeout;
        self
    }

    /// Sets the number of attempts of reads (clamped to 1 through 3 when used). Writes are
    /// never replayed.
    #[must_use]
    pub const fn with_read_attempts(mut self, read_attempts: u32) -> Self {
        self.read_attempts = read_attempts;
        self
    }

    /// Sets the API base URL, for tests against a local server.
    #[must_use]
    pub fn with_base_url<S: Into<String>>(mut self, base_url: S) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Sets the `curl-impersonate` binary used for website requests.
    #[must_use]
    pub fn with_curl_binary<S: Into<String>>(mut self, curl_binary: S) -> Self {
        self.curl_binary = curl_binary.into();
        self
    }

    /// Sets the browser profile passed to `curl-impersonate --impersonate`.
    #[must_use]
    pub fn with_browser_profile<S: Into<String>>(mut self, browser_profile: S) -> Self {
        self.browser_profile = browser_profile.into();
        self
    }

    /// Sets a proxy for website requests only. It is passed to curl on stdin, never in argv.
    #[must_use]
    pub fn with_proxy<S: Into<String>>(mut self, proxy: S) -> Self {
        self.proxy = Some(proxy.into());
        self
    }

    /// The OAuth client id.
    #[must_use]
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// The `User-Agent` of API requests.
    #[must_use]
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }

    /// The total request timeout.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// The connect timeout.
    #[must_use]
    pub const fn connect_timeout(&self) -> Duration {
        self.connect_timeout
    }

    /// The configured number of read attempts, before clamping.
    #[must_use]
    pub const fn read_attempts(&self) -> u32 {
        self.read_attempts
    }

    /// The API base URL.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The `curl-impersonate` binary.
    #[must_use]
    pub fn curl_binary(&self) -> &str {
        &self.curl_binary
    }

    /// The browser profile.
    #[must_use]
    pub fn browser_profile(&self) -> &str {
        &self.browser_profile
    }

    /// The website proxy, when configured.
    #[must_use]
    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }

    /// The number of attempts used for reads: `read_attempts` clamped to 1 through 3.
    #[must_use]
    pub fn attempts(&self) -> u32 {
        self.read_attempts.clamp(1, 3)
    }

    /// Checks every value.
    ///
    /// # Errors
    ///
    /// Returns an error with reason `configuration` when a value is empty, contains control
    /// characters, a timeout is zero, the base URL is not an http(s) origin or the browser
    /// profile contains characters other than letters, digits, `.`, `_` and `-`.
    pub fn validate(&self) -> Result<()> {
        text("client_id", &self.client_id)?;
        text("user_agent", &self.user_agent)?;
        text("curl_binary", &self.curl_binary)?;
        text("browser_profile", &self.browser_profile)?;
        if !self
            .browser_profile
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            || self.browser_profile.starts_with('-')
        {
            return Err(Error::configuration(
                "browser_profile may only contain letters, digits, '.', '_' and '-'.",
            ));
        }
        if let Some(proxy) = &self.proxy {
            text("proxy", proxy)?;
        }
        if self.timeout.is_zero() || self.connect_timeout.is_zero() {
            return Err(Error::configuration(
                "timeout and connect_timeout must be greater than zero.",
            ));
        }
        self.validate_base_url()
    }

    fn validate_base_url(&self) -> Result<()> {
        text("base_url", &self.base_url)?;
        let rest = self
            .base_url
            .strip_prefix("https://")
            .or_else(|| self.base_url.strip_prefix("http://"))
            .ok_or_else(|| Error::configuration("base_url must start with https:// or http://."))?;
        if rest.is_empty()
            || self.base_url.ends_with('/')
            || rest.contains(['?', '#', '@', ' ', '\\'])
        {
            return Err(Error::configuration(
                "base_url must be an origin without trailing slash, userinfo, query or fragment.",
            ));
        }

        Ok(())
    }
}

fn text(name: &str, value: &str) -> Result<()> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return Err(Error::configuration(format!(
            "{name} must not be empty or contain control characters."
        )));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::Config;
    use crate::error::Reason;

    #[test]
    fn it_has_the_documented_defaults() {
        let config = Config::new();

        assert_eq!(config.client_id(), "appie-ios");
        assert_eq!(config.user_agent(), "Appie/9.28");
        assert_eq!(config.timeout(), Duration::from_secs(20));
        assert_eq!(config.connect_timeout(), Duration::from_secs(5));
        assert_eq!(config.read_attempts(), 2);
        assert_eq!(config.base_url(), "https://api.ah.nl");
        assert_eq!(config.curl_binary(), "curl-impersonate");
        assert_eq!(config.browser_profile(), "chrome142");
        assert_eq!(config.proxy(), None);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn it_clamps_read_attempts() {
        assert_eq!(Config::new().with_read_attempts(0).attempts(), 1);
        assert_eq!(Config::new().with_read_attempts(9).attempts(), 3);
        assert_eq!(Config::new().with_read_attempts(2).attempts(), 2);
    }

    #[test]
    fn it_rejects_invalid_values() {
        let invalid = [
            Config::new().with_client_id(""),
            Config::new().with_user_agent("a\nb"),
            Config::new().with_curl_binary(""),
            Config::new().with_browser_profile("--evil"),
            Config::new().with_browser_profile("chrome 142"),
            Config::new().with_proxy("http://p\r\nx"),
            Config::new().with_timeout(Duration::ZERO),
            Config::new().with_connect_timeout(Duration::ZERO),
            Config::new().with_base_url("ftp://x"),
            Config::new().with_base_url("https://"),
            Config::new().with_base_url("https://api.ah.nl/"),
            Config::new().with_base_url("https://user@api.ah.nl"),
        ];

        for config in invalid {
            let error = config.validate().expect_err("configuration is invalid");

            assert_eq!(error.reason(), Reason::Configuration, "{config:?}");
        }
    }

    #[test]
    fn it_accepts_a_local_http_base_url_and_proxy() {
        let config = Config::new()
            .with_base_url("http://127.0.0.1:8080")
            .with_proxy("socks5://127.0.0.1:9050");

        assert!(config.validate().is_ok());
        assert_eq!(config.proxy(), Some("socks5://127.0.0.1:9050"));
    }
}
