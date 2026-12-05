fn filename_absolute(source: Binary, base: Binary, public: bool) -> Option<Binary> {
    let path = source.as_bytes();
    match filename_prefix(path).0 {
        "relative" => Some(absolute_join(base.as_bytes(), path, public)),
        "absolute" => Some(absolute_join(path, &[], public)),
        "volumerelative" => volume_relative_name(source, base, public),
        _ => unreachable!("filename classification"),
    }
}

fn absolute_join(base: &[u8], relative: &[u8], public: bool) -> Binary {
    if cfg!(windows) && public && base.starts_with(b"/\\") {
        // Elixir accepts either separator in both positions of a UNC prefix.
        let mut unc = base.to_vec();
        unc[1] = b'/';
        Binary::from_buffer(filename_join_bytes(&unc, relative))
    } else {
        Binary::from_buffer(filename_join_bytes(base, relative))
    }
}

fn volume_relative_name(source: Binary, base: Binary, public: bool) -> Option<Binary> {
    let source = filename_split(source);
    let (root, names) = source.split_first()?;
    let base_parts = filename_split(base.clone());

    if root.as_bytes() == b"/" {
        let volume = base_parts.first()?;
        let parts = std::iter::once(volume).chain(names);
        return filename_join_many(parts, false);
    }

    let [drive, b':'] = root.as_bytes() else {
        return None;
    };
    let name = if names.is_empty() && public {
        Binary::Literal(b"")
    } else {
        filename_join_many(names.iter(), false)?
    };
    let on_same_drive = base_parts
        .first()
        .is_some_and(|part| part.as_bytes().first() == Some(drive));
    if on_same_drive {
        filename_absolute(name, base, public)
    } else {
        filename_absolute(name, filename_drive_directory(*drive), public)
    }
}

fn filename_drive_directory(drive: u8) -> Binary {
    #[cfg(windows)]
    {
        // Windows resolves a drive-relative path against that drive's current
        // directory even when it is different from the process's active drive.
        let relative = format!("{}:.", char::from(drive));
        if let Ok(path) = std::path::absolute(relative)
            && let Some(text) = path.to_str()
        {
            return Binary::from_buffer(text.as_bytes().to_vec());
        }
    }
    Binary::from_buffer(vec![drive, b':', b'/'])
}
