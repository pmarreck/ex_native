fn copy_local_file(
    source: &[u8],
    destination: &[u8],
    limit: Option<u64>,
) -> Result<i64, &'static str> {
    use std::io::Read;

    let limit = limit.ok_or("badarg")?;
    let source = filesystem_path(source)?;
    let source_file = std::fs::File::open(&*source).map_err(|error| {
        if cfg!(windows) && std::fs::metadata(&*source).is_ok_and(|metadata| metadata.is_dir()) {
            "eisdir"
        } else {
            filesystem_error(error)
        }
    })?;
    if source_file.metadata().map_err(filesystem_error)?.is_dir() {
        return Err("eisdir");
    }
    let destination = filesystem_path(destination)?;
    let mut destination_file = std::fs::File::create(&*destination).map_err(|error| {
        if cfg!(windows) && std::fs::metadata(&*destination).is_ok_and(|metadata| metadata.is_dir())
        {
            "eisdir"
        } else {
            filesystem_error(error)
        }
    })?;

    let bytes = std::io::copy(&mut source_file.take(limit), &mut destination_file)
        .map_err(filesystem_error)?;
    i64::try_from(bytes).map_err(|_| "system_limit")
}
