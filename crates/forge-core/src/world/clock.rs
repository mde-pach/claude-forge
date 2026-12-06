//! Time: the wall clock (for records, logs and freshness). Monotonic time (budgets, timings) is not the world's
//! state: code reads `Instant::now` directly.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The clock. Wall time is read only here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Clock;

impl Clock {
    /// The current wall-clock time.
    pub fn now(&self) -> SystemTime {
        #[expect(clippy::disallowed_methods, reason = "the Clock port is the one place wall time is read")]
        SystemTime::now()
    }

    /// The current wall-clock time since the Unix epoch (zero for a clock set before 1970).
    pub fn since_epoch(&self) -> Duration {
        self.now().duration_since(UNIX_EPOCH).unwrap_or_default()
    }
}
