use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::error::{Error, Reason};
use crate::support::BoxFuture;
use crate::website::{FetchError, FetchRequest, FetchResponse, WebsiteFetcher};

type Reply = Result<FetchResponse, FetchError>;

/// [`WebsiteFetcher`] that replays queued replies and records the requested URLs and cookie
/// jars. An exhausted queue answers with a `transport` error.
#[derive(Debug, Default)]
pub struct FakeFetcher {
    queue: Mutex<VecDeque<Reply>>,
    urls: Mutex<Vec<String>>,
    jars: Mutex<Vec<String>>,
}

impl FakeFetcher {
    /// Creates a fetcher without queued replies.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn queue(&self) -> MutexGuard<'_, VecDeque<Reply>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a reply.
    pub fn push(&self, reply: Reply) {
        self.queue().push_back(reply);
    }

    /// Queues a `200 text/html` page.
    pub fn push_html<S: Into<String>>(&self, body: S) {
        self.push(Ok(FetchResponse {
            status: 200,
            content_type: Some("text/html; charset=utf-8".to_owned()),
            body: body.into(),
            ..FetchResponse::default()
        }));
    }

    /// Queues an answer with the given status and an HTML body.
    pub fn push_status(&self, status: u16, retry_after: Option<&str>) {
        self.push(Ok(FetchResponse {
            status,
            content_type: Some("text/html".to_owned()),
            retry_after: retry_after.map(str::to_owned),
            ..FetchResponse::default()
        }));
    }

    /// Queues a redirect.
    pub fn push_redirect<S: Into<String>>(&self, status: u16, location: S) {
        self.push(Ok(FetchResponse {
            status,
            redirect_url: Some(location.into()),
            content_type: Some("text/html".to_owned()),
            ..FetchResponse::default()
        }));
    }

    /// Queues a transient failure, like a curl timeout.
    pub fn push_transient_failure(&self) {
        self.push(Err(FetchError::transient(Error::new(
            Reason::Transport,
            "curl-impersonate failed (exit 28). Verify the configured binary and browser profile.",
        ))));
    }

    /// The URLs fetched so far, in order.
    #[must_use]
    pub fn urls(&self) -> Vec<String> {
        self.urls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The cookie jar paths of the fetches so far; they are equal within one page fetch.
    #[must_use]
    pub fn cookie_jars(&self) -> Vec<String> {
        self.jars
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl WebsiteFetcher for FakeFetcher {
    fn fetch<'a>(&'a self, request: FetchRequest<'a>) -> BoxFuture<'a, Reply> {
        self.urls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.url.to_owned());
        self.jars
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.cookie_jar.to_string_lossy().into_owned());
        let reply = self.queue().pop_front().unwrap_or_else(|| {
            Err(FetchError::fatal(Error::new(
                Reason::Transport,
                "No queued response",
            )))
        });

        Box::pin(async move { reply })
    }
}
