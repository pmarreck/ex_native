//! `Path` string-manipulation builtins for compile-time evaluation.

use super::helpers::chardata_to_string;
use crate::{Evaluated, Value, unsupported};

fn segment(value: &Value) -> Evaluated<std::borrow::Cow<'_, [u8]>> {
    if let Value::Binary(bytes) = value {
        return Ok(std::borrow::Cow::Borrowed(bytes));
    }
    if matches!(value, Value::List { .. })
        && let Value::Binary(bytes) = chardata_to_string(value)?
    {
        return Ok(std::borrow::Cow::Owned(bytes));
    }
    unsupported("path segment other than a binary or charlist")
}

/// Application.app_dir/2 and Path.join/1 append each segment to the previous
/// result. Keep internal slashes and dot components as the pinned Elixir does.
// @big_o {"function":"exnative_eval::join_under","id":"path_join_under","n":"segments, chardata nodes and bytes","work":"append and trim segment boundaries","model":"O(n)"}
pub fn join_under(root: &[u8], parts: &[Value]) -> Evaluated<Value> {
    let mut path = root.to_vec();
    for part in parts {
        let bytes = segment(part)?;
        let relative = bytes.strip_prefix(b"/").unwrap_or(&bytes);
        if !path.is_empty() && !path.ends_with(b"/") {
            path.push(b'/');
        }
        path.extend_from_slice(relative);
        if path.len() > 1 && path.ends_with(b"/") {
            path.pop();
        }
    }
    Ok(Value::Binary(path))
}

pub(super) fn path_join_list(items: &[Value]) -> Evaluated<Value> {
    let Some((root, rest)) = items.split_first() else {
        return crate::error(Value::atom("function_clause"));
    };
    join_under(&segment(root)?, rest)
}

/// Resolve paths supplied by a macro without consulting the compiler host's
/// home directory or working directory.
fn expand_from(path: &Value, base: &Value) -> Evaluated<Value> {
    let path = segment(path)?;
    if path.starts_with(b"/") {
        return super::helpers::path_expand(&path);
    }
    if path.as_ref() == b"~" || path.starts_with(b"~/") {
        return unsupported("Path.expand/2 requiring a home directory");
    }
    let base = segment(base)?;
    if !base.starts_with(b"/") {
        return unsupported("Path.expand/2 requiring a working directory");
    }
    let mut joined = base.into_owned();
    joined.push(b'/');
    joined.extend_from_slice(&path);
    super::helpers::path_expand(&joined)
}

pub(super) fn path_builtin(function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
    match (function, args) {
        ("split", [path]) => Some(split(path)),
        ("expand", [path, base]) => Some(expand_from(path, base)),
        ("basename", [Value::Binary(path)]) => Some(Ok(Value::Binary(basename(path)))),
        ("basename", [Value::Binary(path), Value::Binary(ext)]) => {
            let mut base = basename(path);
            if !ext.is_empty() && base.ends_with(ext) && base.len() > ext.len() {
                base.truncate(base.len() - ext.len());
            }
            Some(Ok(Value::Binary(base)))
        }
        ("dirname", [Value::Binary(path)]) => Some(Ok(Value::Binary(dirname(path)))),
        ("extname", [Value::Binary(path)]) => Some(Ok(Value::Binary(extname(path)))),
        ("rootname", [Value::Binary(path)]) => Some(Ok(Value::Binary(rootname(path, None)))),
        ("rootname", [Value::Binary(path), Value::Binary(ext)]) => {
            Some(Ok(Value::Binary(rootname(path, Some(ext)))))
        }
        ("relative_to_cwd", [Value::Binary(path)]) => Some(Ok(Value::Binary(path.clone()))),
        _ => None,
    }
}

// Use the same slash semantics as Path.join. Splitting keeps dot
// components and arbitrary bytes. It never consults the host file system.
fn split(path: &Value) -> Evaluated<Value> {
    let path = segment(path)?;
    let mut parts = Vec::new();
    if path.starts_with(b"/") {
        parts.push(Value::Binary(b"/".to_vec()));
    }
    parts.extend(
        path.split(|&byte| byte == b'/')
            .filter(|part| !part.is_empty())
            .map(|part| Value::Binary(part.to_vec())),
    );
    Ok(Value::list(parts))
}

pub(super) fn string_duplicate(bytes: &[u8], count: i64) -> Evaluated<Value> {
    let Ok(n) = usize::try_from(count) else {
        return unsupported("String.duplicate/2 with negative count");
    };
    let Some(total) = bytes.len().checked_mul(n) else {
        return unsupported("String.duplicate/2 overflow");
    };
    if total > 16 * 1024 * 1024 {
        return unsupported("String.duplicate/2 result exceeds 16 MiB");
    }
    let mut out = Vec::with_capacity(total);
    for _ in 0..n {
        out.extend_from_slice(bytes);
    }
    Ok(Value::Binary(out))
}

fn trim_trailing_slashes(mut path: &[u8]) -> &[u8] {
    while path.len() > 1 && path.ends_with(b"/") {
        path = &path[..path.len() - 1];
    }
    path
}

fn basename(path: &[u8]) -> Vec<u8> {
    let trimmed = trim_trailing_slashes(path);
    if trimmed.is_empty() || trimmed == b"/" {
        return Vec::new();
    }
    match trimmed.iter().rposition(|&b| b == b'/') {
        Some(pos) => trimmed[pos + 1..].to_vec(),
        None => trimmed.to_vec(),
    }
}

fn dirname(path: &[u8]) -> Vec<u8> {
    let trimmed = trim_trailing_slashes(path);
    if trimmed.is_empty() {
        return b".".to_vec();
    }
    if trimmed == b"/" {
        return b"/".to_vec();
    }
    match trimmed.iter().rposition(|&b| b == b'/') {
        None => b".".to_vec(),
        Some(0) => b"/".to_vec(),
        Some(pos) => trim_trailing_slashes(&trimmed[..pos]).to_vec(),
    }
}

fn extname(path: &[u8]) -> Vec<u8> {
    let base = basename(path);
    if base.len() <= 1 {
        return Vec::new();
    }
    match base.iter().rposition(|&b| b == b'.') {
        Some(pos) if pos > 0 => base[pos..].to_vec(),
        _ => Vec::new(),
    }
}

fn rootname(path: &[u8], ext: Option<&[u8]>) -> Vec<u8> {
    match ext {
        Some(suffix) => {
            if !suffix.is_empty() && path.ends_with(suffix) {
                path[..path.len() - suffix.len()].to_vec()
            } else {
                path.to_vec()
            }
        }
        None => {
            let ext = extname(path);
            if ext.is_empty() {
                path.to_vec()
            } else {
                path[..path.len() - ext.len()].to_vec()
            }
        }
    }
}
