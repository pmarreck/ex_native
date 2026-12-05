fn read_local_link<T>(path: &[u8], point: impl Fn(u32) -> T) -> Result<List<T>, &'static str> {
    let target = read_local_link_text(path)?;
    let characters: Vec<_> = target.chars().map(u32::from).map(point).collect();
    Ok(List::from_values(characters.into_iter()))
}

fn read_local_link_text(path: &[u8]) -> Result<String, &'static str> {
    let path = filesystem_path(path)?;
    let target = symlink_target(&path).map_err(filesystem_error)?;
    let target = target
        .into_os_string()
        .into_string()
        .map_err(|_| "einval")?;
    #[cfg(windows)]
    let target = {
        let slashes = target.replace('\\', "/");
        let mut target = if let Some(unc) = slashes.strip_prefix("//?/UNC/") {
            format!("//{unc}")
        } else if let Some(path) = slashes.strip_prefix("//?/") {
            path.to_owned()
        } else {
            slashes
        };
        if target.as_bytes().get(1) == Some(&b':') {
            target[..1].make_ascii_lowercase();
        }
        target
    };
    Ok(target)
}

#[cfg(unix)]
fn symlink_target(path: &std::ffi::OsStr) -> std::io::Result<std::path::PathBuf> {
    std::fs::read_link(path)
}

#[cfg(windows)]
fn symlink_target(path: &std::ffi::OsStr) -> std::io::Result<std::path::PathBuf> {
    if !std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    std::fs::canonicalize(path)
}
