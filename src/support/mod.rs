//! Infrastructure: HTTP transport, clock and the building blocks of the request pipeline.
//!
//! These are the extension points of the crate. They are public so tests and consumers can
//! replace them.

mod clock;
pub(crate) mod dates;
mod retry_after;
mod transport;

pub use clock::{Clock, TokioClock};
pub(crate) use retry_after::parse_retry_after;
pub use transport::{
    BoxFuture, HttpRequest, HttpResponse, Method, ReqwestTransport, Transport, TransportError,
};
