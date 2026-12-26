// erlang:monotonic_time/0,1, system_time/0,1 and convert_time_unit/3. The
// native unit is the nanosecond, as on BEAM under Linux. Monotonic time
// counts from program startup, which erlang allows: its origin
// is unspecified, and only differences between readings mean anything.
fn exn_monotonic_native() -> i64 {
    i64::try_from(exn_monotonic_origin().elapsed().as_nanos()).unwrap_or(i64::MAX)
}

fn exn_monotonic_origin() -> std::time::Instant {
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *ORIGIN.get_or_init(std::time::Instant::now)
}

fn exn_os_native() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_nanos()).unwrap_or(i64::MAX),
        Err(before) => -i64::try_from(before.duration().as_nanos()).unwrap_or(i64::MAX),
    }
}

// Rounded down, as erlang:convert_time_unit/3 rounds. Both factors fit in 64
// bits, so their product fits in 128.
fn exn_convert_time(time: i64, from: i64, to: i64) -> i128 {
    (i128::from(time) * i128::from(to)).div_euclid(i128::from(from))
}

// For a unit that is no finer than `from`, whose result fits.
fn exn_coarser_time(time: i64, from: i64, to: i64) -> i64 {
    exn_convert_time(time, from, to) as i64
}

// The parts per second of a time unit that erlang's time functions name.
fn exn_time_unit_atom(unit: &str) -> Option<i64> {
    match unit {
        "second" | "seconds" => Some(1),
        "millisecond" | "milli_seconds" => Some(1_000),
        "microsecond" | "micro_seconds" => Some(1_000_000),
        "nanosecond" | "nano_seconds" | "native" | "perf_counter" => Some(1_000_000_000),
        _ => None,
    }
}
