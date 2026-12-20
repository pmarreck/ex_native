// The pinned nanosecond VM starts one second into its internal clock
// and stops at the last complete second representable by a signed i64.
// Relative timers round the current instant up to the next millisecond
// tick. Compare the deadline in u128 so large input delays cannot wrap.
fn exn_relative_timer_fits(delay_ms: u64, elapsed: std::time::Duration) -> bool {
    const SPAN_MS: u128 = (i64::MAX as u128 / 1_000_000_000 - 1) * 1_000;
    let tick = elapsed.as_nanos().div_ceil(1_000_000);
    tick + u128::from(delay_ms) <= SPAN_MS
}
