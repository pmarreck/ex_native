#[cfg(windows)]
mod windows_file_info {
    use super::{LocalFileInfo, TICKS_PER_SECOND, WINDOWS_EPOCH_OFFSET, filesystem_error};
    use std::ffi::OsStr;
    use std::fs::{OpenOptions, symlink_metadata};
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Component, Path, Prefix};

    const FILE_ATTRIBUTE_READONLY: u32 = 1;
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_SHARE_ALL: u32 = 7;
    fn file_seconds(ticks: u64) -> Option<i64> {
        (ticks != 0).then(|| (ticks / TICKS_PER_SECOND) as i64 - WINDOWS_EPOCH_OFFSET)
    }

    pub(super) fn platform_file_info(
        path: &OsStr,
        follow: bool,
    ) -> Result<LocalFileInfo, &'static str> {
        let path = std::path::absolute(path).map_err(filesystem_error)?;
        let (path, attributes, is_link) = match symlink_metadata(&path) {
            Ok(metadata) if follow && metadata.is_symlink() => {
                let target = path.canonicalize().map_err(filesystem_error)?;
                let attributes = symlink_metadata(&target)
                    .map_err(filesystem_error)?
                    .file_attributes();
                (target, attributes, false)
            }
            Ok(metadata) => (path, metadata.file_attributes(), metadata.is_symlink()),
            Err(error) if path.parent().is_none() && error.raw_os_error() == Some(53) => {
                (path, FILE_ATTRIBUTE_DIRECTORY, false)
            }
            Err(error) => return Err(filesystem_error(error)),
        };
        let (attributes, size, links, accessed, modified, created) = if path.parent().is_some() {
            let flags = if is_link {
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT
            } else {
                FILE_FLAG_BACKUP_SEMANTICS
            };
            let file = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_ALL)
                .custom_flags(flags)
                .open(&path)
                .map_err(filesystem_error)?;
            let metadata = file.metadata().map_err(filesystem_error)?;
            let modified = file_seconds(metadata.last_write_time()).unwrap_or(0);
            (
                metadata.file_attributes(),
                metadata.file_size(),
                metadata.number_of_links().unwrap_or(1).max(1),
                file_seconds(metadata.last_access_time()).unwrap_or(modified),
                modified,
                file_seconds(metadata.creation_time()).unwrap_or(modified),
            )
        } else {
            (attributes, 0, 1, 0, 0, 0)
        };
        let (kind, extra_mode) = if is_link {
            ("symlink", 0o100000)
        } else if attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            ("directory", 0o040111)
        } else {
            (
                "regular",
                0o100000
                    | if executable_extension(&path) {
                        0o111
                    } else {
                        0
                    },
            )
        };
        let (access, permissions) = if attributes & FILE_ATTRIBUTE_READONLY != 0 {
            ("read", 0o444)
        } else {
            ("read_write", 0o666)
        };
        let drive = match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    u32::from(letter.to_ascii_uppercase() - b'A') + 1
                }
                _ => u32::MAX,
            },
            _ => u32::MAX,
        };
        Ok(LocalFileInfo {
            size,
            kind,
            access,
            access_time: accessed,
            modification_time: modified,
            change_time: created,
            mode: extra_mode | permissions,
            links,
            major_device: drive,
            minor_device: 0,
            inode: 0,
            uid: 0,
            gid: 0,
        })
    }

    fn executable_extension(path: &Path) -> bool {
        path.extension()
            .and_then(OsStr::to_str)
            .is_some_and(|extension| {
                ["exe", "cmd", "bat", "com"]
                    .iter()
                    .any(|known| extension.eq_ignore_ascii_case(known))
            })
    }
}

#[cfg(windows)]
use windows_file_info::platform_file_info;
