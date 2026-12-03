fn os_find_executable<T>(
    name: impl Iterator<Item = Option<u32>>,
    path: Option<Vec<Option<u32>>>,
    make: impl Fn(char) -> T,
) -> Option<List<T>> {
    let name = executable_path_string(name)?;
    let found = find_executable_path(&name, path)?;
    let points: Vec<_> = found.chars().map(make).collect();
    Some(List::from_values(points.into_iter()))
}

fn executable_path_string(points: impl Iterator<Item = Option<u32>>) -> Option<String> {
    points.map(|point| point.and_then(char::from_u32)).collect()
}

fn find_executable_path(name: &str, path: Option<Vec<Option<u32>>>) -> Option<String> {
    if filename_prefix(name.as_bytes()).0 != "relative" {
        return verify_executable(name.to_owned());
    }
    let join = |directory: &str| {
        let candidate = filename_join_bytes(directory.as_bytes(), name.as_bytes());
        verify_executable(String::from_utf8(candidate).expect("joining UTF-8 preserves UTF-8"))
    };
    if cfg!(windows)
        && let Ok(directory) = std::env::current_dir()
        && let Some(directory) = directory.to_str()
        && let Some(found) = join(directory)
    {
        return Some(found);
    }
    let path = path.unwrap_or_else(|| {
        std::env::var_os("PATH")
            .map(|raw| {
                let bytes = raw.into_encoded_bytes();
                os_environment_characters(&bytes)
                    .into_iter()
                    .map(Some)
                    .collect()
            })
            .unwrap_or_default()
    });
    let separator = u32::from(if cfg!(windows) { ';' } else { ':' });
    let quote = Some(u32::from('"'));
    for entry in path.split(|point| *point == Some(separator)) {
        let points = match entry {
            [] => &[Some(u32::from('.'))][..],
            [first, rest @ .., last] if *first == quote && *last == quote => rest,
            _ => entry,
        };
        let Some(directory) = executable_path_string(points.iter().copied()) else {
            continue;
        };
        if let Some(found) = join(&directory) {
            return Some(found);
        }
    }
    None
}

fn verify_executable(candidate: String) -> Option<String> {
    if cfg!(windows) {
        let extensions = [".exe", ".com", ".cmd", ".bat"];
        for extension in extensions {
            let with_extension = format!("{candidate}{extension}");
            if is_executable_file(&with_extension) {
                return Some(with_extension);
            }
        }
        let lower = candidate.to_ascii_lowercase();
        if !extensions
            .iter()
            .any(|extension| lower.ends_with(extension))
        {
            return None;
        }
    }
    is_executable_file(&candidate).then_some(candidate)
}

fn is_executable_file(candidate: &str) -> bool {
    let Ok(metadata) = std::fs::metadata(candidate) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(windows)]
    {
        metadata.is_file()
    }
}
