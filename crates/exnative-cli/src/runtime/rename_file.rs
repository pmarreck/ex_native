fn rename_local_file(source: &[u8], destination: &[u8]) -> Result<(), &'static str> {
    let source = filesystem_path(source)?;
    let destination = filesystem_path(destination)?;
    rename_existing_path(&source, &destination)
}

#[cfg(unix)]
fn rename_existing_path(
    source: &std::ffi::OsStr,
    destination: &std::ffi::OsStr,
) -> Result<(), &'static str> {
    std::fs::rename(source, destination).map_err(|error| {
        if error.kind() == std::io::ErrorKind::DirectoryNotEmpty {
            "eexist"
        } else if source == std::ffi::OsStr::new("/") {
            "einval"
        } else {
            filesystem_error(error)
        }
    })
}

#[cfg(windows)]
fn rename_existing_path(
    source: &std::ffi::OsStr,
    destination: &std::ffi::OsStr,
) -> Result<(), &'static str> {
    let source = std::path::absolute(source).map_err(filesystem_error)?;
    let destination = std::path::absolute(destination).map_err(filesystem_error)?;
    let source_wide = windows_move_path(&source);
    let destination_wide = windows_move_path(&destination);
    let Err(error) = windows_move_file(&source_wide, &destination_wide, false) else {
        return Ok(());
    };
    let source_kind = std::fs::symlink_metadata(&source).map(|info| info.is_dir());
    if matches!(&source_kind, Ok(true))
        && (source.parent().is_none()
            || (destination != source && destination.starts_with(&source)))
    {
        return Err("einval");
    }
    if matches!(error.raw_os_error(), Some(5 | 80 | 183))
        && let (Ok(source_dir), Ok(destination_dir)) = (
            source_kind,
            std::fs::symlink_metadata(&destination).map(|info| info.is_dir()),
        )
    {
        return match (source_dir, destination_dir) {
            _ if source == destination => Ok(()),
            (true, false) => Err("enotdir"),
            (false, true) => Err("eisdir"),
            (true, true) => Err("eexist"),
            (false, false) => {
                windows_move_file(&source_wide, &destination_wide, true).map_err(filesystem_error)
            }
        };
    }
    Err(filesystem_error(error))
}

#[cfg(windows)]
fn windows_move_path(path: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    const BACKSLASH: u16 = b'\\' as u16;
    const LONG_PATH: [u16; 4] = [BACKSLASH, BACKSLASH, b'?' as u16, BACKSLASH];
    const DEVICE_PATH: [u16; 4] = [BACKSLASH, BACKSLASH, b'.' as u16, BACKSLASH];

    let units: Vec<_> = path
        .as_os_str()
        .encode_wide()
        .map(|unit| if unit == b'/' as u16 { BACKSLASH } else { unit })
        .collect();
    let mut native = Vec::with_capacity(units.len() + 9);
    if units.starts_with(&LONG_PATH) || units.starts_with(&DEVICE_PATH) {
        native.extend(units);
    } else if units.starts_with(&[BACKSLASH, BACKSLASH]) {
        native.extend(r"\\?\UNC\".encode_utf16());
        native.extend_from_slice(&units[2..]);
    } else {
        native.extend(LONG_PATH);
        native.extend(units);
    }
    native.push(0);
    native
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn windows_move_file(source: &[u16], destination: &[u16], replace: bool) -> std::io::Result<()> {
    #[link(name = "kernel32")]
    // SAFETY: The declaration matches the Windows WCHAR pointers, DWORD flags, BOOL result, and ABI.
    unsafe extern "system" {
        fn MoveFileExW(source: *const u16, destination: *const u16, flags: u32) -> i32;
    }

    const REPLACE_EXISTING: u32 = 0x1;
    const COPY_ALLOWED: u32 = 0x2;
    const WRITE_THROUGH: u32 = 0x8;

    if source.last() != Some(&0) || destination.last() != Some(&0) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut flags = COPY_ALLOWED | WRITE_THROUGH;
    if replace {
        flags |= REPLACE_EXISTING;
    }
    // SAFETY: Both initialized UTF-16 buffers end in NUL and outlive the call.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), flags) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
