fn read_local_file(path: &[u8]) -> Result<Binary, &'static str> {
    let path = filesystem_path(path)?;
    let path: &std::ffi::OsStr = path.as_ref();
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
