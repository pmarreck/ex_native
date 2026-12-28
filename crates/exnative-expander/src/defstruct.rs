//! `defstruct/1`, ExNative's own, written from Elixir's documentation and
//! the definitions and payload Elixir's compiler records for a struct.
//!
//! The fields expand with the module's body and run through the evaluator
//! as the body runs, as an attribute's value does: a list of field names,
//! whose default is `nil`, and `{name, default}` pairs. The module then
//! defines `__struct__/0`, the struct of the defaults, and `__struct__/1`,
//! which puts each given pair in it, both in Kernel's context at the
//! call's line, and its payload's `struct` lists each field, its default
//! and whether it is required, in the order given. Keys `@enforce_keys`
//! names are required, and `__struct__/1` checks them
//! (`enforce_keys.rs`). A struct built later in the module, or in a
//! module the file defines after it, takes its defaults and required keys
//! from there (`structs.rs`).
//!
//! Fields Elixir rejects stop the expander.

use exnative_eval::Stop;
use exnative_syntax::term::Term;

use crate::attributes;
use crate::derived_inspect;
use crate::enforce_keys;
use crate::functions::{Definition, Definitions};
use crate::meta::{self, list};
use crate::state::Env;
use crate::{Expanded, unsupported};

/// A field of a struct the file defines: its name, whether it is
/// required, and its default, the value itself.
pub(crate) type Field = (String, bool, Term);

#[derive(Clone, Copy)]
pub(crate) struct Site {
    pub line: i64,
    pub generated: bool,
}

impl Site {
    pub fn metadata(self, tail: Vec<(&str, Term)>) -> Term {
        let mut fields = vec![("line", Term::int(self.line))];
        if self.generated {
            fields.push(("generated", Term::atom("true")));
        }
        fields.extend(tail);
        Term::keywords(fields)
    }
}

/// `defstruct fields` as the module's body runs it, `fields` expanded.
pub(crate) fn define(
    module: &str,
    fields: &Term,
    site: Site,
    e: &Env,
    definitions: &mut Definitions,
) -> Expanded<()> {
    if e.struct_fields.borrow().is_some() {
        return unsupported("a second defstruct in a module");
    }
    let value = match attributes::run(module, e, fields) {
        Ok(value) => value,
        Err(Stop::Unsupported(why)) => {
            return unsupported(format!(
                "a struct's fields the evaluator does not run: {why}"
            ));
        }
        Err(Stop::Raised { .. }) => {
            return unsupported("a struct whose fields raise, which fails the module");
        }
    };
    let Some(value) = value.to_term() else {
        return unsupported("a struct field whose default holds a function");
    };
    let mut fields = parse(&value)?;
    let required = enforce_keys::require(e, &mut fields)?;
    if fields.len() >= 32 && matches!(e.library.host, crate::library::HostModules::Elixir(_)) {
        // A map of more than 32 keys is in its hash's order on BEAM.
        return unsupported("a struct of more than 31 fields");
    }
    for arity in [0, 1] {
        if definitions
            .stored
            .borrow()
            .contains_key(&("__struct__".to_owned(), arity))
        {
            return unsupported("a struct whose module defines __struct__ itself");
        }
    }
    let def_meta = site.metadata(vec![("context", Term::atom("Elixir.Kernel"))]);
    let defaults = escaped(module, &fields, e)?;
    let clause = |args: Vec<Term>, body: Term| {
        Term::tuple(vec![
            def_meta.clone(),
            Term::list(args),
            Term::list(vec![]),
            body,
        ])
    };
    let definition = |clause: Term| Definition::generated("def", def_meta.clone(), vec![clause]);
    // Stored apart from the definition stored last, whose clauses may go
    // on after `defstruct` without a warning.
    let name = || "__struct__".to_owned();
    let mut defined = definitions.stored.borrow_mut();
    defined.insert((name(), 0), definition(clause(vec![], defaults.clone())));
    let kv = Term::call(
        Term::atom("kv"),
        Term::keywords(vec![("version", Term::int(0))]),
        Term::atom("Elixir.Kernel.Utils"),
    );
    let body = if required.is_empty() {
        put_each(defaults)
    } else {
        enforce_keys::checked_body(module, defaults, &required)
    };
    defined.insert((name(), 1), definition(clause(vec![kv], body)));
    *e.derived_inspect.borrow_mut() = derived_inspect::read(e, &fields)?;
    *e.struct_fields.borrow_mut() = Some(fields);
    Ok(())
}

/// The fields of the value `defstruct` was given: a name alone, whose
/// default is `nil`, or a name and its default, each name once.
fn parse(value: &Term) -> Expanded<Vec<Field>> {
    let Some(items) = list(value) else {
        return unsupported("struct fields that are not a list");
    };
    let mut fields: Vec<Field> = Vec::with_capacity(items.len());
    for item in items {
        let (name, default) = match item {
            Term::Atom(name) => (name.clone(), Term::atom("nil")),
            Term::Tuple(pair) if pair.len() == 2 => match &pair[0] {
                Term::Atom(name) => (name.clone(), pair[1].clone()),
                _ => return unsupported("a struct field whose name is not an atom"),
            },
            _ => return unsupported("a struct field that is neither a name nor a pair"),
        };
        if name == "__struct__" || fields.iter().any(|(field, ..)| *field == name) {
            return unsupported("a struct field Elixir rejects");
        }
        fields.push((name, false, default));
    }
    Ok(fields)
}

