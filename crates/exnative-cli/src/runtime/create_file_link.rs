fn create_local_link(existing: &[u8], new: &[u8], symbolic: bool) -> Result<(), &'static str> {
    let existing = filesystem_path(existing)?;
    let new = filesystem_path(new)?;
    if symbolic {
        create_local_symlink(&existing, &new)
    } else {
        std::fs::hard_link(&*existing, &*new)
    }
    .map_err(filesystem_error)
}

#[cfg(unix)]
fn create_local_symlink(existing: &std::ffi::OsStr, new: &std::ffi::OsStr) -> std::io::Result<()> {
    std::os::unix::fs::symlink(existing, new)
}

#[cfg(windows)]
fn create_local_symlink(existing: &std::ffi::OsStr, new: &std::ffi::OsStr) -> std::io::Result<()> {
    let existing = std::path::absolute(existing)?;
    if existing.is_dir() {
        std::os::windows::fs::symlink_dir(existing, new)
    } else {
        std::os::windows::fs::symlink_file(existing, new)
    }
}
