//! Provides the clock that times PLC task execution, and the time of day.
//!
//! The VM measures how long each task runs (for its watchdog and execution
//! statistics) with a clock the caller passes to `run_round`. The VM crate
//! cannot read the operating system's clock itself: it is meant to build
//! without the standard library (ADR-0010). Every command line program that
//! runs the VM uses [`InstantClock`], so its watchdog sees real time.

use ironplc_vm::Clock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

/// The time since midnight UTC, by the operating system's clock.
pub fn time_of_day() -> Duration {
    time_of_day_at(SystemTime::now())
}

/// The time since midnight UTC at `now`. A day of the system clock always has
/// 24 hours: it counts no leap seconds. A clock set before 1970 reads as
/// midnight.
fn time_of_day_at(now: SystemTime) -> Duration {
    const DAY_SECONDS: u64 = 24 * 60 * 60;
    let since_epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    Duration::new(
        since_epoch.as_secs() % DAY_SECONDS,
        since_epoch.subsec_nanos(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_of_day_at_when_later_day_then_time_since_its_midnight() {
        // 2025-01-02 14:50:00.250 UTC.
        let now = UNIX_EPOCH + Duration::from_millis(1_735_829_400_250);
        let expected = Duration::from_millis((14 * 60 + 50) * 60 * 1000 + 250);
        assert_eq!(time_of_day_at(now), expected);
    }

    #[test]
    fn time_of_day_at_when_before_1970_then_midnight() {
        let now = UNIX_EPOCH - Duration::from_secs(1);
        assert_eq!(time_of_day_at(now), Duration::ZERO);
    }

    #[test]
    fn time_of_day_when_read_then_under_a_day() {
        assert!(time_of_day() < Duration::from_secs(24 * 60 * 60));
    }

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
