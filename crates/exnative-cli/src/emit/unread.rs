//! Names that generated code gives but never reads. Rust warns about each,
//! and `_` says the same without one.
//!
//! Text in quotes counts as code, because a format string can read a name.
//! A name that is only part of a message therefore stays, with its warning.

use std::collections::HashSet;

/// The names in `code`: O(code).
fn names(code: &str) -> impl Iterator<Item = &str> {
    code.split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
}

/// `name` if the code reads it, and `_` if not.
pub(super) fn or_wildcard<'a>(name: &'a str, code: &str) -> &'a str {
    if names(code).any(|read| read == name) {
        name
    } else {
        "_"
    }
}

/// The variables, written as `v1`, that the code reads.
pub(super) fn variables(code: &str) -> HashSet<u32> {
    names(code)
        .filter_map(|name| name.strip_prefix('v')?.parse().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_whole_names() {
        let code = r#"f(v1.clone(), _v4, v5x); write!(out, "{v2} '\"'"); v6"#;
        assert_eq!(or_wildcard("v1", code), "v1");
        assert_eq!(or_wildcard("v2", code), "v2");
        assert_eq!(or_wildcard("v4", code), "_");
        assert_eq!(or_wildcard("v5", code), "_");
        assert_eq!(variables(code), HashSet::from([1, 2, 6]));
    }
}
