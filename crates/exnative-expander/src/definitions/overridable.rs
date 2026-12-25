//! A declaration puts the current implementation aside. The next
//! definition at the same arity starts a fresh set of clauses. Restore
//! only the defaults for which the module supplied no replacement.
use crate::functions::{Definition, Definitions};
use crate::state::Env;
use crate::{Expanded, file_error, imports, meta, quoted, unsupported, worded};
use exnative_syntax::term::Term;

type Key = (String, usize);

#[derive(Debug)]
pub(super) enum Declaration {
    Keys(Vec<Key>),
    Behaviour(String, Vec<Key>),
}

// Prefer the actual compiled module even when its name coincides with
// a built-in behaviour. A callback has one entry per key, regardless of
// the number of alternatives or its optional flag.
fn contract(module: &str, e: &Env) -> Option<Vec<Key>> {
    if let Some(payload) = e.compiled.get(module) {
        let (_, _, specs) = meta::triple(payload)?;
        let interface = exnative_eval::behaviour::Behaviour::from_specs(specs)?;
        let mut keys = imports::keyword_list(&interface.callbacks())?;
        // Only the behaviour path translates exported macro names. An
        // explicit keyword declaration already uses source keys.
        for (name, arity) in &mut keys {
            if let Some(source) = name.strip_prefix("MACRO-") {
                *arity = arity.checked_sub(1)?;
                *name = source.to_owned();
            }
        }
        return Some(keys);
    }
    if e.loaded.contains_key(module) {
        return None;
    }
    imports::keyword_list(&exnative_eval::behaviour::Behaviour::otp(module)?.callbacks())
}

impl Declaration {
    // Attributes and definitions are installed in source order, after
    // expansion. Intersect the declared callbacks with the definitions
    // that are actually present at this point in the module body.
    pub(super) fn keys(self, at: &Term, e: &Env, definitions: &Definitions) -> Expanded<Vec<Key>> {
        let (name, keys) = match self {
            Self::Keys(keys) => return Ok(keys),
            Self::Behaviour(name, keys) => (name, keys),
        };
        let declared = e.attributes.borrow_mut().read("behaviour");
        if !declared
            .as_ref()
            .and_then(meta::list)
            .is_some_and(|names| names.contains(&Term::atom(&name)))
        {
            let Some(label) = quoted::inspect_atom(&name) else {
                return crate::raise("Elixir.ArgumentError");
            };
            return crate::macro_error(
                at,
                "ArgumentError",
                &format!(
                    "cannot pass module {label} as argument to defoverridable/1 because its corresponding behaviour is missing. Did you forget to add @behaviour {label}?"
                ),
            );
        }
        let definitions = definitions.stored.borrow();
        Ok(keys
            .into_iter()
            .filter(|key| definitions.contains_key(key))
            .collect())
    }
}

pub(super) fn input<'a>(at: &Term, args: &'a Term, e: &Env) -> Expanded<&'a Term> {
    let Some([value]) = meta::list(args) else {
        return unsupported("defoverridable without a declaration list");
    };
    if !matches!(
        crate::dispatch::declaration(at, "defoverridable", 1, e)?,
        crate::dispatch::Import::Macro { .. }
    ) {
        return unsupported("defoverridable without an unambiguous Kernel import");
    }
    e.counter.set(e.counter.get() + 1);
    Ok(value)
}

// Evaluate at the same point in the module body as an attribute write,
// so earlier assignments are visible and later ones cannot leak back.
pub(super) fn evaluate(module: &str, e: &Env, value: &Term) -> Expanded<Declaration> {
    if let Some(keys) = imports::keyword_list(value) {
        return Ok(Declaration::Keys(keys));
    }
    let evaluated = crate::attributes::run(module, e, value).map_err(|reason| {
        crate::Stop::Unsupported(format!("cannot evaluate defoverridable: {reason:?}"))
    })?;
    let Some(value) = evaluated.to_term() else {
        return unsupported("defoverridable with an unescapable value");
    };
    declarations(&value, e)
}

