#[cfg(unix)]
#[allow(unsafe_code)]
mod unix_file_info {
    use super::{LocalFileInfo, file_type_atom, filesystem_error};
    use std::ffi::{CString, OsStr, c_char, c_int, c_long};
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};

    #[repr(C)]
    struct LocalTime {
        sec: c_int,
        min: c_int,
        hour: c_int,
        mday: c_int,
        mon: c_int,
        year: c_int,
        wday: c_int,
        yday: c_int,
        isdst: c_int,
        gmtoff: c_long,
        zone: *const c_char,
    }

    // SAFETY: These declarations match the POSIX functions and the struct tm
    // layout on the supported 64-bit Unix platforms.
    unsafe extern "C" {
        fn access(path: *const c_char, mode: c_int) -> c_int;
        fn localtime_r(seconds: *const i64, time: *mut LocalTime) -> *mut LocalTime;
    }

    fn access_kind(path: &OsStr) -> Result<&'static str, &'static str> {
        const R_OK: c_int = 4;
        const W_OK: c_int = 2;
        let path = CString::new(path.as_bytes()).map_err(|_| "badarg")?;
        // SAFETY: The owned CString is an initialized, NUL-terminated path.
        // access reads it during the call and does not keep a pointer.
        let (read, write) = unsafe {
            (
                access(path.as_ptr(), R_OK) == 0,
                access(path.as_ptr(), W_OK) == 0,
            )
        };
        Ok(match (read, write) {
            (true, true) => "read_write",
            (true, false) => "read",
            (false, true) => "write",
            (false, false) => "none",
        })
    }

    pub(super) fn platform_file_info(
        path: &OsStr,
        follow: bool,
    ) -> Result<LocalFileInfo, &'static str> {
        let metadata = if follow {
            std::fs::metadata(path)
        } else {
            std::fs::symlink_metadata(path)
        }
        .map_err(filesystem_error)?;
        Ok(LocalFileInfo {
            size: metadata.size(),
            kind: file_type_atom(metadata.file_type()),
            access: access_kind(path)?,
            access_time: metadata.atime(),
            modification_time: metadata.mtime(),
            change_time: metadata.ctime(),
            mode: metadata.mode(),
            links: metadata.nlink() as u32,
            major_device: metadata.dev() as u32,
            minor_device: metadata.rdev() as u32,
            inode: metadata.ino() as u32,
            uid: metadata.uid(),
            gid: metadata.gid(),
        })
    }

    pub(super) fn platform_file_datetime(seconds: i64) -> Option<([i64; 3], [i64; 3])> {
        let mut time = LocalTime {
            sec: 0,
            min: 0,
            hour: 0,
            mday: 0,
            mon: 0,
            year: 0,
            wday: 0,
            yday: 0,
            isdst: 0,
            gmtoff: 0,
            zone: std::ptr::null(),
        };
        // SAFETY: seconds points to an initialized time_t for this call,
        // and time points to exclusive storage sized and aligned for struct tm.
        let result = unsafe { localtime_r(&seconds, &mut time) };
        if result.is_null() {
            return None;
        }
        Some((
            [
                i64::from(time.year) + 1900,
                i64::from(time.mon) + 1,
                i64::from(time.mday),
            ],
            [
                i64::from(time.hour),
                i64::from(time.min),
                i64::from(time.sec),
            ],
        ))
    }
}

#[cfg(unix)]
use unix_file_info::{platform_file_datetime, platform_file_info};
