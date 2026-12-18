//! A declaration puts the current implementation aside. The next
//! definition at the same arity starts a fresh set of clauses. Restore
//! only the defaults for which the module supplied no replacement.
use crate::functions::{Definition, Definitions, Stored};
use crate::state::Env;
use crate::{Expanded, file_error, imports, meta, quoted, unsupported, worded};
use exnative_syntax::term::Term;

type Key = (String, usize);

pub(super) fn declarations(at: &Term, args: &Term, e: &Env) -> Expanded<Vec<Key>> {
    let Some([value]) = meta::list(args) else {
        return unsupported("defoverridable without a declaration list");
    };
    if !matches!(
        crate::dispatch::declaration(at, "defoverridable", 1, e)?,
        crate::dispatch::Import::Macro { .. }
    ) {
        return unsupported("defoverridable without an unambiguous Kernel import");
    }
    let Some(keys) = imports::keyword_list(value) else {
        return unsupported("defoverridable with a behaviour or computed keys");
    };
    e.counter.set(e.counter.get() + 1);
    Ok(keys)
}

#[derive(Default)]
pub(super) struct Overrides(Stored);

impl Overrides {
    pub(super) fn mark(
        &mut self,
        module: &str,
        at: &Term,
        keys: Vec<Key>,
        definitions: &mut Definitions,
    ) -> Expanded<()> {
        for key in keys {
            let Some(current) = definitions.take(&key) else {
                let (name, arity) = key;
                let Some(name) = quoted::remote_name(&name) else {
                    return crate::raise("Elixir.ArgumentError");
                };
                return crate::macro_error(
                    at,
                    "ArgumentError",
                    &format!(
                        "cannot make function {name}/{arity} overridable because it was not defined"
                    ),
                );
            };
            if let Some(previous) = self.0.get(&key) {
                check_kind(module, &key, previous, &current)?;
            }
            self.0.insert(key, current);
        }
        Ok(())
    }

    pub(super) fn restore(self, module: &str, definitions: &mut Definitions) -> Expanded<()> {
        let mut stored = definitions.stored.borrow_mut();
        for (key, mut previous) in self.0 {
            if let Some(current) = stored.get(&key) {
                check_kind(module, &key, &previous, current)?;
            } else {
                previous.meta = meta::prepend(&previous.meta, "from_super", Term::atom("false"));
                stored.insert(key, previous);
            }
        }
        Ok(())
    }
}

fn check_kind(
    module: &str,
    (name, arity): &Key,
    previous: &Definition,
    current: &Definition,
) -> Expanded<()> {
    let describe = |d: &Definition| match d.kind.as_str() {
        "def" | "defp" => "function (def, defp)",
        _ => "macro (defmacro, defmacrop)",
    };
    let (before, after) = (describe(previous), describe(current));
    if before == after {
        return Ok(());
    }
    let module = quoted::inspect_atom(module).unwrap_or_else(|| module.to_owned());
    file_error(
        &current.meta,
        worded(
            "bad_kind",
            format!("cannot override {before} {name}/{arity} in module {module} as a {after}"),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use exnative_syntax::parse::{Options, string_to_quoted};

    #[test]
    fn a_computed_declaration_cannot_silently_keep_the_original_clauses() {
        for value in ["Server", "keys", "[run: count()]"] {
            let source = format!("defoverridable {value}");
            let options = Options {
                columns: true,
                token_metadata: true,
            };
            let form = string_to_quoted(&source, "declare.ex", options).expect("parses");
            let (_, at, args) = meta::triple(&form).expect("a call");
            let error = declarations(at, args, &Env::new("declare.ex")).unwrap_err();
            assert_eq!(
                error,
                crate::Stop::Unsupported("defoverridable with a behaviour or computed keys".into())
            );
        }
    }
}
