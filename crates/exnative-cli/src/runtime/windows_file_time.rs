#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_file_time {
    use super::{POSIX_DAY_SECONDS, posix_to_utc, utc_to_posix};
    use std::ffi::{OsStr, OsString, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;

    pub(super) const WINDOWS_EPOCH_OFFSET: i64 = 11_644_473_600;
    pub(super) const TICKS_PER_SECOND: u64 = 10_000_000;
    static FILE_TIME_ZONE: OnceLock<Option<ZoneRules>> = OnceLock::new();

    #[derive(Default)]
    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[derive(Clone, Copy, Default)]
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        weekday: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[derive(Clone, Copy, Default)]
    #[repr(C)]
    struct ZoneRules {
        bias: i32,
        standard_bias: i32,
        daylight_bias: i32,
        standard: SystemTime,
        daylight: SystemTime,
    }

    #[derive(Default)]
    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard: SystemTime,
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight: SystemTime,
        daylight_bias: i32,
    }

    #[link(name = "kernel32")]
    // SAFETY: These signatures and repr(C) structures match the Win32 ABI.
    unsafe extern "system" {
        fn GetTimeZoneInformation(zone: *mut TimeZoneInformation) -> u32;
        fn FileTimeToLocalFileTime(time: *const FileTime, local: *mut FileTime) -> i32;
    }

    #[link(name = "advapi32")]
    // SAFETY: HKEY is pointer-size, DWORD is u32, LONG is i32, and
    // the two string pointers address UTF-16 code units.
    unsafe extern "system" {
        fn RegGetValueW(
            key: *mut c_void,
            subkey: *const u16,
            name: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            size: *mut u32,
        ) -> i32;
    }

    fn configured_zone(name: &OsStr) -> Option<ZoneRules> {
        const LOCAL_MACHINE: *mut c_void = 0x8000_0002_u32 as i32 as isize as *mut c_void;
        const RRF_RT_REG_SZ: u32 = 2;
        const RRF_RT_REG_BINARY: u32 = 8;
        let mut path = OsString::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\");
        path.push(name);
        let path: Vec<u16> = path.encode_wide().chain([0]).collect();
        let mut rules = ZoneRules::default();
        let mut size = size_of::<ZoneRules>() as u32;
        let mut name_buffer = [0_u16; 32];
        let [binary_name, standard_name, daylight_name] =
            ["TZI\0", "Std\0", "Dlt\0"].map(|name| name.encode_utf16().collect::<Vec<_>>());
        // SAFETY: The subkey and names are NUL-terminated UTF-16. The handle
        // is the predefined HKEY_LOCAL_MACHINE. Each output points to an
        // initialized, exclusive buffer of the supplied byte size.
        let found = unsafe {
            RegGetValueW(
                LOCAL_MACHINE,
                path.as_ptr(),
                binary_name.as_ptr(),
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                (&mut rules as *mut ZoneRules).cast(),
                &mut size,
            ) == 0
                && size == size_of::<ZoneRules>() as u32
                && [standard_name, daylight_name].iter().all(|name| {
                    let mut size = size_of_val(&name_buffer) as u32;
                    RegGetValueW(
                        LOCAL_MACHINE,
                        path.as_ptr(),
                        name.as_ptr(),
                        RRF_RT_REG_SZ,
                        std::ptr::null_mut(),
                        name_buffer.as_mut_ptr().cast(),
                        &mut size,
                    ) == 0
                })
        };
        found.then_some(rules)
    }

    fn platform_zone() -> Option<ZoneRules> {
        let mut zone = TimeZoneInformation::default();
        // SAFETY: The initialized buffer has the Win32 layout, and the
        // call writes into it without retaining a pointer.
        let code = unsafe { GetTimeZoneInformation(&mut zone) };
        if code == 0 || code == u32::MAX {
            return None;
        }
        Some(ZoneRules {
            bias: zone.bias,
            standard_bias: zone.standard_bias,
            daylight_bias: zone.daylight_bias,
            standard: zone.standard,
            daylight: zone.daylight,
        })
    }

    fn transition_millis(rule: SystemTime, year: i64, bias: i64) -> Option<i64> {
        let month = i64::from(rule.month);
        let day = if rule.year != 0 {
            if i64::from(rule.year) != year {
                return None;
            }
            i64::from(rule.day)
        } else {
            let first_day = utc_to_posix([year, month, 1], [0; 3])? / POSIX_DAY_SECONDS;
            let next_month = month % 12 + 1;
            let next_year = year + i64::from(next_month == 1);
            let end = utc_to_posix([next_year, next_month, 1], [0; 3])? / POSIX_DAY_SECONDS;
            let weekday = (first_day + 4).rem_euclid(7);
            let first = (i64::from(rule.weekday) - weekday).rem_euclid(7) + 1;
            let occurrence = i64::from(rule.day).clamp(1, 5);
            let last_available = (end - first_day - first) / 7;
            first + 7 * (occurrence - 1).min(last_available)
        };
        let clock = [rule.hour, rule.minute, rule.second].map(i64::from);
        let time = utc_to_posix([year, month, day], clock)?;
        Some((time + bias * 60) * 1000 + i64::from(rule.milliseconds))
    }

    fn windows_local_seconds(seconds: i64) -> Option<i64> {
        let ticks = u64::try_from(seconds.checked_add(WINDOWS_EPOCH_OFFSET)?)
            .ok()?
            .checked_mul(TICKS_PER_SECOND)?;
        let time = FileTime {
            low: ticks as u32,
            high: (ticks >> 32) as u32,
        };
        let mut local = FileTime::default();
        // SAFETY: Both structures are initialized and have the Win32
        // layout. The output buffer is exclusive for the call.
        let ok = unsafe { FileTimeToLocalFileTime(&time, &mut local) };
        let ticks = (u64::from(local.high) << 32) | u64::from(local.low);
        (ok != 0).then(|| (ticks / TICKS_PER_SECOND) as i64 - WINDOWS_EPOCH_OFFSET)
    }

    pub(super) fn initialize_file_time_zone() {
        FILE_TIME_ZONE.get_or_init(|| match std::env::var_os("TZ") {
            Some(name) => configured_zone(&name),
            None => platform_zone(),
        });
    }

    pub(super) fn platform_file_datetime(seconds: i64) -> Option<([i64; 3], [i64; 3])> {
        let Some(zone) = FILE_TIME_ZONE.get()? else {
            return windows_local_seconds(seconds).map(posix_to_utc);
        };
        let elapsed_days = (seconds + WINDOWS_EPOCH_OFFSET) / POSIX_DAY_SECONDS;
        let year = 1601 + elapsed_days * 10_000 / 3_652_425;
        let standard = i64::from(zone.bias) + i64::from(zone.standard_bias);
        let daylight = standard + i64::from(zone.daylight_bias);
        let millis = seconds * 1000;
        let in_daylight = transition_millis(zone.daylight, year, standard)
            .zip(transition_millis(zone.standard, year, daylight))
            .is_some_and(|(start, stop)| (start..stop).contains(&millis));
        let bias = if in_daylight { daylight } else { standard };
        Some(posix_to_utc(seconds - bias * 60))
    }
}

#[cfg(windows)]
use windows_file_time::{
    TICKS_PER_SECOND, WINDOWS_EPOCH_OFFSET, initialize_file_time_zone, platform_file_datetime,
};
