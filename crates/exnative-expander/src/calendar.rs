//! ISO calendar fields for Kernel's date and time literals. Parse bytes
//! directly, without the host's time zone, locale or clock.

use exnative_eval::{Evaluated, Value, error, unsupported};

pub(super) fn fields(module: &str, source: &[u8]) -> Evaluated<Value> {
    let source = source.strip_suffix(b" Calendar.ISO").unwrap_or(source);
    if source.rsplit(|&c| c == b' ').next().is_some_and(|suffix| {
        suffix.first().is_some_and(u8::is_ascii_uppercase) && suffix.len() > 1
    }) {
        return unsupported("a calendar other than Calendar.ISO");
    }
    match parse(module, source) {
        Some(fields) => Ok(Value::list(fields)),
        None => error(Value::atom("Elixir.ArgumentError")),
    }
}

fn parse(module: &str, mut source: &[u8]) -> Option<Vec<Value>> {
    let mut fields = Vec::new();
    let mut push = |key, value| fields.push(Value::tuple(vec![Value::atom(key), value]));
    push("calendar", Value::atom("Elixir.Calendar.ISO"));
    if module != "Elixir.Time" {
        let negative = take(&mut source, b'-');
        if !negative {
            take(&mut source, b'+');
        }
        let year = number(&mut source, 4)? * if negative { -1 } else { 1 };
        source = source.strip_prefix(b"-")?;
        let month = number(&mut source, 2)?;
        source = source.strip_prefix(b"-")?;
        let day = number(&mut source, 2)?;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let length = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            _ => return None,
        };
        if !(1..=length).contains(&day) {
            return None;
        }
        push("year", Value::Int(year));
        push("month", Value::Int(month));
        push("day", Value::Int(day));
        if module == "Elixir.Date" {
            return source.is_empty().then_some(fields);
        }
        if !take(&mut source, b'T') && !take(&mut source, b' ') {
            return None;
        }
    }

    let hour = number(&mut source, 2)?;
    source = source.strip_prefix(b":")?;
    let minute = number(&mut source, 2)?;
    source = source.strip_prefix(b":")?;
    let second = number(&mut source, 2)?;
    if hour >= 24 || minute >= 60 || second >= 60 {
        return None;
    }
    push("hour", Value::Int(hour));
    push("minute", Value::Int(minute));
    push("second", Value::Int(second));
    let mut micros = 0;
    let mut precision = 0;
    if take(&mut source, b'.') || take(&mut source, b',') {
        while source.first().is_some_and(u8::is_ascii_digit) {
            let digit = number(&mut source, 1)?;
            if precision < 6 {
                micros = micros * 10 + digit;
                precision += 1;
            }
        }
        if precision == 0 {
            return None;
        }
        for _ in precision..6 {
            micros *= 10;
        }
    }
    push(
        "microsecond",
        Value::tuple(vec![Value::Int(micros), Value::Int(precision)]),
    );

    // Time and NaiveDateTime accept an offset but do not apply it.
    // DateTime requires an explicit, zero UTC offset.
    let offset = offset(source)?;
    if module == "Elixir.DateTime" {
        if offset != Some(0) {
            return None;
        }
        push("time_zone", Value::Binary(b"Etc/UTC".to_vec()));
        push("zone_abbr", Value::Binary(b"UTC".to_vec()));
        push("utc_offset", Value::Int(0));
        push("std_offset", Value::Int(0));
    }
    Some(fields)
}

fn offset(mut source: &[u8]) -> Option<Option<i64>> {
    match source {
        b"" => return Some(None),
        b"Z" => return Some(Some(0)),
        _ => {}
    }
    let negative = take(&mut source, b'-');
    if !negative && !take(&mut source, b'+') {
        return None;
    }
    let hours = number(&mut source, 2)?;
    let minutes = if source.is_empty() {
        0
    } else {
        take(&mut source, b':');
        number(&mut source, 2)?
    };
    let total = hours * 60 + minutes;
    if !source.is_empty() || hours >= 24 || minutes >= 60 || (negative && total == 0) {
        return None;
    }
    Some(Some(if negative { -total } else { total }))
}

fn take(source: &mut &[u8], byte: u8) -> bool {
    if source.first() != Some(&byte) {
        return false;
    }
    *source = &source[1..];
    true
}

fn number(source: &mut &[u8], digits: usize) -> Option<i64> {
    let (prefix, rest) = source.split_at_checked(digits)?;
    let mut value = 0;
    for &byte in prefix {
        if !byte.is_ascii_digit() {
            return None;
        }
        value = value * 10 + i64::from(byte - b'0');
    }
    *source = rest;
    Some(value)
}
