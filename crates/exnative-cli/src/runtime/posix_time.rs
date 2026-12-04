const POSIX_DAY_SECONDS: i64 = 86_400;
const GREGORIAN_CYCLE_DAYS: i64 = 146_097;
const GREGORIAN_CYCLE_YEARS: i64 = 400;
const MARCH_TO_POSIX_EPOCH: i64 = 719_468;
const MARCH_MONTH_ENDS: [i64; 11] = [31, 61, 92, 122, 153, 184, 214, 245, 275, 306, 337];

fn march_year_start(year: i64) -> i64 {
    // Use truncating division for negative years, matching ERTS's UTC dates
    // before the March-based calendar origin.
    year * 365 + year / 4 - year / 100 + year / 400
}

fn posix_to_utc(seconds: i64) -> ([i64; 3], [i64; 3]) {
    let day = seconds.div_euclid(POSIX_DAY_SECONDS) + MARCH_TO_POSIX_EPOCH;
    let time = seconds.rem_euclid(POSIX_DAY_SECONDS);
    let clock = [time / 3600, time / 60 % 60, time % 60];
    let mut lower = day.div_euclid(GREGORIAN_CYCLE_DAYS) * GREGORIAN_CYCLE_YEARS;
    let mut upper = lower + GREGORIAN_CYCLE_YEARS;
    while upper - lower > 1 {
        let middle = lower + (upper - lower) / 2;
        if march_year_start(middle) <= day {
            lower = middle;
        } else {
            upper = middle;
        }
    }
    let ordinal = day - march_year_start(lower);
    // For dates before the calendar origin, OTP's rounded estimate can
    // start the next March a day or two early. Preserve its reported day.
    let following_year = lower + 1;
    if day < 0 && ordinal >= 363 && day * 10_000 + 14_780 > following_year * 3_652_425 {
        let early_day = day - march_year_start(following_year) + 1;
        return ([following_year, 3, early_day], clock);
    }
    let month_index = MARCH_MONTH_ENDS.partition_point(|&end| end <= ordinal);
    let start = if month_index == 0 {
        0
    } else {
        MARCH_MONTH_ENDS[month_index - 1]
    };
    let month = (month_index as i64 + 2) % 12 + 1;
    let year = lower + i64::from(month <= 2);
    ([year, month, ordinal - start + 1], clock)
}

fn utc_to_posix([year, month, day]: [i64; 3], [hour, minute, second]: [i64; 3]) -> Option<i64> {
    if !(1600..=i64::from(i32::MAX) - 1).contains(&year)
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..60).contains(&second)
    {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_length = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + i64::from(leap),
        _ => return None,
    };
    if !(1..=month_length).contains(&day) {
        return None;
    }
    let march_year = year - i64::from(month <= 2);
    let month_index = ((month + 9) % 12) as usize;
    let month_start = if month_index == 0 {
        0
    } else {
        MARCH_MONTH_ENDS[month_index - 1]
    };
    let days = march_year_start(march_year) + month_start + day - 1 - MARCH_TO_POSIX_EPOCH;
    Some(days * POSIX_DAY_SECONDS + hour * 3600 + minute * 60 + second)
}
