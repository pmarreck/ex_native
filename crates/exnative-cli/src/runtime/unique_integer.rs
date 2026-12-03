fn unique_integer(positive: bool, monotonic: bool) -> Result<i64, RuntimeError> {
    use std::sync::atomic::{AtomicI64, Ordering};
    static ORDINARY: AtomicI64 = AtomicI64::new(0);
    static MONOTONIC: AtomicI64 = AtomicI64::new(0);
    let counter = if monotonic { &MONOTONIC } else { &ORDINARY };
    let sequence = counter
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(1)
        })
        .map_err(|_| RuntimeError::SystemLimit)?;
    Ok(if positive {
        sequence + 1
    } else {
        i64::MIN + sequence
    })
}
