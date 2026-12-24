//! Pure String, Path, and Enum helpers for compile-time evaluation.

use crate::bigint::Big;
use crate::comprehensions::elements_in;
use crate::{Evaluated, Value, unsupported};

pub(super) fn chardata_to_string(value: &Value) -> Evaluated<Value> {
    let mut out = Vec::new();
    append_chardata(value, &mut out)?;
    Ok(Value::Binary(out))
}

fn append_chardata(value: &Value, out: &mut Vec<u8>) -> Evaluated<()> {
    match value {
        Value::Binary(bytes) => {
            out.extend_from_slice(bytes);
            Ok(())
        }
        Value::Int(code) => {
            let Ok(cp) = u32::try_from(*code) else {
                return unsupported("String.Chars.to_string/1 with an invalid codepoint");
            };
            let Some(ch) = char::from_u32(cp) else {
                return unsupported("String.Chars.to_string/1 with an invalid codepoint");
            };
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            Ok(())
        }
        Value::List { items, tail } => {
            for item in items {
                append_chardata(item, out)?;
            }
            if let Some(tail) = tail {
                append_chardata(tail, out)?;
            }
            Ok(())
        }
        _ => unsupported("String.Chars.to_string/1 with non-chardata list element"),
    }
}

pub(super) fn enum_concat(input: &Value, allow_any_map: bool) -> Evaluated<Value> {
    let mut out = Vec::new();
    for inner in elements_in(input.clone(), allow_any_map)? {
        out.extend(elements_in(inner, allow_any_map)?);
    }
    Ok(Value::list(out))
}

pub(super) fn enum_concat_pair(
    left: &Value,
    right: &Value,
    allow_any_map: bool,
) -> Evaluated<Value> {
    let mut out: Vec<Value> = elements_in(left.clone(), allow_any_map)?.collect();
    out.extend(elements_in(right.clone(), allow_any_map)?);
    Ok(Value::list(out))
}

pub(super) fn macro_env_location(env: &Value) -> Evaluated<Value> {
    let Value::Map(entries) = env else {
        return unsupported("Macro.Env.location/1 with a non-map");
    };
    let mut out = Vec::new();
    for key in ["file", "line"] {
        if let Some((_, val)) = entries
            .iter()
            .find(|(k, _)| matches!(k, Value::Atom(name) if name == key))
        {
            out.push(Value::tuple(vec![Value::atom(key), val.clone()]));
        }
    }
    Ok(Value::list(out))
}

pub(super) fn enum_reverse(input: &Value, allow_any_map: bool) -> Evaluated<Value> {
    let mut items: Vec<Value> = elements_in(input.clone(), allow_any_map)?.collect();
    items.reverse();
    Ok(Value::list(items))
}

pub(super) fn enum_reverse_onto(
    input: &Value,
    tail: &Value,
    allow_any_map: bool,
) -> Evaluated<Value> {
    let mut items: Vec<Value> = elements_in(input.clone(), allow_any_map)?.collect();
    items.reverse();
    items.extend(elements_in(tail.clone(), allow_any_map)?);
    Ok(Value::list(items))
}

pub(super) fn path_expand(path: &[u8]) -> Evaluated<Value> {
    let Ok(text) = std::str::from_utf8(path) else {
        return unsupported("Path.expand/1 with non-UTF-8 path");
    };
    let abs = text.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in text.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(last) = parts.last()
                    && *last != ".."
                {
                    parts.pop();
                } else if !abs {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let out = if abs {
        format!("/{}", parts.join("/"))
    } else if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    };
    Ok(Value::Binary(out.into_bytes()))
}

pub(super) fn enum_intersperse(
    input: &Value,
    sep: &Value,
    allow_any_map: bool,
) -> Evaluated<Value> {
    let mut out = Vec::new();
    for (idx, item) in elements_in(input.clone(), allow_any_map)?.enumerate() {
        if idx > 0 {
            out.push(sep.clone());
        }
        out.push(item);
    }
    Ok(Value::list(out))
}

