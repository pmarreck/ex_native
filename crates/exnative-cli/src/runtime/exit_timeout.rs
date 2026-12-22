const EXIT_TIMEOUT_NAME: &str = "EXN_EXIT_FLUSH_TIMEOUT_MS";
/// Less than most systems give a program that they stop.
const DEFAULT_EXIT_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a program that has ended waits for peers to take what its sends have
/// left, or None for as long as they need, as in OTP. There, a peer that reads
/// nothing keeps the program for good.
fn exit_timeout(value: Option<&std::ffi::OsStr>) -> io::Result<Option<Duration>> {
    let Some(value) = value else {
        return Ok(Some(DEFAULT_EXIT_TIMEOUT));
    };
    let value = value.to_str().unwrap_or_default();
    if value == "infinity" {
        return Ok(None);
    }
    let milliseconds = value.parse().map_err(|_| {
        io::Error::new(
            ErrorKind::InvalidInput,
            format!("{EXIT_TIMEOUT_NAME} requires a number of milliseconds or infinity"),
        )
    })?;
    Ok(Some(Duration::from_millis(milliseconds)))
}
