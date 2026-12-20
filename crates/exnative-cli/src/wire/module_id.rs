//! An Elixir alias and a raw atom can name different modules exporting
//! the same function. Keep the normal entry spelling for the alias.
//! Only the backend key changes. Values, captures and public reflection
//! still use the exact atom.
use super::Project;
use std::borrow::Cow;
// Adapter-only modules have no expanded Elixir declaration. Register a
// public operation from each one so tests can verify that the compiler
// implements it. Private compiler hooks such as exnative_bif stay hidden.
pub(crate) const ADAPTER_MODULES: &[(&str, &str, usize)] = &[
    ("application", "stop", 1),
    ("binary", "compile_pattern", 1),
    ("calendar", "universal_time", 0),
    ("elixir_utils", "read_file_type", 1),
    ("erlang", "atom_to_binary", 1),
    ("erts_internal", "cmp_term", 2),
    ("ets", "new", 2),
    ("file", "write", 2),
    ("filelib", "safe_relative_path", 2),
    ("filename", "basename", 1),
    ("gen_server", "call", 2),
    ("gen_tcp", "listen", 2),
    ("gen_udp", "open", 2),
    ("global", "whereis_name", 1),
    ("inet", "port", 1),
    ("init", "get_argument", 1),
    ("io", "put_chars", 1),
    ("lists", "map", 2),
    ("maps", "get", 2),
    ("math", "pi", 0),
    ("os", "getenv", 1),
    ("persistent_term", "get", 1),
    ("rand", "uniform", 0),
    ("random", "seed", 1),
    ("re", "run", 2),
    ("string", "length", 1),
    ("sys", "suspend", 1),
    ("unicode", "characters_to_nfc_binary", 1),
    ("unicode_util", "cp", 1),
];

pub(crate) fn module_id<'a>(atom: &'a str, known: impl Fn(&str) -> bool) -> Cow<'a, str> {
    let module = atom.strip_prefix("Elixir.").unwrap_or(atom);
    let primitive = ADAPTER_MODULES
        .binary_search_by_key(&module, |&(name, ..)| name)
        .is_ok();
    // The BIF table owns its raw Erlang name. All other short keys
    // belong to the Elixir module when both names exist.
    if (atom == module) == primitive || !known(atom) {
        return Cow::Borrowed(module);
    }
    if !primitive && !known(&format!("Elixir.{atom}")) {
        return Cow::Borrowed(module);
    }
    #[cfg(feature = "independent")]
    if let Some(label) = exnative_expander::quoted::inspect_atom(atom)
        && label != module
        && !known(&label)
        && !known(&format!("Elixir.{label}"))
    {
        return Cow::Owned(label);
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
    fn erlang_adapters_own_their_keys() {
        assert!(ADAPTER_MODULES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for &(raw, ..) in ADAPTER_MODULES {
            let other = format!("Elixir.{raw}");
            let known = |name: &str| name == raw || name == other;
            assert_eq!(module_id(raw, known), raw);
            assert_ne!(module_id(&other, known), raw);
        }
    }

    #[test]
    fn distinct_keys_respect_reserved_names() {
        let names = [
            "Api",
            "Elixir.Api",
            ":Api",
            ":Api#0",
            "Elixir.:Api#1",
            "other",
        ];
        let keys: std::collections::BTreeSet<_> = names
            .iter()
            .map(|name| module_id(name, |m| names.contains(&m)))
            .collect();
        assert_eq!(keys.len(), names.len());
        assert!(keys.contains("Api") && keys.contains("other"));
    }
}
