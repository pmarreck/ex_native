//! Relative URI references in compile-time expressions and struct defaults.
use super::{Evaluated, Frame, Value};

fn unreserved(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"-._~".contains(&b)
}

fn reserved(b: u8) -> bool {
    b"!#$&'()*+,/:;=?@[]".contains(&b)
}

// URI predicates see individual bytes, including each byte of UTF-8.
// Keep callback order and propagate failures before advancing.
pub(super) fn codec(frame: &Frame<'_>, name: &str, args: &[Value]) -> Option<Evaluated<Value>> {
    Some(match (name, args) {
        ("encode", [Value::Binary(bytes)]) => {
            encode(bytes, false, |b| Ok(unreserved(b) || reserved(b)))
        }
        ("encode", [Value::Binary(bytes), fun @ Value::Fun(f)]) if f.arity() == 1 => {
            encode(bytes, false, |b| {
                Ok(frame
                    .apply(fun.clone(), vec![Value::Int(i64::from(b))])?
                    .is_truthy())
            })
        }
        ("encode_www_form", [Value::Binary(bytes)]) => encode(bytes, true, |b| Ok(unreserved(b))),
        ("decode" | "decode_www_form", [Value::Binary(bytes)]) => {
            Ok(decode(bytes, name == "decode_www_form"))
        }
        ("char_reserved?" | "char_unreserved?" | "char_unescaped?", [value]) => {
            let byte = match value {
                Value::Int(n) => u8::try_from(*n).ok(),
                _ => None,
            };
            Ok(Value::boolean(byte.is_some_and(|b| match name {
                "char_reserved?" => reserved(b),
                "char_unreserved?" => unreserved(b),
                _ => reserved(b) || unreserved(b),
            })))
        }
        _ => return None,
    })
}

fn encode(
    bytes: &[u8],
    form: bool,
    mut keep: impl FnMut(u8) -> Evaluated<bool>,
) -> Evaluated<Value> {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut encoded = Vec::with_capacity(bytes.len());
    for &b in bytes {
        if form && b == b' ' {
            encoded.push(b'+');
        } else if keep(b)? {
            encoded.push(b);
        } else {
            encoded.extend_from_slice(&[b'%', HEX[(b >> 4) as usize], HEX[(b & 15) as usize]]);
        }
    }
    Ok(Value::Binary(encoded))
}

fn decode(mut bytes: &[u8], form: bool) -> Value {
    let mut decoded = Vec::with_capacity(bytes.len());
    while let Some((&b, rest)) = bytes.split_first() {
        if let [b'%', hi, lo, tail @ ..] = bytes
            && let Some(high) = char::from(*hi).to_digit(16)
            && let Some(low) = char::from(*lo).to_digit(16)
        {
            decoded.push(((high << 4) | low) as u8);
            bytes = tail;
        } else {
            // A malformed escape consumes only the percent sign.
            decoded.push(if form && b == b'+' { b' ' } else { b });
            bytes = rest;
        }
    }
    Value::Binary(decoded)
}

// URI.new/1 and new!/1 validate input before returning a struct. Leave
// invalid references unsupported until the evaluator can report URI.Error.
pub(super) fn checked(bytes: &[u8]) -> Option<Value> {
    let mut fragment = false;
    for &byte in bytes {
        match byte {
            b'#' if !fragment => fragment = true,
            b if b.is_ascii_alphanumeric() || b"!$%&'()*+,-./:;=?@_~".contains(&b) => {}
            _ => return None,
        }
    }
    relative(bytes)
}

fn split(bytes: &[u8], delimiter: u8) -> (&[u8], Value) {
    match bytes.iter().position(|&b| b == delimiter) {
        Some(i) => (&bytes[..i], Value::Binary(bytes[i + 1..].to_vec())),
        None => (bytes, Value::nil()),
    }
}

pub(super) fn relative(bytes: &[u8]) -> Option<Value> {
    let (reference, fragment) = split(bytes, b'#');
    let (path, query) = split(reference, b'?');
    // Schemes and network-path references require authority and port
    // handling. A multiline fragment has special handling in Elixir.
    if path.starts_with(b"//")
        || path.iter().take_while(|&&b| b != b'/').any(|&b| b == b':')
        || matches!(&fragment, Value::Binary(text) if text.contains(&b'\n'))
    {
        return None;
    }
    let path = if path.is_empty() {
        Value::nil()
    } else {
        Value::Binary(path.to_vec())
    };
    Some(Value::map(vec![
        (Value::atom("__struct__"), Value::atom("Elixir.URI")),
        (Value::atom("scheme"), Value::nil()),
        (Value::atom("authority"), Value::nil()),
        (Value::atom("userinfo"), Value::nil()),
        (Value::atom("host"), Value::nil()),
        (Value::atom("port"), Value::nil()),
        (Value::atom("path"), path),
        (Value::atom("query"), query),
        (Value::atom("fragment"), fragment),
    ]))
}

#[test]
fn checked_references_do_not_let_invalid_input_fall_through_to_parse() {
    for input in ["/雪", "space here", "x#one#two", "/[", "a\n"] {
        assert!(relative(input.as_bytes()).is_some());
        assert!(checked(input.as_bytes()).is_none());
    }
    for input in ["//host", "http://host/"] {
        assert!(checked(input.as_bytes()).is_none());
    }
}

#[test]
fn empty_path_and_empty_query_or_fragment_have_distinct_values() {
    use crate::value::get;
    for (input, path, query, fragment) in [
        ("", None, None, None),
        ("?#", None, Some(""), Some("")),
        ("/a:b?x?y#z#k", Some("/a:b"), Some("x?y"), Some("z#k")),
    ] {
        let Some(Value::Map(fields)) = relative(input.as_bytes()) else {
            panic!("relative reference {input:?}")
        };
        for (key, expected) in [("path", path), ("query", query), ("fragment", fragment)] {
            let actual = get(&fields, &Value::atom(key)).unwrap();
            let expected =
                expected.map_or_else(Value::nil, |s| Value::Binary(s.as_bytes().to_vec()));
            assert_eq!(actual.to_term(), expected.to_term());
        }
    }
    for input in ["//host", "https://host/", "mailto:a", "#line\nend"] {
        assert!(relative(input.as_bytes()).is_none());
    }
}
