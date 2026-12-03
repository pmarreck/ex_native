fn write_local_file(
    path: &[u8],
    bytes: &[u8],
    modes: impl Iterator<Item = &'static str>,
    public: bool,
) -> Result<(), &'static str> {
    use std::io::Write;

    let path = filesystem_path(path)?;
    let (mut append, mut exclusive, mut read, mut sync, mut utf8, mut raw) =
        (false, false, false, false, false, false);
    for mode in modes {
        match mode {
            "append" => append = true,
            "exclusive" => exclusive = true,
            "read" => read = true,
            "sync" => sync = true,
            "utf8" => utf8 = public,
            "raw" => raw = true,
            "directory" => return Err("einval"),
            "ram" | "compressed" => return Err("enotsup"),
            _ => (),
        }
    }

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .read(read)
        .append(append)
        .create(true)
        .create_new(exclusive)
        .truncate(!read && !append)
        .open(&*path)
        .map_err(|error| {
            if cfg!(windows) && std::fs::metadata(&*path).is_ok_and(|metadata| metadata.is_dir()) {
                "eisdir"
            } else {
                filesystem_error(error)
            }
        })?;
    if utf8 && !raw && !bytes.is_ascii() {
        let characters: String = bytes.iter().copied().map(char::from).collect();
        file.write_all(characters.as_bytes())
            .map_err(filesystem_error)?;
    } else {
        file.write_all(bytes).map_err(filesystem_error)?;
    }
    if sync {
        file.sync_all().map_err(filesystem_error)?;
    }
    Ok(())
}
