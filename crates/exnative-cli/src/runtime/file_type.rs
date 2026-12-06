#[cfg(any(unix, windows))]
fn local_file_type(path: &[u8], follow: bool) -> Result<&'static str, &'static str> {
    let path = filesystem_path(path)?;
    let metadata = if follow {
        std::fs::metadata(&*path)
    } else {
        std::fs::symlink_metadata(&*path)
    }
    .map_err(filesystem_error)?;
    Ok(file_type_atom(metadata.file_type()))
}

fn file_type_atom(kind: std::fs::FileType) -> &'static str {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if kind.is_char_device() || kind.is_block_device() {
            return "device";
        }
    }
    if kind.is_file() {
        "regular"
    } else if kind.is_dir() {
        "directory"
    } else if kind.is_symlink() {
        "symlink"
    } else {
        "other"
    }
}