pub(super) fn enum_in(needle: &Value, enumerable: &Value, allow_any_map: bool) -> Evaluated<Value> {
    for item in elements_in(enumerable.clone(), allow_any_map)? {
        if let Value::Atom(flag) = crate::erlang::call("==", vec![item, needle.clone()])?
            && flag == "true"
        {
            return Ok(Value::boolean(true));
        }
    }
    Ok(Value::boolean(false))
}

pub(super) fn zip(left: &Value, right: &Value, allow_any_map: bool) -> Evaluated<Value> {
    Ok(Value::list(
        elements_in(left.clone(), allow_any_map)?
            .zip(elements_in(right.clone(), allow_any_map)?)
            .map(|(a, b)| Value::tuple(vec![a, b]))
            .collect(),
    ))
}

pub(super) fn split_whitespace(text: &[u8]) -> Value {
    let Ok(s) = std::str::from_utf8(text) else {
        return Value::list(vec![]);
    };
    Value::list(
        s.split_whitespace()
            .map(|part| Value::Binary(part.as_bytes().to_vec()))
            .collect(),
    )
}

pub(super) fn string_replace(text: &[u8], pattern: &Value, replacement: &[u8]) -> Evaluated<Value> {
    if let Value::Map(entries) = pattern
        && entries.iter().any(|(k, v)| {
            matches!(k, Value::Atom(k) if k == "__struct__")
                && matches!(v, Value::Atom(v) if v == "Elixir.Regex")
        })
        && let Some((_, Value::Binary(source))) = entries
            .iter()
            .find(|(k, _)| matches!(k, Value::Atom(k) if k == "source"))
    {
        return regex_charclass_replace(text, source, replacement);
    }
    let patterns: Vec<Vec<u8>> = match pattern {
        Value::Binary(p) if !p.is_empty() => vec![p.clone()],
        Value::List { items, tail: None } => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let Value::Binary(p) = item else {
                    return unsupported("String.replace/3 with a non-binary pattern");
                };
                if p.is_empty() {
                    return unsupported("String.replace/3 with an empty pattern");
                }
                out.push(p.clone());
            }
            out
        }
        _ => return unsupported("String.replace/3 with an unsupported pattern"),
    };
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some(matched) = patterns
            .iter()
            .find(|p| text[i..].starts_with(p.as_slice()))
        {
            out.extend_from_slice(replacement);
            i += matched.len();
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    Ok(Value::Binary(out))
}

fn regex_charclass_replace(text: &[u8], source: &[u8], replacement: &[u8]) -> Evaluated<Value> {
    let Ok(pat) = std::str::from_utf8(source) else {
        return unsupported("String.replace/3 with a non-UTF-8 regex");
    };
    let Some(inner) = pat.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return unsupported(format!("String.replace/3 with regex /{pat}/"));
    };
    let (negated, spec) = match inner.strip_prefix('^') {
        Some(rest) => (true, rest),
        None => (false, inner),
    };
    let chars: Vec<char> = spec.chars().collect();
    let mut ranges: Vec<(char, char)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            return unsupported(format!("String.replace/3 with escaped regex /{pat}/"));
        }
        if i + 2 < chars.len() && chars[i + 1] == '-' {
            ranges.push((chars[i], chars[i + 2]));
            i += 3;
        } else {
            ranges.push((chars[i], chars[i]));
            i += 1;
        }
    }
    let Ok(s) = std::str::from_utf8(text) else {
        return unsupported("String.replace/3 regex on non-UTF-8 input");
    };
    let mut out = Vec::with_capacity(text.len());
    for ch in s.chars() {
        let in_set = ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi);
        if in_set ^ negated {
            out.extend_from_slice(replacement);
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    Ok(Value::Binary(out))
}

