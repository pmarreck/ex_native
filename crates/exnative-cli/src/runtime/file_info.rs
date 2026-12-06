struct LocalFileInfo {
    size: u64,
    kind: &'static str,
    access: &'static str,
    access_time: i64,
    modification_time: i64,
    change_time: i64,
    mode: u32,
    links: u32,
    major_device: u32,
    minor_device: u32,
    inode: u32,
    uid: u32,
    gid: u32,
}

fn file_time_range(seconds: i64) -> i64 {
    // The pinned record clamps timestamps to the date range supported by
    // all its platform time conversions.
    seconds.clamp(-2_145_916_800, 253_402_300_799)
}

#[cfg(any(unix, windows))]
fn local_file_info(path: &[u8], follow: bool) -> Result<LocalFileInfo, &'static str> {
    let path = filesystem_path(path)?;
    let mut info = platform_file_info(&path, follow)?;
    info.access_time = file_time_range(info.access_time);
    info.modification_time = file_time_range(info.modification_time);
    info.change_time = file_time_range(info.change_time);
    Ok(info)
}

#[cfg(not(any(unix, windows)))]
fn local_file_info(_path: &[u8], _follow: bool) -> Result<LocalFileInfo, &'static str> {
    Err("enotsup")
}

#[cfg(not(any(unix, windows)))]
fn platform_file_datetime(_seconds: i64) -> Option<([i64; 3], [i64; 3])> {
    None
}

enum FileTimestamp {
    Posix(i64),
    DateTime([i64; 3], [i64; 3]),
}

fn read_file_info(
    path: &[u8],
    mode: &str,
    follow: bool,
) -> Result<(LocalFileInfo, [FileTimestamp; 3]), &'static str> {
    let info = local_file_info(path, follow)?;
    let times = [info.access_time, info.modification_time, info.change_time];
    let times = match mode {
        "posix" => times.map(FileTimestamp::Posix),
        "universal" => times.map(|time| {
            let (date, clock) = posix_to_utc(time);
            FileTimestamp::DateTime(date, clock)
        }),
        "local" => {
            let convert = |time| -> Result<FileTimestamp, &'static str> {
                let (date, clock) = platform_file_datetime(time).ok_or("badarg")?;
                Ok(FileTimestamp::DateTime(date, clock))
            };
            [convert(times[0])?, convert(times[1])?, convert(times[2])?]
        }
        _ => return Err("badarg"),
    };
    Ok((info, times))
}
