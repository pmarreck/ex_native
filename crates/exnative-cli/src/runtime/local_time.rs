#[cfg(unix)]
#[allow(unsafe_code)]
mod local_time {
    fn host_local_time(seconds: i64) -> Option<libc::tm> {
        let seconds = libc::time_t::try_from(seconds).ok()?;
        let mut output = std::mem::MaybeUninit::<libc::tm>::uninit();
        // SAFETY: Both pointers are aligned and live during the call. The output
        // is exclusively borrowed and localtime_r initializes it on success.
        unsafe {
            if libc::localtime_r(&seconds, output.as_mut_ptr()).is_null() {
                None
            } else {
                Some(output.assume_init())
            }
        }
    }

    pub(super) fn utc_to_local(date: [i64; 3], time: [i64; 3]) -> Option<([i64; 3], [i64; 3])> {
        // ERTS rejects civil dates earlier than 1902 before using the host clock.
        if date[0] < 1902 {
            return None;
        }
        let local = host_local_time(super::utc_to_posix(date, time)?)?;
        Some((
            [
                i64::from(local.tm_year) + 1900,
                i64::from(local.tm_mon) + 1,
                i64::from(local.tm_mday),
            ],
            [
                i64::from(local.tm_hour),
                i64::from(local.tm_min),
                i64::from(local.tm_sec),
            ],
        ))
    }
}

#[cfg(unix)]
use local_time::utc_to_local;
