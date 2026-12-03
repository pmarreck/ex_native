fn read_local_file(path: &[u8]) -> Result<Binary, &'static str> {
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStrExt;
        if path.contains(&0) {
            return Err("badarg");
        }
        std::ffi::OsStr::from_bytes(path)
    };
    #[cfg(windows)]
    let windows_path = windows_file_read_path(path)?;
    #[cfg(windows)]
    let path = {
        let trimmed = windows_path.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() || trimmed.ends_with(':') {
            windows_path.as_ref()
        } else {
            trimmed
        }
    };
    match std::fs::read(path) {
        Ok(contents) => Ok(Binary::from_buffer(contents)),
        Err(error) => {
            if cfg!(windows) && std::fs::metadata(path).is_ok_and(|metadata| metadata.is_dir()) {
                return Err("eisdir");
            }
            Err(filesystem_error(error))
        }
    }
}

#[cfg(windows)]
fn windows_file_read_path(bytes: &[u8]) -> Result<std::borrow::Cow<'_, str>, &'static str> {
    use std::borrow::Cow;
    let bytes = if let Some(nul) = bytes.iter().position(|&byte| byte == 0) {
        if bytes[nul..].iter().any(|&byte| byte != 0) {
            return Err("einval");
        }
        &bytes[..nul]
    } else {
        bytes
    };
    if bytes.is_empty() {
        return Err("enoent");
    }
    Ok(match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => Cow::Owned(bytes.iter().copied().map(char::from).collect()),
    })
}