fn declarations(value: &Term, e: &Env) -> Expanded<Declaration> {
    if let Some(keys) = imports::keyword_list(value) {
        Ok(Declaration::Keys(keys))
    } else if let Some(name) = meta::atom(value)
        && let Some(keys) = contract(name, e)
    {
        Ok(Declaration::Behaviour(name.to_owned(), keys))
    } else {
        unsupported("defoverridable with a behaviour or computed keys")
    }
}

// Keep every version number, but materialize a private implementation
// only on its first use. A later macro in this module may call it before
// the module is finished, just like any other local definition.
#[derive(Debug)]
struct Previous {
    version: usize,
    kind: String,
    original: Option<Definition>,
    server_callback: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Overrides {
    entries: std::collections::BTreeMap<Key, Previous>,
    order: Vec<Key>,
}

fn outside_module<T>(at: &Term) -> Expanded<T> {
    file_error(
        at,
        worded(
            "invalid_expr_in_scope",
            "cannot invoke super outside module".to_owned(),
        ),
    )
}

pub(crate) fn target(at: &Term, arity: usize, e: &Env) -> Expanded<(&'static str, String)> {
    let Some(module) = &e.module else {
        return outside_module(at);
    };
    let Some(key) = &e.function else {
        return file_error(
            at,
            worded(
                "invalid_expr_in_scope",
                "cannot invoke super outside function".to_owned(),
            ),
        );
    };
    // A script's synthesized function has no source-level module scope.
    if key.0 == "__exnative_script__"
        && key.1 == 0
        && *module == crate::scripts::wrapper_name(&e.file)
    {
        return outside_module(at);
    }
    if arity != key.1 {
        return file_error(
            at,
            worded(
                "wrong_number_of_args_for_super",
                "super must be called with the same number of arguments as the current definition"
                    .to_owned(),
            ),
        );
    }
    let mut overrides = e.overrides.borrow_mut();
    let Some(previous) = overrides.entries.get_mut(key) else {
        let names = overrides
            .order
            .iter()
            .map(|(name, arity)| format!("{name}/{arity}"))
            .collect::<Vec<_>>()
            .join(", ");
        let module = quoted::inspect_atom(module).unwrap_or_else(|| module.clone());
        return file_error(
            at,
            worded(
                "no_super",
                format!(
                    "no super defined for {}/{arity} in module {module}. Overridable functions available are: {names}",
                    key.0
                ),
            ),
        );
    };
    let kind = match previous.kind.as_str() {
        "def" | "defp" => "defp",
        "defmacro" | "defmacrop" => "defmacrop",
        _ => return unsupported("super for an unknown definition kind"),
    };
    if previous.server_callback {
        crate::warnings::file_warn(
            at,
            e,
            crate::warnings::Reason::SuperInGenServer,
            format!(
                "calling super for GenServer callback {}/{arity} is deprecated",
                key.0
            ),
        );
    }
    let name = format!("{} (overridable {})", key.0, previous.version);
    if let Some(mut def) = previous.original.take() {
        def.kind = kind.to_owned();
        def.meta = meta::prepend(&def.meta, "from_super", Term::atom("true"));
        let mut stored = e.defined.borrow_mut();
        if stored.contains_key(&(name.clone(), arity)) {
            return unsupported("a definition colliding with a private super implementation");
        }
        stored.insert((name.clone(), arity), def);
    }
    Ok((kind, name))
}

pub(crate) fn call(
    at: &Term,
    args: &[Term],
    s: crate::state::ExState,
    e: Env,
) -> Expanded<crate::expand::Out> {
    crate::scope::assert_no_match_or_guard_scope(at, "super", &s, &e)?;
    let (kind, name) = target(at, args.len(), &e)?;
    let (args, s, e) = crate::expand::expand_args(args, s, e)?;
    let target = Term::tuple(vec![Term::atom(kind), Term::atom(&name)]);
    let at = meta::prepend(at, "super", target);
    Ok((Term::call(Term::atom("super"), at, Term::list(args)), s, e))
}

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
            let version = if let Some(previous) = self.entries.get(&key) {
                check_kind(module, &key, &previous.kind, &current)?;
                previous.version + 1
            } else {
                self.order.push(key.clone());
                1
            };
            let server_callback = meta::get(&current.meta, "context").and_then(meta::atom)
                == Some("Elixir.GenServer")
                && matches!(
                    (key.0.as_str(), key.1),
                    ("handle_call" | "code_change", 3)
                        | ("handle_cast" | "handle_info" | "terminate", 2)
                );
            self.entries.insert(
                key,
                Previous {
                    version,
                    server_callback,
                    kind: current.kind.clone(),
                    original: Some(current),
                },
            );
        }
        Ok(())
    }

    pub(super) fn restore(&mut self, module: &str, definitions: &mut Definitions) -> Expanded<()> {
        let mut stored = definitions.stored.borrow_mut();
        for (key, previous) in &mut self.entries {
            if let Some(current) = stored.get(key) {
                check_kind(module, key, &previous.kind, current)?;
            } else if let Some(mut original) = previous.original.take() {
                original.meta = meta::prepend(&original.meta, "from_super", Term::atom("false"));
                stored.insert(key.clone(), original);
            }
        }
        Ok(())
    }
}

