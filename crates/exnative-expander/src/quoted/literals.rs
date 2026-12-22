//! Display forms accepted by Macro.to_string/1. In particular, charlists
//! use printable ASCII even when a binary can display a Unicode letter.
use super::{Integer, Term};

pub(super) fn string(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut chars = text.chars().peekable();
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    while let Some(c) = chars.next() {
        match c {
            '\0' => out.push_str("\\0"),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\x0b' => out.push_str("\\v"),
            '\x0c' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\x1b' => out.push_str("\\e"),
            '\x7f' => out.push_str("\\d"),
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '#' if chars.peek() == Some(&'{') => out.push_str("\\#"),
            ' '..='~' => out.push(c),
            c if c.escape_debug().count() == 1 => out.push(c),
            _ => return None,
        }
    }
    out.push('"');
    Some(out)
}

pub(super) fn charlist(items: &[Term]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let bytes = items
        .iter()
        .map(|item| match item {
            Term::Integer(Integer::Small(n @ (7..=13 | 27 | 32..=126))) => Some(*n as u8),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(format!("~c{}", string(&bytes)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_uses_the_quoted_forms_of_strings_and_integer_lists() {
        let show = |values: &[i64]| {
            super::super::to_string(&Term::list(values.iter().copied().map(Term::int).collect()))
                .unwrap()
        };
        assert_eq!(show(&[]), "[]");
        assert_eq!(show(&[1, 2, 3]), "[1, 2, 3]");
        assert_eq!(show(&[32, 127]), "[32, 127]");
        assert_eq!(show(&[233]), "[233]");
        assert_eq!(show(&[65, 10, 66]), "~c\"A\\nB\"");
        assert_eq!(show(&[35, 123, 120, 125]), "~c\"\\#{x}\"");
        assert_eq!(string("é".as_bytes()).as_deref(), Some("\"é\""));
        assert_eq!(string("→".as_bytes()).as_deref(), Some("\"→\""));
        assert_eq!(string(b"#{").as_deref(), Some("\"\\#{\""));
        assert_eq!(string(b"\0").as_deref(), Some("\"\\0\""));
    }
}
