fn iso_date<T: std::fmt::Display>(text: &mut Vec<u8>, date: [&T; 3], sigil: bool) {
    use std::io::Write as _;
    if sigil {
        text.extend_from_slice(b"~D[");
        iso_date_part(text, date);
        text.push(b']');
    } else {
        let [year, month, day] = date;
        write!(text, "Date.new!({year}, {month}, {day})").unwrap();
    }
}

fn iso_time(text: &mut Vec<u8>, time: [i64; 5]) {
    text.extend_from_slice(b"~T[");
    iso_time_part(text, time);
    text.push(b']');
}

fn iso_naive_datetime<T: std::fmt::Display>(
    text: &mut Vec<u8>,
    date: [&T; 3],
    time: [i64; 5],
    sigil: bool,
) {
    use std::io::Write as _;
    if sigil {
        text.extend_from_slice(b"~N[");
        iso_datetime_parts(text, date, time);
        text.push(b']');
    } else {
        let [year, month, day] = date;
        let [hour, minute, second, microsecond, precision] = time;
        write!(
            text,
            "NaiveDateTime.new!({year}, {month}, {day}, {hour}, {minute}, {second}, {{{microsecond}, {precision}}})"
        )
        .unwrap();
    }
}

fn iso_datetime(
    text: &mut Vec<u8>,
    date: [&impl std::fmt::Display; 3],
    time: [i64; 5],
    sigil_year: bool,
    zone: &[u8],
    abbreviation: &[u8],
    [utc_offset, standard_offset]: [i64; 2],
) {
    use std::io::Write as _;
    let utc = zone == b"Etc/UTC";
    let sigil = utc && sigil_year;
    text.extend_from_slice(if sigil { b"~U[" } else { b"#DateTime<" });
    iso_datetime_parts(text, date, time);
    if utc {
        text.push(b'Z');
    } else {
        let offset = utc_offset + standard_offset;
        let sign = if offset < 0 { '-' } else { '+' };
        let magnitude = offset.unsigned_abs();
        let hours = magnitude / 3600;
        let minutes = magnitude % 3600 / 60;
        write!(text, "{sign}{hours:02}:{minutes:02} ").unwrap();
        text.extend_from_slice(abbreviation);
        text.push(b' ');
        text.extend_from_slice(zone);
    }
    text.push(if sigil { b']' } else { b'>' });
}

/// Whether these are parts of a time, so that it prints as Elixir prints it.
fn iso_time_fits(parts: [Option<i64>; 5]) -> bool {
    let limits = [23, 59, 59, 999_999, 6];
    parts
        .into_iter()
        .zip(limits)
        .all(|(part, limit)| part.is_some_and(|part| (0..=limit).contains(&part)))
}

/// Whether the offsets are whole minutes, and none for UTC.
fn iso_offset_fits(zone: &[u8], offsets: [Option<i64>; 2]) -> bool {
    let limit = if zone == b"Etc/UTC" { 0 } else { 86_400 };
    offsets.into_iter().all(|offset| {
        offset.is_some_and(|offset| offset % 60 == 0 && offset.abs() <= limit)
    })
}

fn iso_datetime_parts(text: &mut Vec<u8>, date: [&impl std::fmt::Display; 3], time: [i64; 5]) {
    iso_date_part(text, date);
    text.push(b' ');
    iso_time_part(text, time);
}

fn iso_date_part(text: &mut Vec<u8>, [year, month, day]: [&impl std::fmt::Display; 3]) {
    padded_decimal(text, year, 4);
    text.push(b'-');
    padded_decimal(text, month, 2);
    text.push(b'-');
    padded_decimal(text, day, 2);
}

fn iso_time_part(
    text: &mut Vec<u8>,
    [hour, minute, second, microsecond, precision]: [i64; 5],
) {
    use std::io::Write as _;
    write!(text, "{hour:02}:{minute:02}:{second:02}").unwrap();
    if precision != 0 {
        let fraction = microsecond / 10_i64.pow(6 - precision as u32);
        let digits = precision as usize;
        write!(text, ".{fraction:0digits$}").unwrap();
    }
}

fn padded_decimal(text: &mut Vec<u8>, value: &impl std::fmt::Display, width: usize) {
    use std::io::Write as _;
    let start = text.len();
    write!(text, "{value}").unwrap();
    let digits = start + usize::from(text[start] == b'-');
    let end = text.len();
    let padding = width.saturating_sub(end - digits);
    if padding != 0 {
        text.resize(end + padding, b'0');
        text.copy_within(digits..end, digits + padding);
        text[digits..digits + padding].fill(b'0');
    }
}
