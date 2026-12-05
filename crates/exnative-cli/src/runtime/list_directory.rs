fn list_local_directory<T>(
    path: &[u8],
    make: impl Fn(u32) -> T,
) -> Result<List<List<T>>, &'static str> {
    let mut names = Vec::new();
    for name in local_directory_entries(path)? {
        let characters: Vec<_> = name?.chars().map(u32::from).map(&make).collect();
        names.push(List::from_values(characters.into_iter()));
    }
    Ok(List::from_values(names.into_iter()))
}

fn local_directory_names(path: &[u8]) -> Result<Vec<String>, &'static str> {
    local_directory_entries(path)?.collect()
}

fn local_directory_entries(
    path: &[u8],
) -> Result<impl Iterator<Item = Result<String, &'static str>>, &'static str> {
    let path = filesystem_path(path)?;
    let entries = std::fs::read_dir(&*path).map_err(filesystem_error)?;
    Ok(entries.filter_map(|entry| match entry {
        // The default UTF-8 filename policy omits entries with raw names.
        Ok(entry) => entry.file_name().into_string().ok().map(Ok),
        Err(error) => Some(Err(filesystem_error(error))),
    }))
}
