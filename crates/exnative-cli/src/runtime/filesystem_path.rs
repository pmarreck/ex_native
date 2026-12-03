#[cfg(unix)]
fn filesystem_path(bytes: &[u8]) -> Result<std::borrow::Cow<'_, std::ffi::OsStr>, &'static str> {
    use std::os::unix::ffi::OsStrExt;
    if bytes.contains(&0) {
        return Err("badarg");
    }
    Ok(std::borrow::Cow::Borrowed(std::ffi::OsStr::from_bytes(
        bytes,
    )))
}

#[cfg(windows)]
fn filesystem_path(bytes: &[u8]) -> Result<std::borrow::Cow<'_, std::ffi::OsStr>, &'static str> {
    use std::{borrow::Cow, ffi::OsStr};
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
        Ok(text) => Cow::Borrowed(OsStr::new(trim_windows_file_path(text))),
        Err(_) => {
            let latin1: String = bytes.iter().copied().map(char::from).collect();
            Cow::Owned(trim_windows_file_path(&latin1).into())
        }
    })
}

#[cfg(windows)]
fn trim_windows_file_path(path: &str) -> &str {
    let trimmed = path.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || trimmed.ends_with(':') {
        path
    } else {
        trimmed
    }
}