/// The struct of the defaults, escaped: `__struct__` and each field in a
/// map's order, which is the order of the keys for fewer than 33 keys.
fn escaped(module: &str, fields: &[Field], e: &Env) -> Expanded<Term> {
    let mut pairs = vec![("__struct__".to_owned(), Term::atom(module))];
    for (name, _, default) in fields {
        pairs.push((name.clone(), attributes::quote_in(default, e)?));
    }
    pairs.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let pairs = pairs
        .into_iter()
        .map(|(name, value)| Term::tuple(vec![Term::atom(&name), value]))
        .collect();
    Ok(Term::call(
        Term::atom("%{}"),
        Term::list(vec![]),
        Term::list(pairs),
    ))
}

/// `__struct__/1`'s body: `Enum.reduce(kv, defaults, fn {key, val}, map
/// -> %{map | key => val} end)`, generated at line 0 in
/// `Kernel.Utils`'s context.
fn put_each(defaults: Term) -> Term {
    let generated = || {
        Term::keywords(vec![
            ("generated", Term::atom("true")),
            ("line", Term::int(0)),
        ])
    };
    let var = |name: &str, version: i64| {
        Term::call(
            Term::atom(name),
            meta::prepend(&generated(), "version", Term::int(version)),
            Term::atom("Elixir.Kernel.Utils"),
        )
    };
    let pair = Term::tuple(vec![var("key", 1), var("val", 2)]);
    let update = Term::call(
        Term::atom("|"),
        generated(),
        Term::list(vec![var("map", 3), Term::list(vec![pair.clone()])]),
    );
    let updated = Term::call(Term::atom("%{}"), generated(), Term::list(vec![update]));
    let clause = Term::call(
        Term::atom("->"),
        generated(),
        Term::list(vec![Term::list(vec![pair, var("map", 3)]), updated]),
    );
    let fun = Term::call(
        Term::atom("fn"),
        meta::prepend(&generated(), "version", Term::int(4)),
        Term::list(vec![clause]),
    );
    let reduce = Term::call(
        Term::atom("."),
        generated(),
        Term::list(vec![Term::atom("Elixir.Enum"), Term::atom("reduce")]),
    );
    Term::call(
        reduce,
        generated(),
        Term::list(vec![var("kv", 0), defaults, fun]),
    )
}

/// The payload's `struct`: each field as `%{default:, field:, required:}`,
/// in the order given, or `nil` for a module without a struct.
pub(crate) fn info(e: &Env) -> Term {
    match e.struct_fields.borrow().as_ref() {
        None => Term::atom("nil"),
        Some(fields) => Term::list(
            fields
                .iter()
                .map(|(name, required, default)| {
                    Term::Map(vec![
                        (Term::atom("default"), default.clone()),
                        (Term::atom("field"), Term::atom(name)),
                        (Term::atom("required"), Term::atom(bool_name(*required))),
                    ])
                })
                .collect(),
        ),
    }
}

fn bool_name(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

/// The fields of a struct the file defines: the module being defined,
/// once its `defstruct` ran, or one the file defined before, from its
/// payload's `struct`. `None` for any other module.
pub(crate) fn fields(module: &str, e: &Env) -> Option<Vec<Field>> {
    if e.module.as_deref() == Some(module) {
        return e.struct_fields.borrow().clone();
    }
    if let Some(fields) = e.enclosing_structs.get(module) {
        return Some(fields.clone());
    }
    let payload = e.compiled.get(module)?;
    payload_fields(payload)
}

/// The declared order, requirements and defaults from a compiled payload.
pub fn payload_fields(payload: &Term) -> Option<Vec<(String, bool, Term)>> {
    let Term::Tuple(parts) = payload else {
        return None;
    };
    let Some(Term::Map(info)) = parts.get(1) else {
        return None;
    };
    let (_, structs) = info.iter().find(|(key, _)| *key == Term::atom("struct"))?;
    list(structs)?
        .iter()
        .map(|field| {
            let Term::Map(entries) = field else {
                return None;
            };
            let get = |key: &str| {
                entries
                    .iter()
                    .find(|(name, _)| *name == Term::atom(key))
                    .map(|(_, value)| value)
            };
            let Some(Term::Atom(name)) = get("field") else {
                return None;
            };
            let required = *get("required")? == Term::atom("true");
            Some((name.clone(), required, get("default")?.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_names_or_pairs_given_once() {
        let pair = |name: &str, value: Term| Term::tuple(vec![Term::atom(name), value]);
        let fields =
            parse(&Term::list(vec![Term::atom("b"), pair("a", Term::int(1))])).expect("parses");
        assert_eq!(
            fields,
            vec![
                ("b".to_owned(), false, Term::atom("nil")),
                ("a".to_owned(), false, Term::int(1)),
            ]
        );
        for wrong in [
            Term::list(vec![Term::atom("a"), Term::atom("a")]),
            Term::list(vec![Term::atom("__struct__")]),
            Term::list(vec![pair("a", Term::int(1)), Term::int(2)]),
            Term::atom("a"),
        ] {
            assert!(parse(&wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_defaults_escape_in_the_order_of_the_keys() {
        let fields = vec![
            ("b".to_owned(), false, Term::atom("nil")),
            ("a".to_owned(), false, Term::list(vec![Term::int(1)])),
        ];
        let Ok(Term::Tuple(map)) = escaped("Elixir.S", &fields, &Env::new("test.ex")) else {
            panic!("not a node");
        };
        let keys: Vec<Term> = list(&map[2])
            .expect("pairs")
            .iter()
            .map(|pair| match pair {
                Term::Tuple(pair) => pair[0].clone(),
                other => panic!("not a pair: {other:?}"),
            })
            .collect();
        assert_eq!(
            keys,
            vec![Term::atom("__struct__"), Term::atom("a"), Term::atom("b")]
        );
    }
}
