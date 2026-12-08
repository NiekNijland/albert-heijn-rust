use std::collections::VecDeque;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::Value;

use crate::support::{BoxFuture, HttpRequest, HttpResponse, Transport, TransportError};

type Reply = Result<HttpResponse, TransportError>;
type Responder = Box<dyn Fn(&HttpRequest) -> Reply + Send + Sync>;

enum Queued {
    Fixed(Reply),
    Dynamic(Responder),
}

/// [`Transport`] that replays queued replies in order and records every request. An exhausted
/// queue answers with a transport error, so unexpected extra requests fail loudly.
#[derive(Default)]
pub struct FakeTransport {
    queue: Mutex<VecDeque<Queued>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl fmt::Debug for FakeTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FakeTransport")
            .field("remaining", &self.remaining())
            .finish_non_exhaustive()
    }
}

impl FakeTransport {
    /// Creates a transport without queued replies.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn queue(&self) -> MutexGuard<'_, VecDeque<Queued>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues a response.
    pub fn push(&self, response: HttpResponse) {
        self.queue().push_back(Queued::Fixed(Ok(response)));
    }

    /// Queues a JSON response with status 200.
    pub fn push_json(&self, body: &Value) {
        self.push(HttpResponse::json(200, body));
    }

    /// Queues a response with only a status and an empty JSON object body.
    pub fn push_status(&self, status: u16) {
        self.push(HttpResponse::json(
            status,
            &Value::Object(serde_json::Map::new()),
        ));
    }

    /// Queues a connection failure.
    pub fn push_error<S: Into<String>>(&self, message: S) {
        self.queue()
            .push_back(Queued::Fixed(Err(TransportError::new(message))));
    }

    /// Queues a function that builds the reply from the request it receives.
    pub fn push_responder<F>(&self, responder: F)
    where
        F: Fn(&HttpRequest) -> Reply + Send + Sync + 'static,
    {
        self.queue().push_back(Queued::Dynamic(Box::new(responder)));
    }

    /// Number of queued replies that were not consumed yet.
    #[must_use]
    pub fn remaining(&self) -> usize {
        self.queue().len()
    }

    /// All requests received so far, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Number of requests received so far.
    #[must_use]
    pub fn request_count(&self) -> usize {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

impl Transport for FakeTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<'_, Reply> {
        let next = self.queue().pop_front();
        let reply = match next {
            Some(Queued::Fixed(reply)) => reply,
            Some(Queued::Dynamic(responder)) => responder(&request),
            None => Err(TransportError::new("No queued response")),
        };
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);

        Box::pin(async move { reply })
    }
}
