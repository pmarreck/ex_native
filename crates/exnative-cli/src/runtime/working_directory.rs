fn working_directory() -> Result<Option<String>, &'static str> {
    use std::io::ErrorKind;
    let cwd = std::env::current_dir().map_err(|error| match error.kind() {
        ErrorKind::NotFound => "enoent",
        ErrorKind::PermissionDenied => "eacces",
        ErrorKind::NotADirectory => "enotdir",
        ErrorKind::InvalidInput => "einval",
        ErrorKind::OutOfMemory => "enomem",
        _ => "eio",
    })?;
    let Some(path) = cwd.into_os_string().into_string().ok() else {
        return Ok(None);
    };
    if cfg!(windows) {
        let mut path = path.replace('\\', "/");
        if let [drive, b':', b'/', ..] = path.as_bytes()
            && drive.is_ascii_alphabetic()
        {
            path[..1].make_ascii_lowercase();
        }
        Ok(Some(path))
    } else {
        Ok(Some(path))
    }
}