fn check_kind(
    module: &str,
    (name, arity): &Key,
    previous: &str,
    current: &Definition,
) -> Expanded<()> {
    let describe = |d: &str| match d {
        "def" | "defp" => "function (def, defp)",
        _ => "macro (defmacro, defmacrop)",
    };
    let (before, after) = (describe(previous), describe(&current.kind));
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
    fn an_earlier_source_behaviour_shadows_the_otp_name() {
        let source = r#"
          defmodule GenServer do
            @callback adjust(integer()) :: integer()
          end
          defmodule LocalCallback do
            @behaviour GenServer
            @keys GenServer.behaviour_info(:callbacks)
            def adjust(n), do: n
            defoverridable @keys
            def adjust(n), do: super(n + 1)
            defoverridable GenServer
            def adjust(n), do: super(n * 2)
          end
        "#;
        let options = Options {
            columns: true,
            token_metadata: true,
        };
        let form = string_to_quoted(source, "shadow.ex", options).unwrap();
        let crate::Expansion::Modules { modules, .. } =
            crate::definitions::expand_file(&form, "shadow.ex").unwrap()
        else {
            panic!("source declaration was rejected")
        };
        let mut program = exnative_eval::Program::new();
        for module in modules {
            program
                .load(&module.name, &module.payload.unwrap())
                .unwrap();
        }
        let answer = program
            .call(
                "Elixir.LocalCallback",
                "adjust",
                vec![exnative_eval::Value::Int(20)],
                false,
            )
            .unwrap();
        assert!(matches!(answer, exnative_eval::Value::Int(41)));
    }

    #[test]
    fn a_computed_invalid_declaration_stops_expansion() {
        let env = Env::new("declare.ex");
        let invalid = Term::list(vec![Term::tuple(vec![
            Term::atom("run"),
            Term::atom("many"),
        ])]);
        assert!(matches!(
            evaluate("Elixir.Bad", &env, &invalid),
            Err(crate::Stop::Unsupported(_))
        ));
    }

    #[test]
    fn a_computed_declaration_cannot_silently_keep_the_original_clauses() {
        for value in ["Server", "keys", "[run: count()]"] {
            let source = format!(
                "defmodule Invalid do\n def run(x), do: x\n defoverridable {value}\n def run(n), do: super(n)\nend"
            );
            let options = Options {
                columns: true,
                token_metadata: true,
            };
            let form = string_to_quoted(&source, "declare.ex", options).expect("parses");
            match crate::definitions::expand_file(&form, "declare.ex").expect("expanded") {
                crate::Expansion::Modules { modules, .. } => {
                    assert_eq!(value, "Server");
                    assert_eq!(modules.len(), 1);
                    assert_eq!(
                        modules[0].payload.as_ref().unwrap_err(),
                        &crate::Stop::Unsupported(
                            "defoverridable with a behaviour or computed keys".into()
                        )
                    );
                }
                crate::Expansion::Rejected(rejection) => {
                    let (reason, column) = match value {
                        "keys" => ("undefined_var", 17),
                        "[run: count()]" => ("undefined_function", 23),
                        _ => panic!("unexpected rejection {rejection:?}"),
                    };
                    let error = &rejection.errors[0];
                    assert_eq!(error.reason, reason);
                    assert_eq!((error.line, error.column), (3, Some(column)));
                }
            }
        }
    }
}
