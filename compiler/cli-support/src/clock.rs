//! Provides the clock that times PLC task execution.
//!
//! The VM measures how long each task runs (for its watchdog and execution
//! statistics) with a clock the caller passes to `run_round`. The VM crate
//! cannot read the operating system's clock itself: it is meant to build
//! without the standard library (ADR-0010). Every command line program that
//! runs the VM uses [`InstantClock`], so its watchdog sees real time.

use ironplc_vm::Clock;
use std::time::{Duration, Instant};

/// A [`Clock`] that reads the operating system's monotonic clock, in
/// microseconds since the clock was created.
#[derive(Clone, Copy, Debug)]
pub struct InstantClock {
    origin: Instant,
}

impl InstantClock {
    /// A clock that reads 0 now.
    pub fn new() -> Self {
        InstantClock {
            origin: Instant::now(),
        }
    }
}

impl Default for InstantClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for InstantClock {
    fn now(&mut self) -> Duration {
        self.origin.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_when_read_twice_then_second_reading_not_earlier() {
        let mut clock = InstantClock::default();
        let first = clock.now();
        let second = clock.now();
        assert!(second >= first);
    }

    #[test]
    fn now_when_time_passes_then_advances_by_at_least_that_time() {
        let mut clock = InstantClock::new();
        let before = clock.now();
        std::thread::sleep(Duration::from_millis(2));
        let after = clock.now();
        assert!(after - before >= Duration::from_millis(2));
    }
}
