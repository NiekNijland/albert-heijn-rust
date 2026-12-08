use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::{FetchRequest, FetchResponse, PageParser, WebsiteFetcher};
use crate::data::PageResult;
use crate::error::{Error, Reason, Result};
use crate::support::{Clock, parse_retry_after};

const ORIGIN: &str = "https://www.ah.nl";
const MAX_FETCHES: usize = 4;
const SECTIONS: [&str; 5] = ["producten", "zoeken", "allerhande", "bonus", "winkels"];

/// Fetches and parses public pages of `www.ah.nl`.
///
/// Every URL, the initial one and each redirect hop, must be `https://www.ah.nl` without
/// userinfo or port, and its path must be `/` or under `/producten`, `/zoeken`, `/allerhande`,
/// `/bonus` or `/winkels`. At most four fetches are made, then the error reason is `redirect`.
///
/// Website access is best-effort: AH can answer with a challenge or `403` at any time.
pub struct WebsiteClient {
    fetcher: Arc<dyn WebsiteFetcher>,
    clock: Arc<dyn Clock>,
    attempts: u32,
}

impl fmt::Debug for WebsiteClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebsiteClient")
            .field("attempts", &self.attempts)
            .finish_non_exhaustive()
    }
}

impl WebsiteClient {
    pub(crate) fn new(
        fetcher: Arc<dyn WebsiteFetcher>,
        clock: Arc<dyn Clock>,
        attempts: u32,
    ) -> Self {
        Self {
            fetcher,
            clock,
            attempts,
        }
    }

    /// Fetches a page by site-relative path (starting with `/`) or absolute URL.
    ///
    /// # Errors
    ///
    /// Returns `invalid_argument` for a URL outside the allowed pages (also for a redirect to
    /// one), `redirect` after too many redirects, `rate_limited` for HTTP 429 and
    /// `access_denied` for any other status other than 200 (with status and `retry_after`),
    /// `invalid_response` for non-HTML content, `access_denied` for a challenge page and
    /// `transport` when the fetcher fails.
    pub async fn page(&self, path_or_url: &str) -> Result<PageResult> {
        let mut url = if path_or_url.starts_with('/') {
            format!("{ORIGIN}{path_or_url}")
        } else {
            path_or_url.to_owned()
        };
        validate_url(&url)?;
        let jar = CookieJar::create().await?;

        for _ in 0..MAX_FETCHES {
            validate_url(&url)?;
            let response = self.fetch(&url, jar.path()).await?;
            if (300..400).contains(&response.status)
                && let Some(next) = response.redirect_url.as_deref().filter(|u| !u.is_empty())
            {
                next.clone_into(&mut url);
                continue;
            }
            if response.status != 200 {
                return Err(self.http_failure(&response));
            }
            if !response
                .content_type
                .as_deref()
                .is_some_and(|c| c.contains("text/html"))
            {
                return Err(Error::malformed(false));
            }

            return Ok(PageParser::parse(&response.body)?.into_result(url));
        }

        Err(Error::new(
            Reason::Redirect,
            "AH returned too many redirects.",
        ))
    }

    fn http_failure(&self, response: &FetchResponse) -> Error {
        let reason = if response.status == 429 {
            Reason::RateLimited
        } else {
            Reason::AccessDenied
        };

        Error::new(
            reason,
            format!("AH website request failed (HTTP {}).", response.status),
        )
        .with_status(response.status)
        .with_retry_after(self.retry_after(response))
    }

    fn retry_after(&self, response: &FetchResponse) -> Option<u64> {
        response
            .retry_after
            .as_deref()
            .and_then(|h| parse_retry_after(h, self.clock.now()))
    }

    async fn fetch(&self, url: &str, jar: &Path) -> Result<FetchResponse> {
        for attempt in 1..=self.attempts {
            let response = match self
                .fetcher
                .fetch(FetchRequest {
                    url,
                    cookie_jar: jar,
                })
                .await
            {
                Ok(response) => response,
                Err(error) if error.is_transient() && attempt < self.attempts => {
                    self.clock
                        .sleep(Duration::from_millis(250 * u64::from(attempt)))
                        .await;
                    continue;
                }
                Err(error) => return Err(error.into_error()),
            };
            let retry_after = self.retry_after(&response);
            if (response.status == 429 || response.status >= 500)
                && attempt < self.attempts
                && retry_after.is_none_or(|seconds| seconds <= 2)
            {
                self.clock
                    .sleep(Duration::from_secs(retry_after.unwrap_or(1)))
                    .await;
                continue;
            }

            return Ok(response);
        }

        Err(Error::malformed(false))
    }
}