pub(super) fn string_to_integer(text: &[u8], base: u32) -> Evaluated<Value> {
    let Ok(s) = std::str::from_utf8(text) else {
        return unsupported("String.to_integer with non-UTF-8 input");
    };
    let (negative, digits) = if let Some(rest) = s.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (false, rest)
    } else {
        (false, s)
    };
    if digits.is_empty() {
        return unsupported("String.to_integer with empty digits");
    }
    let radix = Big::from_i64(i64::from(base));
    let mut acc = Big::from_i64(0);
    for ch in digits.chars() {
        let Some(d) = ch.to_digit(base) else {
            return unsupported("String.to_integer with invalid digit");
        };
        acc = acc.mul(&radix).add(&Big::from_i64(i64::from(d)));
    }
    if negative {
        acc = acc.neg();
    }
    Ok(Value::integer(acc))
}

pub(super) fn enum_split(input: &Value, count: i64, allow_any_map: bool) -> Evaluated<Value> {
    let items: Vec<Value> = elements_in(input.clone(), allow_any_map)?.collect();
    let split_at = if count < 0 {
        items.len().saturating_sub(count.unsigned_abs() as usize)
    } else {
        (count as usize).min(items.len())
    };
    let (left, right) = items.split_at(split_at);
    Ok(Value::tuple(vec![
        Value::list(left.to_vec()),
        Value::list(right.to_vec()),
    ]))
}

pub(super) fn split_binary(text: &[u8], pattern: &[u8]) -> Value {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i + pattern.len() <= text.len() {
        if &text[i..i + pattern.len()] == pattern {
            parts.push(Value::Binary(text[start..i].to_vec()));
            i += pattern.len();
            start = i;
        } else {
            i += 1;
        }
    }
    parts.push(Value::Binary(text[start..].to_vec()));
    Value::list(parts)
}

