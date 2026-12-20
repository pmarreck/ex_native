//! An Elixir alias and a raw atom can name different modules exporting
//! the same function. Keep the normal entry spelling for the alias.
//! Only the backend key changes. Values, captures and public reflection
//! still use the exact atom.
use super::Project;
use std::borrow::Cow;

pub(crate) fn module_id<'a>(atom: &'a str, known: impl Fn(&str) -> bool) -> Cow<'a, str> {
    if let Some(module) = atom.strip_prefix("Elixir.") {
        return Cow::Borrowed(module);
    }
    if !known(atom) || !known(&format!("Elixir.{atom}")) {
        return Cow::Borrowed(atom);
    }
    // Even the internal spelling can be a legal source module. The last
    // separator and decimal index also keep different raw atoms distinct.
    for index in 0usize.. {
        let key = format!(":{atom}#{index}");
        if !known(&key) && !known(&format!("Elixir.{key}")) {
            return Cow::Owned(key);
        }
    }
    unreachable!("a finite module inventory always has a free key")
}

impl Project {
    pub(crate) fn module_id<'a>(&self, atom: &'a str) -> Cow<'a, str> {
        module_id(atom, |name| {
            self.available_modules
                .binary_search_by(|m| m.as_str().cmp(name))
                .is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_keys_respect_reserved_names() {
        let names = ["Api", "Elixir.Api", ":Api#0", "Elixir.:Api#1", "other"];
        let keys: std::collections::BTreeSet<_> = names
            .iter()
            .map(|name| module_id(name, |m| names.contains(&m)))
            .collect();
        assert_eq!(keys.len(), names.len());
        assert!(keys.contains("Api") && keys.contains("other"));
    }
}
