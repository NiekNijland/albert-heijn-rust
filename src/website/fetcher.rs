use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::config::Config;
use crate::error::{Error, Reason, Result};
use crate::support::BoxFuture;

/// Exit codes of curl that are worth a retry: resolve, connect, partial file, timeout, TLS,
/// empty reply, send/receive errors and HTTP/2 stream errors.
const TRANSIENT_EXIT_CODES: [i32; 9] = [6, 7, 18, 28, 35, 52, 55, 56, 92];

/// One request of a [`WebsiteFetcher`].
#[derive(Debug, Clone, Copy)]
pub struct FetchRequest<'a> {
    /// The absolute URL, already validated.
    pub url: &'a str,
    /// A private file that holds the cookies of this page fetch across redirects and retries.
    pub cookie_jar: &'a Path,
}

/// The answer to a [`FetchRequest`]. Redirects are reported, never followed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FetchResponse {
    /// HTTP status, 0 when unknown.
    pub status: u16,
    /// The redirect target of a 3xx answer.
    pub redirect_url: Option<String>,
    /// The `Content-Type` header.
    pub content_type: Option<String>,
    /// The raw `Retry-After` header.
    pub retry_after: Option<String>,
    /// The response body.
    pub body: String,
}

/// A failure of a [`WebsiteFetcher`], marked transient when a retry makes sense.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchError {
    error: Error,
    transient: bool,
}

impl FetchError {
    /// A failure that is worth retrying, such as a connect timeout.
    #[must_use]
    pub const fn transient(error: Error) -> Self {
        Self {
            error,
            transient: true,
        }
    }

    /// A failure that is not retried.
    #[must_use]
    pub const fn fatal(error: Error) -> Self {
        Self {
            error,
            transient: false,
        }
    }

    /// True when a retry makes sense.
    #[must_use]
    pub const fn is_transient(&self) -> bool {
        self.transient
    }

    /// The underlying error.
    #[must_use]
    pub fn into_error(self) -> Error {
        self.error
    }
}

impl From<Error> for FetchError {
    fn from(error: Error) -> Self {
        Self::fatal(error)
    }
}

/// Fetches one URL without following redirects.
///
/// The default implementation is [`CurlImpersonateFetcher`]. Retries, redirect handling and
/// URL validation are done by the page client, so implementations only perform one fetch.
pub trait WebsiteFetcher: Send + Sync {
    /// Fetches the URL once.
    fn fetch<'a>(
        &'a self,
        request: FetchRequest<'a>,
    ) -> BoxFuture<'a, std::result::Result<FetchResponse, FetchError>>;
}

/// Fetcher that runs `curl-impersonate` as a child process.
///
/// The curl configuration, including any proxy with credentials, goes to the process on stdin
/// (`--config -`) and never into its arguments. Proxy environment variables are cleared for the
/// child.
#[derive(Debug, Clone)]
pub struct CurlImpersonateFetcher {
    binary: String,
    browser_profile: String,
    proxy: Option<String>,
    timeout: Duration,
    connect_timeout: Duration,
}

impl CurlImpersonateFetcher {
    /// Creates a fetcher with the binary, browser profile, proxy and timeouts of the
    /// configuration.
    #[must_use]
    pub fn new(config: &Config) -> Self {
        Self {
            binary: config.curl_binary().to_owned(),
            browser_profile: config.browser_profile().to_owned(),
            proxy: config.proxy().map(str::to_owned),
            timeout: config.timeout(),
            connect_timeout: config.connect_timeout(),
        }
    }

    /// The curl configuration sent on stdin.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` when a value contains CR, LF or NUL.
    pub fn curl_config(&self, request: &FetchRequest<'_>) -> Result<String> {
        let jar = request.cookie_jar.to_string_lossy();
        let mut lines = vec![
            "silent".to_owned(),
            "show-error".to_owned(),
            "compressed".to_owned(),
            format!("url = {}", quote(request.url)?),
            format!("connect-timeout = {}", self.connect_timeout.as_secs().max(1)),
            format!("max-time = {}", self.timeout.as_secs().max(1)),
            "max-filesize = 8000000".to_owned(),
            format!("cookie = {}", quote(&jar)?),
            format!("cookie-jar = {}", quote(&jar)?),
            r#"write-out = "\n%{http_code}\t%{redirect_url}\t%{content_type}\t%header{retry-after}""#
                .to_owned(),
        ];
        if let Some(proxy) = &self.proxy {
            lines.push(format!("proxy = {}", quote(proxy)?));
        }

        Ok(lines.join("\n") + "\n")
    }

