use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crate::support::{BoxFuture, Clock};

#[derive(Debug, Default)]
struct State {
    sleeps: Vec<Duration>,
    now: i64,
}

/// [`Clock`] that records the requested sleeps instead of sleeping, and advances its time by
/// each sleep.
#[derive(Debug, Default)]
pub struct FakeClock {
    state: Mutex<State>,
}

impl FakeClock {
    /// Creates a clock at unix time 0 without recorded sleeps.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a clock that reports the given unix time in seconds.
    #[must_use]
    pub fn starting_at(now: i64) -> Self {
        Self {
            state: Mutex::new(State {
                sleeps: Vec::new(),
                now,
            }),
        }
    }

    /// Sets the unix time in seconds reported by [`Clock::now`].
    pub fn set_now(&self, now: i64) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now = now;
    }

    /// Moves the time forward without recording a sleep.
    pub fn advance(&self, seconds: i64) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.now = state.now.saturating_add(seconds);
    }

    /// The recorded sleeps in call order.
    #[must_use]
    pub fn sleeps(&self) -> Vec<Duration> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .sleeps
            .clone()
    }
}

impl Clock for FakeClock {
    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()> {
        {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.sleeps.push(duration);
            state.now = state
                .now
                .saturating_add(i64::try_from(duration.as_secs()).unwrap_or(i64::MAX));
        }

        Box::pin(async {})
    }

    fn now(&self) -> i64 {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now
    }
}
