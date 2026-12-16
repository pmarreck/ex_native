//! `@enforce_keys`, the keys a struct must be built with, ExNative's own,
//! written from Elixir's documentation and from the definitions and
//! payload Elixir's compiler records for a struct that enforces keys.
//!
//! The attribute holds a list of keys, or one key alone. `defstruct` reads
//! it, which uses it, so it does not warn as unused, and marks each key
//! required in the payload's `struct`. The struct's `__struct__/1` then
//! takes each given key off the required ones as it puts its pair, and
//! raises an `ArgumentError` naming the keys left. A key that is not an
//! atom, is not a field, or is given twice makes `defstruct` raise as the
//! module's body runs, which stops the expander.

use exnative_syntax::term::Term;

use crate::defstruct::Field;
use crate::meta::{self, list};
use crate::state::Env;
use crate::{Expanded, unsupported};

/// The keys `@enforce_keys` requires of a struct of `fields`, in the order
/// given, each marked required in `fields`: none when it is unset.
pub(crate) fn require(e: &Env, fields: &mut [Field]) -> Expanded<Vec<String>> {
    let Some(value) = e.attributes.borrow_mut().read("enforce_keys") else {
        return Ok(Vec::new());
    };
    let items = match list(&value) {
        Some(items) => items.to_vec(),
        None => vec![value.clone()],
    };
    let mut keys: Vec<String> = Vec::with_capacity(items.len());
    for item in items {
        let Term::Atom(key) = item else {
            return unsupported("a key given to @enforce_keys that is not an atom, which raises");
        };
        if keys.contains(&key) || !fields.iter().any(|(field, ..)| *field == key) {
            return unsupported("@enforce_keys keys defstruct does not define, which raises");
        }
        keys.push(key);
    }
    for (field, required, _) in fields.iter_mut() {
        *required = keys.contains(field);
    }
    Ok(keys)
}

/// `[generated: true, line: 0]`, the metadata of most of the body.
fn generated() -> Term {
    Term::keywords(vec![
        ("generated", Term::atom("true")),
        ("line", Term::int(0)),
    ])
}

/// A variable of `Kernel.Utils`'s context at line 0.
fn var(name: &str, version: i64) -> Term {
    Term::call(
        Term::atom(name),
        meta::prepend(&generated(), "version", Term::int(version)),
        Term::atom("Elixir.Kernel.Utils"),
    )
}

/// `module.function(args)` with `meta` on the dot and the call.
fn remote(meta: &Term, module: &str, function: &str, args: Vec<Term>) -> Term {
    let dot = Term::call(
        Term::atom("."),
        meta.clone(),
        Term::list(vec![Term::atom(module), Term::atom(function)]),
    );
    Term::call(dot, meta.clone(), Term::list(args))
}

/// `left :: binary`, a segment of the error's message.
fn segment(meta: Term, value: Term, binary_meta: Term) -> Term {
    let binary = Term::call(Term::atom("binary"), binary_meta, Term::atom("nil"));
    Term::call(Term::atom("::"), meta, Term::list(vec![value, binary]))
}

/// A literal segment, whose type is inferred.
fn literal(text: &str, at_line: bool) -> Term {
    let meta = if at_line {
        generated()
    } else {
        Term::keywords(vec![("generated", Term::atom("true"))])
    };
    segment(
        meta::prepend(&meta, "inferred_bitstring_spec", Term::atom("true")),
        Term::binary(text),
        meta,
    )
}

/// An interpolated segment: `inspect(value)`, imported from Kernel.
fn inspected(value: Term) -> Term {
    let imports = Term::list(vec![
        Term::tuple(vec![Term::int(1), Term::atom("Elixir.Kernel")]),
        Term::tuple(vec![Term::int(2), Term::atom("Elixir.Kernel")]),
    ]);
    let meta = Term::keywords(vec![
        ("generated", Term::atom("true")),
        ("line", Term::int(0)),
        ("context", Term::atom("Elixir.Kernel.Utils")),
        ("imports", imports),
    ]);
    let call = remote(&meta, "Elixir.Kernel", "inspect", vec![value]);
    segment(generated(), call, Term::list(vec![]))
}