    async fn run(
        &self,
        request: FetchRequest<'_>,
    ) -> std::result::Result<FetchResponse, FetchError> {
        let config = self.curl_config(&request)?;
        let output = self.spawn(config).await?;
        if !output.status.success() {
            let message = output.status.code().map_or_else(
                || {
                    "curl-impersonate was terminated. Verify the configured binary and browser profile."
                        .to_owned()
                },
                |code| {
                    format!(
                        "curl-impersonate failed (exit {code}). Verify the configured binary and browser profile."
                    )
                },
            );
            let error = Error::new(Reason::Transport, message);
            let transient = output
                .status
                .code()
                .is_some_and(|code| TRANSIENT_EXIT_CODES.contains(&code));

            return Err(if transient {
                FetchError::transient(error)
            } else {
                FetchError::fatal(error)
            });
        }

        Ok(parse_output(&output.stdout)?)
    }

    async fn spawn(&self, config: String) -> std::result::Result<std::process::Output, FetchError> {
        let failed = || {
            FetchError::fatal(Error::new(
                Reason::Transport,
                "curl-impersonate could not complete the AH request. Verify the curl-impersonate binary and network.",
            ))
        };
        let mut command = Command::new(&self.binary);
        command
            .args([
                "-q",
                "--impersonate",
                &self.browser_profile,
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for name in [
            "HTTP_PROXY",
            "HTTPS_PROXY",
            "ALL_PROXY",
            "http_proxy",
            "https_proxy",
            "all_proxy",
        ] {
            command.env_remove(name);
        }
        let mut child = command.spawn().map_err(|_error| failed())?;
        let mut stdin = child.stdin.take().ok_or_else(failed)?;
        let wait = async move {
            stdin.write_all(config.as_bytes()).await.ok();
            drop(stdin);
            child.wait_with_output().await
        };

        tokio::time::timeout(self.timeout + Duration::from_secs(5), wait)
            .await
            .map_err(|_error| failed())?
            .map_err(|_error| failed())
    }
}

impl WebsiteFetcher for CurlImpersonateFetcher {
    fn fetch<'a>(
        &'a self,
        request: FetchRequest<'a>,
    ) -> BoxFuture<'a, std::result::Result<FetchResponse, FetchError>> {
        Box::pin(self.run(request))
    }
}

/// Splits curl's output into the body and the write-out metadata line.
fn parse_output(stdout: &[u8]) -> Result<FetchResponse> {
    let end = stdout
        .iter()
        .rposition(|byte| *byte != b'\n')
        .map_or(0, |index| index + 1);
    let trimmed = stdout.get(..end).unwrap_or_default();
    let split = trimmed
        .iter()
        .rposition(|byte| *byte == b'\n')
        .ok_or_else(|| Error::malformed(false))?;
    let (body, metadata) = trimmed.split_at(split);
    let metadata = String::from_utf8_lossy(metadata.get(1..).unwrap_or_default()).into_owned();
    let mut fields = metadata.split('\t');
    let status = fields
        .next()
        .and_then(|s| s.trim().parse::<u16>().ok())
        .unwrap_or(0);
    let mut optional = || fields.next().filter(|s| !s.is_empty()).map(str::to_owned);

    Ok(FetchResponse {
        status,
        redirect_url: optional(),
        content_type: optional(),
        retry_after: optional(),
        body: String::from_utf8_lossy(body).into_owned(),
    })
}

/// Quotes a value for a curl config file. CR, LF and NUL are rejected.
fn quote(value: &str) -> Result<String> {
    if value.contains(['\r', '\n', '\0']) {
        return Err(Error::invalid_argument(
            "Newlines and null bytes are not allowed in curl configuration.",
        ));
    }

    Ok(format!(
        "\"{}\"",
        value.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

#[cfg(test)]
mod tests {
    use super::{parse_output, quote};

    #[test]
    fn it_quotes_and_rejects_control_characters() {
        assert_eq!(quote(r#"a"b\c"#).unwrap(), r#""a\"b\\c""#);
        for bad in ["a\nb", "a\rb", "a\0b"] {
            assert!(quote(bad).is_err());
        }
    }

    #[test]
    fn it_splits_body_and_metadata() {
        let response =
            parse_output(b"<html></html>\n200\t\ttext/html; charset=utf-8\t120").unwrap();

        assert_eq!(response.status, 200);
        assert_eq!(response.redirect_url, None);
        assert_eq!(
            response.content_type.as_deref(),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(response.retry_after.as_deref(), Some("120"));
        assert_eq!(response.body, "<html></html>");
    }

    #[test]
    fn it_needs_a_metadata_line() {
        assert!(parse_output(b"").is_err());
        assert!(parse_output(b"no newline").is_err());
    }
}
