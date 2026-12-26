//! Relative URI references in compile-time expressions and struct defaults.
use crate::Value;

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
