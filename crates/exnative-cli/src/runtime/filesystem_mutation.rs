fn make_local_directory(path: &[u8]) -> Result<(), &'static str> {
    let path = filesystem_path(path)?;
    std::fs::create_dir(&*path).map_err(filesystem_error)
}

fn set_local_current_directory(path: &[u8]) -> Result<(), &'static str> {
    let path = filesystem_path(path)?;
    std::env::set_current_dir(&*path).map_err(filesystem_error)
}

fn remove_local_directory(path: &[u8]) -> Result<(), &'static str> {
    let path = filesystem_path(path)?;
    std::fs::remove_dir(&*path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::DirectoryNotEmpty {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;

                if let (Ok(path), Ok(cwd)) = (std::fs::metadata(&*path), std::fs::metadata(".")) {
                    if path.dev() == cwd.dev() && path.ino() == cwd.ino() {
                        return "einval";
                    }
                }
            }
            return "eexist";
        }
        #[cfg(windows)]
        if error.raw_os_error() == Some(267) {
            return "enotdir";
        }
        filesystem_error(error)
    })
}

fn remove_local_file(path: &[u8], retry_readonly: bool) -> Result<(), &'static str> {
    let path = filesystem_path(path)?;
    let Err(error) = unlink_local_file(&path) else {
        return Ok(());
    };
    if error.kind() == std::io::ErrorKind::IsADirectory {
        return Err("eperm");
    }
    #[cfg(windows)]
    {
        if error.raw_os_error() == Some(123) {
            return Err("eacces");
        }
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            if let Ok(metadata) = std::fs::symlink_metadata(&*path) {
                if metadata.is_dir() {
                    return Err("eperm");
                }
                let mut permissions = metadata.permissions();
                if retry_readonly && permissions.readonly() {
                    permissions.set_readonly(false);
                    std::fs::set_permissions(&*path, permissions).map_err(filesystem_error)?;
                    return unlink_local_file(&path).map_err(filesystem_error);
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = retry_readonly;
    Err(filesystem_error(error))
}

#[cfg(not(windows))]
fn unlink_local_file(path: &std::ffi::OsStr) -> std::io::Result<()> {
    std::fs::remove_file(path)
}

#[cfg(windows)]
fn unlink_local_file(path: &std::ffi::OsStr) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    const DELETE: u32 = 0x0001_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;

    // Rust's remove_file may request POSIX deletion, which can ignore read-only attributes.
    // Request deletion through the handle and open the link itself for reparse points.
    std::fs::OpenOptions::new()
        .access_mode(DELETE)
        .custom_flags(FILE_FLAG_DELETE_ON_CLOSE | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map(drop)
}