fn invalid_url() -> Error {
    Error::invalid_argument("Only public HTTPS pages on www.ah.nl are allowed.")
}

/// Checks the URL against the allow-list.
fn validate_url(url: &str) -> Result<()> {
    if url.chars().any(|c| c <= ' ' || c == '\\' || c == '\u{7f}') {
        return Err(invalid_url());
    }
    let rest = url.strip_prefix(ORIGIN).ok_or_else(invalid_url)?;
    if !(rest.is_empty() || rest.starts_with(['/', '?', '#'])) {
        return Err(invalid_url());
    }
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    let path = if path.is_empty() { "/" } else { path };
    let in_section = path.strip_prefix('/').is_some_and(|tail| {
        SECTIONS.iter().any(|section| {
            tail.strip_prefix(section)
                .is_some_and(|after| after.is_empty() || after.starts_with('/'))
        })
    });
    if path != "/" && !in_section {
        return Err(Error::invalid_argument(
            "Use a public AH catalogue, recipe, Bonus, or store page.",
        ));
    }
    let dot_segment = path.split('/').any(|segment| {
        let decoded = segment.to_ascii_lowercase().replace("%2e", ".");
        decoded == "." || decoded == ".."
    });
    if dot_segment {
        return Err(invalid_url());
    }

    Ok(())
}

/// A private temporary file that holds the cookies of one page fetch. Removed on drop.
struct CookieJar {
    path: PathBuf,
}

impl CookieJar {
    async fn create() -> Result<Self> {
        let failed = || Error::new(Reason::Transport, "Cannot create a temporary AH session.");
        for _ in 0..8 {
            let random = RandomState::new().build_hasher().finish();
            let path = std::env::temp_dir()
                .join(format!("ah-public-{}-{random:016x}", std::process::id()));
            let mut options = tokio::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            options.mode(0o600);
            match options.open(&path).await {
                Ok(_) => return Ok(Self { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(failed()),
            }
        }

        Err(failed())
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for CookieJar {
    fn drop(&mut self) {
        std::fs::remove_file(&self.path).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::validate_url;

    #[test]
    fn it_accepts_public_pages() {
        for url in [
            "https://www.ah.nl",
            "https://www.ah.nl/",
            "https://www.ah.nl?x=1",
            "https://www.ah.nl/producten",
            "https://www.ah.nl/producten/6401/groente-aardappelen?page=2#top",
            "https://www.ah.nl/zoeken?query=melk",
            "https://www.ah.nl/allerhande/recept/R-R1197537/x",
            "https://www.ah.nl/bonus",
            "https://www.ah.nl/winkels/albert-heijn",
        ] {
            assert!(validate_url(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn it_rejects_everything_else() {
        for url in [
            "https://evil.example/",
            "https://www.ah.nl.evil.example/producten",
            "https://secret@www.ah.nl/producten",
            "http://www.ah.nl/producten",
            "https://www.ah.nl:443/producten",
            "HTTPS://www.ah.nl/producten",
            "https://www.ah.nl/producten\nheader=x",
            "https://www.ah.nl/pro ducten",
            "https://www.ah.nl/producten\\x",
            "https://www.ah.nl//producten",
            "https://www.ah.nl/producten-x",
            "https://www.ah.nl/mijn/account",
            "https://www.ah.nl/producten/../mijn",
            "https://www.ah.nl/producten/%2e%2E/mijn",
            "ftp://www.ah.nl/producten",
            "",
        ] {
            assert!(validate_url(url).is_err(), "{url:?}");
        }
    }

    proptest::proptest! {
        #[test]
        fn it_never_panics_and_only_accepts_the_origin(url in "\\PC*") {
            if validate_url(&url).is_ok() {
                proptest::prop_assert!(url.starts_with("https://www.ah.nl"));
                proptest::prop_assert!(!url.contains(['\\', ' ', '\n']));
            }
        }

        #[test]
        fn it_accepts_every_plain_path_in_a_section(tail in "[a-z0-9-]{0,20}") {
            let url = format!("https://www.ah.nl/producten/{tail}");
            proptest::prop_assert!(validate_url(&url).is_ok());
        }
    }
}
