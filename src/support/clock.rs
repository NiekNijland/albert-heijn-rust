use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::BoxFuture;

/// Source of time and sleeping, injectable so tests assert exact sleep sequences without
/// waiting.
///
/// Sleeps are plain futures: dropping the future aborts the sleep immediately.
pub trait Clock: Send + Sync {
    /// Sleeps for the given duration.
    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()>;

    /// Current time as unix seconds. Used to resolve `Retry-After` dates and token expiry.
    fn now(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    }
}

/// Clock backed by `tokio::time::sleep` and the system time.
#[derive(Debug, Clone, Copy, Default)]
pub struct TokioClock;

impl Clock for TokioClock {
    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if !duration.is_zero() {
                tokio::time::sleep(duration).await;
            }
        })
    }
}
