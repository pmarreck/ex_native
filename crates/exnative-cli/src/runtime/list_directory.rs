fn list_local_directory<T>(
    path: &[u8],
    make: impl Fn(u32) -> T,
) -> Result<List<List<T>>, &'static str> {
    let path = filesystem_path(path)?;
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&*path).map_err(filesystem_error)? {
        let name = entry.map_err(filesystem_error)?.file_name();
        // The default UTF-8 filename policy omits entries with raw names.
        if let Ok(name) = name.into_string() {
            let characters: Vec<_> = name.chars().map(u32::from).map(&make).collect();
            names.push(List::from_values(characters.into_iter()));
        }
    }
    Ok(List::from_values(names.into_iter()))
}