/// `__struct__/1`'s body for a struct of `module` whose `defaults` are
/// escaped and whose `keys` are required: the pairs put as without them,
/// each key given taken off the required ones, then the struct if none
/// is left, else an `ArgumentError` naming those left.
pub(crate) fn checked_body(module: &str, defaults: Term, keys: &[String]) -> Term {
    let g = generated;
    let pair = Term::tuple(vec![var("key", 1), var("val", 2)]);
    let update = Term::call(
        Term::atom("|"),
        g(),
        Term::list(vec![var("map", 3), Term::list(vec![pair.clone()])]),
    );
    let updated = Term::call(Term::atom("%{}"), g(), Term::list(vec![update]));
    let left = remote(
        &g(),
        "Elixir.List",
        "delete",
        vec![var("keys", 4), var("key", 1)],
    );
    let clause = Term::call(
        Term::atom("->"),
        g(),
        Term::list(vec![
            Term::list(vec![pair, Term::tuple(vec![var("map", 3), var("keys", 4)])]),
            Term::tuple(vec![updated, left]),
        ]),
    );
    let fun = Term::call(
        Term::atom("fn"),
        meta::prepend(&g(), "version", Term::int(5)),
        Term::list(vec![clause]),
    );
    let required = Term::list(keys.iter().map(|key| Term::atom(key)).collect());
    let reduce = remote(
        &g(),
        "Elixir.Enum",
        "reduce",
        vec![var("kv", 0), Term::tuple(vec![defaults, required]), fun],
    );
    let bind = Term::call(
        Term::atom("="),
        g(),
        Term::list(vec![
            Term::tuple(vec![var("map", 6), var("keys", 7)]),
            reduce,
        ]),
    );
    let message = Term::call(
        Term::atom("<<>>"),
        Term::keywords(vec![
            ("alignment", Term::int(0)),
            ("generated", Term::atom("true")),
        ]),
        Term::list(vec![
            literal(
                "the following keys must also be given when building ",
                false,
            ),
            literal("struct ", true),
            inspected(Term::atom(module)),
            literal(": ", true),
            inspected(var("keys", 7)),
        ]),
    );
    let bare = Term::keywords(vec![("generated", Term::atom("true"))]);
    let exception = remote(&bare, "Elixir.ArgumentError", "exception", vec![message]);
    let raise = remote(&bare, "erlang", "error", vec![exception]);
    let arrow = |pattern: Term, body: Term| {
        Term::call(
            Term::atom("->"),
            g(),
            Term::list(vec![Term::list(vec![pattern]), body]),
        )
    };
    let clauses = Term::list(vec![
        arrow(Term::list(vec![]), var("map", 6)),
        arrow(var("_", 8), raise),
    ]);
    let check = Term::call(
        Term::atom("case"),
        meta::prepend(&g(), "version", Term::int(9)),
        Term::list(vec![var("keys", 7), Term::keywords(vec![("do", clauses)])]),
    );
    Term::call(Term::atom("__block__"), g(), Term::list(vec![bind, check]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<Field> {
        ["a", "b"]
            .iter()
            .map(|name| ((*name).to_owned(), false, Term::atom("nil")))
            .collect()
    }

    fn env_with(value: Option<Term>) -> Env {
        let e = Env::new("nofile");
        if let Some(value) = value {
            e.attributes.borrow_mut().put("enforce_keys", value, 1);
        }
        e
    }

    #[test]
    fn a_list_or_one_key_is_required_in_the_order_given() {
        let mut f = fields();
        let keys = require(&env_with(None), &mut f).unwrap();
        assert!(keys.is_empty() && f.iter().all(|(_, required, _)| !required));
        let given = Term::list(vec![Term::atom("b"), Term::atom("a")]);
        let keys = require(&env_with(Some(given)), &mut f).unwrap();
        assert_eq!(keys, ["b", "a"]);
        assert!(f.iter().all(|(_, required, _)| *required));
        let mut f = fields();
        let keys = require(&env_with(Some(Term::atom("b"))), &mut f).unwrap();
        assert_eq!(keys, ["b"]);
        assert_eq!(
            f.iter()
                .map(|(_, required, _)| *required)
                .collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn keys_not_atoms_not_fields_or_given_twice_stop() {
        for value in [
            Term::list(vec![Term::binary("a")]),
            Term::list(vec![Term::atom("c")]),
            Term::list(vec![Term::atom("a"), Term::atom("a")]),
            Term::atom("nil"),
        ] {
            assert!(require(&env_with(Some(value)), &mut fields()).is_err());
        }
    }

    #[test]
    fn the_body_checks_the_keys_left_after_the_pairs() {
        let body = checked_body("Elixir.S", Term::atom("defaults"), &["a".to_owned()]);
        let text = exnative_syntax::diff::elixir_like(&body);
        for part in ["List", "delete", "ArgumentError", "inspect", "case"] {
            assert!(text.contains(part), "{part} in {text}");
        }
    }
}
