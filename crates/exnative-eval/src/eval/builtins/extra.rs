//! Pure calendar and `:array` helpers for compile-time evaluation.

use super::helpers::chardata_to_string;
use crate::comprehensions::elements_in;
use crate::{Evaluated, Value, unsupported};

fn civil_to_gregorian_days(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe + 60
}

fn map_int_field(entries: &[(Value, Value)], name: &str) -> Option<i64> {
    entries.iter().find_map(|(k, v)| match (k, v) {
        (Value::Atom(a), Value::Int(n)) if a == name => Some(*n),
        _ => None,
    })
}

pub(super) fn date_gregorian_days(value: &Value) -> Evaluated<Value> {
    let Value::Map(entries) = value else {
        return unsupported("Date.to_gregorian_days/1 with a non-Date");
    };
    let (Some(y), Some(m), Some(d)) = (
        map_int_field(entries, "year"),
        map_int_field(entries, "month"),
        map_int_field(entries, "day"),
    ) else {
        return unsupported("Date.to_gregorian_days/1 missing fields");
    };
    Ok(Value::Int(civil_to_gregorian_days(y, m, d)))
}

pub(super) fn naive_gregorian_seconds(value: &Value) -> Evaluated<Value> {
    let Value::Map(entries) = value else {
        return unsupported("NaiveDateTime.to_gregorian_seconds/1 with a non-NaiveDateTime");
    };
    let (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) = (
        map_int_field(entries, "year"),
        map_int_field(entries, "month"),
        map_int_field(entries, "day"),
        map_int_field(entries, "hour"),
        map_int_field(entries, "minute"),
        map_int_field(entries, "second"),
    ) else {
        return unsupported("NaiveDateTime.to_gregorian_seconds/1 missing fields");
    };
    let us = entries
        .iter()
        .find_map(|(k, v)| match (k, v) {
            (Value::Atom(a), Value::Tuple(parts)) if a == "microsecond" => match parts.as_slice() {
                [Value::Int(u), _] => Some(*u),
                _ => None,
            },
            _ => None,
        })
        .unwrap_or(0);
    let secs = civil_to_gregorian_days(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s;
    Ok(Value::tuple(vec![Value::Int(secs), Value::Int(us)]))
}

pub(super) fn time_to_seconds(value: &Value) -> Evaluated<Value> {
    let Value::Tuple(parts) = value else {
        return unsupported(":calendar.time_to_seconds/1 with a non-tuple");
    };
    let [Value::Int(h), Value::Int(m), Value::Int(s)] = parts.as_slice() else {
        return unsupported(":calendar.time_to_seconds/1 with non-integer fields");
    };
    Ok(Value::Int(h * 3600 + m * 60 + s))
}

pub(super) fn array_from_orddict(list: &Value, default: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = list else {
        return unsupported(":array.from_orddict/2 with a non-list");
    };
    let mut entries: Vec<(usize, Value)> = Vec::with_capacity(items.len());
    let mut size = 0usize;
    for item in items {
        let Value::Tuple(pair) = item else {
            return unsupported(":array.from_orddict/2 with a non-pair element");
        };
        let [Value::Int(idx), val] = pair.as_slice() else {
            return unsupported(":array.from_orddict/2 with a non-integer index");
        };
        let Ok(idx) = usize::try_from(*idx) else {
            return unsupported(":array.from_orddict/2 with a negative index");
        };
        size = size.max(idx + 1);
        entries.push((idx, val.clone()));
    }
    let mut slots = vec![default.clone(); size];
    for (idx, val) in entries {
        slots[idx] = val;
    }
    Ok(Value::tuple(vec![
        Value::atom("__exn_array__"),
        default.clone(),
        Value::list(slots),
    ]))
}

pub(super) fn array_resize(new_size: usize, array: &Value) -> Evaluated<Value> {
    let Value::Tuple(parts) = array else {
        return unsupported(":array.resize/2 with an invalid array");
    };
    let [Value::Atom(tag), default, Value::List { items, tail: None }] = parts.as_slice() else {
        return unsupported(":array.resize/2 with an invalid array");
    };
    if tag != "__exn_array__" {
        return unsupported(":array.resize/2 with an invalid array");
    }
    let mut slots = items.clone();
    slots.resize(new_size, default.clone());
    Ok(Value::tuple(vec![
        Value::atom("__exn_array__"),
        default.clone(),
        Value::list(slots),
    ]))
}

pub(super) fn array_to_orddict(array: &Value) -> Evaluated<Value> {
    let Value::Tuple(parts) = array else {
        return unsupported(":array.to_orddict/1 with an invalid array");
    };
    let [Value::Atom(tag), _, Value::List { items, tail: None }] = parts.as_slice() else {
        return unsupported(":array.to_orddict/1 with an invalid array");
    };
    if tag != "__exn_array__" {
        return unsupported(":array.to_orddict/1 with an invalid array");
    }
    let pairs = items
        .iter()
        .enumerate()
        .map(|(i, val)| Value::tuple(vec![Value::Int(i as i64), val.clone()]))
        .collect();
    Ok(Value::list(pairs))
}

pub(super) fn io_lib_format(fmt: &Value, args: &Value) -> Evaluated<Value> {
    let Value::List {
        items: arg_items,
        tail: None,
    } = args
    else {
        return unsupported(":io_lib.format/2 with a non-list arguments");
    };
    let fmt_bytes = match fmt {
        Value::Binary(b) => b.clone(),
        Value::List { items, tail: None } => {
            let mut buf = Vec::with_capacity(items.len());
            for item in items {
                let Value::Int(c) = item else {
                    return unsupported(":io_lib.format/2 with non-charlist format");
                };
                let Ok(b) = u8::try_from(*c) else {
                    return unsupported(":io_lib.format/2 with non-byte format char");
                };
                buf.push(b);
            }
            buf
        }
        _ => return unsupported(":io_lib.format/2 with unsupported format type"),
    };
    let Ok(fmt_str) = std::str::from_utf8(&fmt_bytes) else {
        return unsupported(":io_lib.format/2 with non-UTF-8 format");
    };
    let bytes = fmt_str.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut arg_idx = 0;
    while i < bytes.len() {
        if bytes[i] != b'~' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        i += 1;
        let mut field_width: Option<usize> = None;
        let mut precision: Option<usize> = None;
        let mut pad: u8 = b' ';
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > start {
            field_width = std::str::from_utf8(&bytes[start..i])
                .ok()
                .and_then(|s| s.parse().ok());
        }
        if bytes.get(i) == Some(&b'.') {
            i += 1;
            let pstart = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > pstart {
                precision = std::str::from_utf8(&bytes[pstart..i])
                    .ok()
                    .and_then(|s| s.parse().ok());
            }
            if bytes.get(i) == Some(&b'.') {
                i += 1;
                if let Some(&p) = bytes.get(i) {
                    pad = p;
                    i += 1;
                }
            }
        }
        let Some(&spec) = bytes.get(i) else {
            return unsupported(":io_lib.format/2 truncated directive");
        };
        i += 1;
        match spec {
            b'~' => out.push(b'~'),
            b'n' => out.push(b'\n'),
            b'B' | b'b' => {
                let Some(arg) = arg_items.get(arg_idx) else {
                    return unsupported(":io_lib.format/2 missing argument");
                };
                arg_idx += 1;
                let base = precision.unwrap_or(10) as u32;
                let Some(big) = arg.as_big() else {
                    return unsupported(":io_lib.format/2 ~B with non-integer");
                };
                let mut formatted = format_radix(&big, base, spec == b'B')?;
                if let Some(w) = field_width
                    && formatted.len() < w
                {
                    let prefix = vec![pad; w - formatted.len()];
                    formatted = [prefix, formatted].concat();
                }
                out.extend_from_slice(&formatted);
            }
            b's' => {
                let Some(arg) = arg_items.get(arg_idx) else {
                    return unsupported(":io_lib.format/2 missing argument");
                };
                arg_idx += 1;
                match arg {
                    Value::Binary(b) => out.extend_from_slice(b),
                    Value::Atom(a) => out.extend_from_slice(a.as_bytes()),
                    _ => return unsupported(":io_lib.format/2 ~s with unsupported arg"),
                }
            }
            _ => {
                return unsupported(format!(":io_lib.format/2 with directive ~{}", spec as char));
            }
        }
    }
    Ok(Value::list(
        out.into_iter().map(|b| Value::Int(i64::from(b))).collect(),
    ))
}

fn format_radix(value: &crate::bigint::Big, base: u32, upper: bool) -> Evaluated<Vec<u8>> {
    if !(2..=36).contains(&base) {
        return unsupported(":io_lib.format/2 with invalid base");
    }
    let Some(n) = value.to_i64() else {
        return unsupported(":io_lib.format/2 with bigint");
    };
    let negative = n < 0;
    let mut mag = n.unsigned_abs();
    let mut digits = Vec::new();
    let alphabet = if upper {
        b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    } else {
        b"0123456789abcdefghijklmnopqrstuvwxyz"
    };
    if mag == 0 {
        digits.push(b'0');
    } else {
        while mag > 0 {
            digits.push(alphabet[(mag % u64::from(base)) as usize]);
            mag /= u64::from(base);
        }
    }
    if negative {
        digits.push(b'-');
    }
    digits.reverse();
    Ok(digits)
}

pub(super) fn enum_uniq(input: &Value, allow_any_map: bool) -> Evaluated<Value> {
    let mut out: Vec<Value> = Vec::new();
    for item in elements_in(input.clone(), allow_any_map)? {
        if !out.iter().any(|s| crate::order::exactly_equal(s, &item)) {
            out.push(item);
        }
    }
    Ok(Value::list(out))
}

pub(super) fn enum_count(input: &Value, allow_any_map: bool) -> Evaluated<Value> {
    let count = elements_in(input.clone(), allow_any_map)?.count();
    Ok(Value::Int(count as i64))
}

pub(super) fn enum_empty(input: &Value, allow_any_map: bool) -> Evaluated<Value> {
    let empty = elements_in(input.clone(), allow_any_map)?.next().is_none();
    Ok(Value::boolean(empty))
}

pub(super) fn enum_join(input: &Value, sep: &[u8], allow_any_map: bool) -> Evaluated<Value> {
    let mut out = Vec::new();
    for (idx, item) in elements_in(input.clone(), allow_any_map)?.enumerate() {
        if idx > 0 {
            out.extend_from_slice(sep);
        }
        match item {
            Value::Binary(b) => out.extend_from_slice(&b),
            Value::Atom(a) if a == "nil" => {}
            Value::Atom(a) => out.extend_from_slice(a.as_bytes()),
            Value::Int(n) => out.extend_from_slice(n.to_string().as_bytes()),
            Value::Big(b) => out.extend_from_slice(b.to_decimal().as_bytes()),
            Value::List { .. } => {
                if let Value::Binary(b) = chardata_to_string(&item)? {
                    out.extend_from_slice(&b);
                }
            }
            _ => return unsupported("Enum.join/2 with an unsupported element"),
        }
    }
    Ok(Value::Binary(out))
}

pub(super) fn module_concat(list: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = list else {
        return unsupported("Module.concat with a non-list");
    };
    let mut segs: Vec<String> = Vec::new();
    for item in items {
        let part = match item {
            Value::Atom(a) if a == "nil" => continue,
            Value::Atom(a) => a.strip_prefix("Elixir.").unwrap_or(a).to_owned(),
            Value::Binary(b) => {
                let Ok(s) = std::str::from_utf8(b) else {
                    return unsupported("Module.concat with non-UTF-8 binary");
                };
                s.strip_prefix("Elixir.").unwrap_or(s).to_owned()
            }
            _ => return unsupported("Module.concat with non-atom/binary element"),
        };
        if !part.is_empty() {
            segs.push(part);
        }
    }
    Ok(Value::atom(&format!("Elixir.{}", segs.join("."))))
}

pub(super) fn module_split(module: &Value) -> Evaluated<Value> {
    let text = match module {
        Value::Atom(a) => a.as_str(),
        Value::Binary(b) => match std::str::from_utf8(b) {
            Ok(s) => s,
            Err(_) => return unsupported("Module.split with non-UTF-8 binary"),
        },
        _ => return unsupported("Module.split with non-atom"),
    };
    let Some(rest) = text.strip_prefix("Elixir.") else {
        return unsupported("Module.split on a non-Elixir module");
    };
    Ok(Value::list(
        rest.split('.')
            .map(|part| Value::Binary(part.as_bytes().to_vec()))
            .collect(),
    ))
}

pub(super) fn access_fetch(container: &Value, key: &Value) -> Evaluated<Value> {
    match container {
        Value::Map(entries) => match entries
            .iter()
            .find(|(k, _)| crate::order::exactly_equal(k, key))
        {
            Some((_, val)) => Ok(Value::tuple(vec![Value::atom("ok"), val.clone()])),
            None => Ok(Value::atom("error")),
        },
        Value::List { items, tail: None } => {
            if let Value::Atom(_) = key {
                for item in items {
                    if let Value::Tuple(pair) = item
                        && pair.len() == 2
                        && crate::order::exactly_equal(&pair[0], key)
                    {
                        return Ok(Value::tuple(vec![Value::atom("ok"), pair[1].clone()]));
                    }
                }
                Ok(Value::atom("error"))
            } else {
                unsupported("Access.fetch/2 on keyword list with non-atom key")
            }
        }
        _ => unsupported("Access.fetch/2 on unsupported container"),
    }
}

pub(super) fn access_get(container: &Value, key: &Value, default: &Value) -> Evaluated<Value> {
    if matches!(container, Value::Atom(a) if a == "nil") {
        return Ok(default.clone());
    }
    match access_fetch(container, key)? {
        Value::Tuple(parts)
            if parts.len() == 2 && matches!(&parts[0], Value::Atom(a) if a == "ok") =>
        {
            Ok(parts[1].clone())
        }
        _ => Ok(default.clone()),
    }
}

pub(super) fn access_fetch_bang(container: &Value, key: &Value) -> Evaluated<Value> {
    match access_fetch(container, key)? {
        Value::Tuple(parts)
            if parts.len() == 2 && matches!(&parts[0], Value::Atom(a) if a == "ok") =>
        {
            Ok(parts[1].clone())
        }
        _ => crate::error(Value::atom("Elixir.KeyError")),
    }
}

pub(super) fn split_patterns(text: &[u8], patterns: &Value, opts: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = patterns else {
        return unsupported("String.split with non-list pattern");
    };
    let mut pats: Vec<&[u8]> = Vec::with_capacity(items.len());
    for item in items {
        let Value::Binary(p) = item else {
            return unsupported("String.split with non-binary pattern element");
        };
        if p.is_empty() {
            return unsupported("String.split with empty binary pattern");
        }
        pats.push(p.as_slice());
    }
    let Value::List {
        items: opt_items,
        tail: None,
    } = opts
    else {
        return unsupported("String.split/3 with non-list options");
    };
    let mut trim = false;
    let mut parts_limit: Option<usize> = None;
    for opt in opt_items {
        let Value::Tuple(pair) = opt else {
            return unsupported("String.split/3 with non-keyword option");
        };
        match pair.as_slice() {
            [Value::Atom(k), Value::Atom(v)] if k == "trim" && v == "true" => trim = true,
            [Value::Atom(k), Value::Atom(v)] if k == "trim" && v == "false" => trim = false,
            [Value::Atom(k), Value::Atom(v)] if k == "parts" && v == "infinity" => {
                parts_limit = None
            }
            [Value::Atom(k), Value::Int(n)] if k == "parts" && *n >= 1 => {
                parts_limit = Some(*n as usize);
            }
            _ => return unsupported("String.split/3 with unsupported option"),
        }
    }
    let mut out: Vec<Value> = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i <= text.len() {
        if let Some(limit) = parts_limit
            && out.len() + 1 == limit
        {
            break;
        }
        if i < text.len()
            && let Some(matched) = pats.iter().find(|p| text[i..].starts_with(p))
        {
            let chunk = &text[start..i];
            if !trim || !chunk.is_empty() {
                out.push(Value::Binary(chunk.to_vec()));
            }
            i += matched.len();
            start = i;
        } else {
            i += 1;
        }
    }
    let rest = &text[start..];
    if !trim || !rest.is_empty() {
        out.push(Value::Binary(rest.to_vec()));
    }
    Ok(Value::list(out))
}
