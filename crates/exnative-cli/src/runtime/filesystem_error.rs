fn filesystem_error(error: std::io::Error) -> &'static str {
    use std::io::ErrorKind;

    #[cfg(unix)]
    if error.raw_os_error() == Some(1) {
        return "eperm";
    }
    #[cfg(windows)]
    {
        const ERROR_INVALID_NAME: i32 = 123;
        const ERROR_DIRECTORY: i32 = 267;
        match error.raw_os_error() {
            Some(ERROR_INVALID_NAME) => return "enoent",
            Some(ERROR_DIRECTORY) => return "eio",
            _ => {}
        }
    }

    #[cfg(target_os = "linux")]
    const ELOOP: i32 = 40;
    #[cfg(target_os = "linux")]
    const EILSEQ: i32 = 84;
    #[cfg(target_os = "macos")]
    const ELOOP: i32 = 62;
    #[cfg(target_os = "macos")]
    const EILSEQ: i32 = 92;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    match error.raw_os_error() {
        Some(ELOOP) => return "eloop",
        Some(EILSEQ) => return "eilseq",
        _ => {}
    }
    match error.kind() {
        ErrorKind::NotFound => "enoent",
        ErrorKind::PermissionDenied => "eacces",
        ErrorKind::NotADirectory => "enotdir",
        ErrorKind::IsADirectory => "eisdir",
        ErrorKind::InvalidInput => "einval",
        ErrorKind::OutOfMemory => "enomem",
        ErrorKind::AlreadyExists => "eexist",
        ErrorKind::DirectoryNotEmpty => "enotempty",
        ErrorKind::ReadOnlyFilesystem => "erofs",
        ErrorKind::StorageFull => "enospc",
        ErrorKind::CrossesDevices => "exdev",
        _ => "eio",
    }
}
