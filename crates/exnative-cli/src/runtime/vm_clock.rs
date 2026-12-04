use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, OnceLock};

// OTP's default multi-time-warp mode checks for OS clock changes at least
// once a minute. A native clock observes them on reads after that interval.
const CLOCK_CHECK_INTERVAL_NS: i64 = 60 * 1_000_000_000;

struct ExnVmClock {
    offset: AtomicI64,
    sampled_at: AtomicI64,
    refresh: Mutex<()>,
}

struct ExnClockSample {
    earliest_offset: i64,
    latest_offset: i64,
    sampled_at: i64,
}

impl ExnClockSample {
    fn read() -> Self {
        let before = exn_monotonic_native();
        let wall = exn_os_native();
        let after = exn_monotonic_native();
        Self {
            earliest_offset: wall.saturating_sub(after),
            latest_offset: wall.saturating_sub(before),
            sampled_at: after,
        }
    }

    fn midpoint(&self) -> i64 {
        self.earliest_offset.midpoint(self.latest_offset)
    }
}

impl ExnVmClock {
    fn start() -> Self {
        let sample = ExnClockSample::read();
        Self {
            offset: AtomicI64::new(sample.midpoint()),
            sampled_at: AtomicI64::new(sample.sampled_at),
            refresh: Mutex::new(()),
        }
    }

    fn check_due(&self) -> bool {
        exn_monotonic_native().saturating_sub(self.sampled_at.load(Ordering::Acquire))
            >= CLOCK_CHECK_INTERVAL_NS
    }

    fn offset(&self) -> i64 {
        if self.check_due() {
            let _refresh = self.refresh.lock().unwrap();
            if self.check_due() {
                let sample = ExnClockSample::read();
                let previous = self.offset.load(Ordering::Acquire);
                // A sample consistent with the old offset gives no evidence
                // of a change. Keep the same offset within that interval.
                if !(sample.earliest_offset..=sample.latest_offset).contains(&previous) {
                    self.offset.store(sample.midpoint(), Ordering::Release);
                }
                self.sampled_at.store(sample.sampled_at, Ordering::Release);
            }
        }
        self.offset.load(Ordering::Acquire)
    }
}

fn exn_time_offset_native() -> i64 {
    static CLOCK: OnceLock<ExnVmClock> = OnceLock::new();
    CLOCK.get_or_init(ExnVmClock::start).offset()
}

fn exn_system_native() -> i64 {
    let offset = exn_time_offset_native();
    exn_monotonic_native().saturating_add(offset)
}