pub(super) fn split_binary_opts(text: &[u8], pattern: &[u8], opts: &Value) -> Evaluated<Value> {
    let Value::List { items, tail: None } = opts else {
        return unsupported("String.split/3 with non-list options");
    };
    let mut trim = false;
    let mut parts_limit: Option<usize> = None;
    for opt in items {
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
    let mut pos = 0;
    while pos <= text.len() {
        if trim && text[pos..].starts_with(pattern) {
            pos += pattern.len();
            continue;
        }
        if let Some(limit) = parts_limit
            && out.len() + 1 == limit
        {
            let rest = &text[pos..];
            if !trim || !rest.is_empty() {
                out.push(Value::Binary(rest.to_vec()));
            }
            break;
        }
        if let Some(rel) = text[pos..]
            .windows(pattern.len())
            .position(|w| w == pattern)
        {
            let chunk = &text[pos..pos + rel];
            if !trim || !chunk.is_empty() {
                out.push(Value::Binary(chunk.to_vec()));
            }
            pos += rel + pattern.len();
        } else {
            let rest = &text[pos..];
            if !trim || !rest.is_empty() {
                out.push(Value::Binary(rest.to_vec()));
            }
            break;
        }
    }
    Ok(Value::list(out))
}

pub(super) fn string_trim(text: &[u8]) -> Evaluated<Value> {
    let Ok(s) = std::str::from_utf8(text) else {
        return unsupported("String.trim/1 on non-UTF-8 input");
    };
    Ok(Value::Binary(s.trim().as_bytes().to_vec()))
}

pub(super) fn string_trim_leading(text: &[u8], pat: Option<&[u8]>) -> Evaluated<Value> {
    match pat {
        None => {
            let Ok(s) = std::str::from_utf8(text) else {
                return unsupported("String.trim_leading/1 on non-UTF-8 input");
            };
            Ok(Value::Binary(s.trim_start().as_bytes().to_vec()))
        }
        Some([]) => Ok(Value::Binary(text.to_vec())),
        Some(p) => {
            let mut cur = text;
            while let Some(rest) = cur.strip_prefix(p) {
                cur = rest;
            }
            Ok(Value::Binary(cur.to_vec()))
        }
    }
}

pub(super) fn string_trim_trailing(text: &[u8], pat: Option<&[u8]>) -> Evaluated<Value> {
    match pat {
        None => {
            let Ok(s) = std::str::from_utf8(text) else {
                return unsupported("String.trim_trailing/1 on non-UTF-8 input");
            };
            Ok(Value::Binary(s.trim_end().as_bytes().to_vec()))
        }
        Some([]) => Ok(Value::Binary(text.to_vec())),
        Some(p) => {
            let mut cur = text;
            while let Some(rest) = cur.strip_suffix(p) {
                cur = rest;
            }
            Ok(Value::Binary(cur.to_vec()))
        }
    }
}

pub(super) fn string_contains(text: &[u8], pattern: &Value) -> Evaluated<Value> {
    let found = match pattern {
        Value::Binary(p) => p.is_empty() || text.windows(p.len()).any(|w| w == p.as_slice()),
        Value::List { items, tail: None } => {
            let mut any = false;
            for item in items {
                let Value::Binary(p) = item else {
                    return unsupported("String.contains?/2 with non-binary list element");
                };
                if p.is_empty() || text.windows(p.len()).any(|w| w == p.as_slice()) {
                    any = true;
                    break;
                }
            }
            any
        }
        _ => return unsupported("String.contains?/2 with unsupported pattern"),
    };
    Ok(Value::boolean(found))
}

pub(super) fn map_keys(entries: &[(Value, Value)], ordered: bool) -> Value {
    let mut keys: Vec<Value> = entries.iter().map(|(k, _)| k.clone()).collect();
    if ordered {
        keys.sort_by(crate::order::compare);
    }
    Value::list(keys)
}

pub(super) fn path_join_list(items: &[Value]) -> Evaluated<Value> {
    let mut acc = Vec::new();
    for item in items {
        let Value::Binary(seg) = item else {
            return unsupported("Path.join/1 with a non-binary segment");
        };
        if acc.is_empty() {
            acc.extend_from_slice(seg);
        } else {
            let trimmed = seg.strip_prefix(b"/").unwrap_or(seg);
            if trimmed.is_empty() {
                continue;
            }
            while acc.len() > 1 && acc.ends_with(b"/") {
                acc.pop();
            }
            if !acc.ends_with(b"/") {
                acc.push(b'/');
            }
            acc.extend_from_slice(trimmed);
        }
    }
    Ok(Value::Binary(acc))
}

pub(super) fn path_join_pair(left: &[u8], right: &[u8]) -> Evaluated<Value> {
    path_join_list(&[Value::Binary(left.to_vec()), Value::Binary(right.to_vec())])
}

pub(super) fn enum_fetch_bang(input: &Value, index: i64, allow_any_map: bool) -> Evaluated<Value> {
    let items: Vec<Value> = elements_in(input.clone(), allow_any_map)?.collect();
    let idx = if index < 0 {
        items.len() as i64 + index
    } else {
        index
    };
    if idx < 0 || idx as usize >= items.len() {
        return unsupported("Enum.fetch!/2 out of bounds");
    }
    Ok(items[idx as usize].clone())
}

pub(super) fn enum_into(input: &Value, target: &Value, allow_any_map: bool) -> Evaluated<Value> {
    match target {
        Value::List { items, tail: None } => {
            let mut out = items.clone();
            out.extend(elements_in(input.clone(), allow_any_map)?);
            Ok(Value::list(out))
        }
        Value::Map(entries) => {
            let mut map = entries.clone();
            for item in elements_in(input.clone(), allow_any_map)? {
                let Value::Tuple(pair) = item else {
                    return unsupported("Enum.into/2 into a map with a non-pair element");
                };
                let [key, val] = pair.as_slice() else {
                    return unsupported("Enum.into/2 into a map with a non-pair element");
                };
                if let Some(existing) = map
                    .iter_mut()
                    .find(|(k, _)| crate::order::exactly_equal(k, key))
                {
                    existing.1 = val.clone();
                } else {
                    map.push((key.clone(), val.clone()));
                }
            }
            Ok(Value::map(map))
        }
        _ => unsupported("Enum.into/2 into a non-list, non-map target"),
    }
}
