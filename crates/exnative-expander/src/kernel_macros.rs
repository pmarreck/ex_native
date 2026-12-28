//! ExNative's own versions of the Kernel macros the expander handles
//! itself: `defmodule/2`, `def/1`, `def/2`, `defp/1` and `defp/2`; `@/1`
//! is in at_macro.rs.
//!
//! Kernel's macros are not adapted from Elixir's code (decision 0013, The
//! expander). These are written from the macros' documentation and from
//! what pinned Elixir does with them, as the expander's oracle records it:
//! a module to compile and the clauses to store in it. The adapted
//! `definitions.rs` and `functions.rs` take it from there.
//!
//! The documented contract they follow:
//! - `defmodule(alias, do: body)` defines the module the alias names, with
//!   the body's contents.
//! - `def(head, body)` defines a public function and `defp(head, body)` a
//!   private one; with no body, the call is a function head, which declares
//!   the function without a clause to run.
//! - `defmacro` and `defmacrop` define a public and a private macro the
//!   same way, whose arguments are the quoted code of a call's arguments
//!   and whose result is code expanded in the caller's place.
//! - Outside `quote`, `unquote/1` in a definition is an unquote fragment:
//!   the module body computes the definition's name, arguments or body
//!   when it runs. A name unquoted from an atom, as
//!   `def unquote(:in)(value, queue)` gives a name the parser would not
//!   take. Other fragments run when the module stores the definition
//!   (definitions/fragments.rs). Splicing remains unsupported.

use std::borrow::Cow;

use exnative_syntax::term::Term;

use crate::functions::describe;
use crate::lexical;
use crate::meta::{self, atom, list, triple};
use crate::state::Env;
use crate::{Expanded, unsupported};

/// The metadata of a module that `defmodule` defines as Kernel's macro,
/// off Elixir's fast path: the alias's, which holds the line and column the
/// module's debug info gives it. The call is a dispatch of the macro
/// through the import that gives it, which the lexical tracker records.
pub(crate) fn defmodule(alias: &Term, top: &Env) -> Term {
    lexical::kernel_macro("defmodule", 2, top);
    match triple(alias) {
        Some((_, alias_meta, _)) => alias_meta.clone(),
        None => Term::list(vec![]),
    }
}

/// Whether a module body form named `name` is a `def` or a `defp`.
pub(crate) fn defines_function(name: &str) -> bool {
    kind(name).is_some()
}

/// The kind a function keeps once stored, which is the name of the macro
/// that defined it.
fn kind(name: &str) -> Option<&'static str> {
    match name {
        "def" => Some("def"),
        "defp" => Some("defp"),
        "defmacro" => Some("defmacro"),
        "defmacrop" => Some("defmacrop"),
        _ => None,
    }
}

/// A `def` or `defp` call of a module body, as the body expands, before
/// any of its clauses is stored: a dispatch of Kernel's macro, recorded
/// against the import that gives it, which numbers the environment it
/// captures in the module's counter. The clauses are stored afterwards, in
/// source order, from the environments returned here.
pub(crate) fn capture_definition(name: &str, args: &Term, e: &Env) -> Env {
    capture_at(name, args, e, false)
}

pub(crate) fn capture_at(name: &str, args: &Term, e: &Env, qualified: bool) -> Env {
    if qualified {
        e.tracker
            .borrow_mut()
            .remote_dispatch("Elixir.Kernel", lexical::Mode::Compile);
    } else {
        lexical::kernel_macro(name, list(args).map_or(0, <[Term]>::len), e);
    }
    e.counter.set(e.counter.get() + 1);
    let mut captured = e.clone();
    captured.definition_has_unquote = has_fragment(args);
    captured
}

/// The result of evaluating a definition, including all default arguments.
pub(crate) fn defined_function(form: &Term) -> Option<(&str, usize)> {
    let (_, _, arguments) = triple(form)?;
    let (head, _) = crate::clauses::extract_guards(list(arguments)?.first()?);
    let (name, _, args) = triple(head)?;
    let name = match name {
        Term::Atom(name) => name,
        other => {
            let (tag, _, inner) = triple(other)?;
            let [Term::Atom(name)] = list(inner)? else {
                return None;
            };
            if atom(tag) != Some("unquote") {
                return None;
            }
            name
        }
    };
    let arity = if atom(args).is_some() {
        0
    } else {
        list(args)?.len()
    };
    Some((name, arity))
}

/// The clause that a `def` or `defp` call asks its module to store.
pub(crate) struct FunctionClause<'a> {
    /// `def` or `defp`.
    pub(crate) kind: &'static str,
    /// The function's name and arguments, with any guard.
    pub(crate) head: Cow<'a, Term>,
    /// The keyword list after the head, or nothing for a function head.
    pub(crate) body: Option<&'a Term>,
    /// The environment the call captured, at the call's line.
    pub(crate) env: Env,
}

/// The clause that `form`, a `def` or `defp` of a module body, defines,
/// with the environment [`capture_definition`] gave it.
pub(crate) fn function_clause<'a>(form: &'a Term, captured: &Env) -> Expanded<FunctionClause<'a>> {
    let not_a_definition = || unsupported(format!("a module body form {}", describe(form)));
    let Some((Term::Atom(name), call_meta, args)) = triple(form) else {
        return not_a_definition();
    };
    let Some(kind) = kind(name) else {
        return not_a_definition();
    };
    let (head, body) = match list(args) {
        Some([head]) => (head, None),
        Some([head, body]) => (head, Some(body)),
        _ => return not_a_definition(),
    };
    let head = match unquoted_name(head) {
        Some(named) => Cow::Owned(named),
        None => Cow::Borrowed(head),
    };
    if head_has_fragment(&head) || body.is_some_and(has_fragment) {
        return unsupported("unquote in a definition");
    }
    let mut env = captured.clone();
    env.line = meta::line(call_meta);
    Ok(FunctionClause {
        kind,
        head,
        body,
        env,
    })
}

// The module body has already evaluated definition templates. A stored
// function named unquote/1 is now a declaration. Its arguments and guard
// can still contain unresolved fragments, just like any other function.
fn head_has_fragment(head: &Term) -> bool {
    match triple(head) {
        Some((name, _, args))
            if atom(name) == Some("when")
                && let Some([call, guard]) = list(args) =>
        {
            head_has_fragment(call) || has_fragment(guard)
        }
        Some((Term::Atom(_), _, args)) => has_fragment(args),
        _ => has_fragment(head),
    }
}

/// A head named `unquote(name)` of an atom, before any guard, as that
/// atom's call: the head the definition is stored under.
fn unquoted_name(head: &Term) -> Option<Term> {
    let (name, meta, args) = triple(head)?;
    if atom(name) == Some("when") {
        let [call, guard] = list(args)? else {
            return None;
        };
        let call = unquoted_name(call)?;
        return Some(Term::call(
            Term::atom("when"),
            meta.clone(),
            Term::list(vec![call, guard.clone()]),
        ));
    }
    let (unquote, _, inner) = triple(name)?;
    if atom(unquote) != Some("unquote") {
        return None;
    }
    let [Term::Atom(function)] = list(inner)? else {
        return None;
    };
    Some(Term::call(Term::atom(function), meta.clone(), args.clone()))
}

/// Whether `term` holds an unquote fragment: a call of `unquote` or
/// `unquote_splicing`, or a dotted `unquote` call, outside any `quote`.
/// Within a quote's code they build the quoted form instead; the options
/// of a quote with two arguments are not within it.
pub(crate) fn has_fragment(term: &Term) -> bool {
    if let Some((head, _, rest)) = triple(term)
        && let Some(args) = list(rest)
    {
        match (head, args) {
            (Term::Atom(name), [_]) if name == "quote" => return false,
            (Term::Atom(name), [opts, _]) if name == "quote" => return has_fragment(opts),
            (Term::Atom(name), [_]) if name == "unquote" || name == "unquote_splicing" => {
                return true;
            }
            _ => {}
        }
        if let Some((Term::Atom(dot), _, dot_args)) = triple(head)
            && dot == "."
            && matches!(list(dot_args), Some([_, Term::Atom(right)]) if right == "unquote")
            && args.len() == 1
        {
            return true;
        }
    }
    match term {
        Term::Tuple(items) => items.iter().any(has_fragment),
        Term::List { items, tail } => {
            items.iter().any(has_fragment) || tail.as_deref().is_some_and(has_fragment)
        }
        _ => false,
    }
}

/// Expand a capture `&name/arity` of a pure Kernel macro (such as
/// `&to_string/1`, `&is_nil/1`, or `&!/1`) into an anonymous function
/// `fn x0, ... -> name(x0, ...) end` so the ordinary macro expander runs.
pub(crate) fn capture_macro(name: &str, arity: usize, meta: &Term) -> Option<Term> {
    if !matches!(
        (name, arity),
        ("to_string", 1)
            | ("to_charlist", 1)
            | ("to_char_list", 1)
            | ("is_nil", 1)
            | ("!", 1)
            | ("<>", 2)
            | ("&&", 2)
            | ("||", 2)
            | ("and", 2)
            | ("or", 2)
            | ("in", 2)
            | ("is_struct", 1 | 2)
            | ("is_exception", 1 | 2)
    ) {
        return None;
    }
    let params: Vec<Term> = (0..arity)
        .map(|i| {
            Term::call(
                Term::atom(&format!("x{i}")),
                meta.clone(),
                Term::atom("nil"),
            )
        })
        .collect();
    let body = Term::call(Term::atom(name), meta.clone(), Term::list(params.clone()));
    let arrow = Term::call(
        Term::atom("->"),
        meta.clone(),
        Term::list(vec![Term::list(params), body]),
    );
    Some(Term::call(
        Term::atom("fn"),
        meta.clone(),
        Term::list(vec![arrow]),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Stop;

    fn call(name: &str, line: i64, args: Vec<Term>) -> Term {
        let meta = Term::keywords(vec![("line", Term::int(line))]);
        Term::call(Term::atom(name), meta, Term::list(args))
    }

    fn var(name: &str) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), Term::atom("nil"))
    }

    fn do_body(body: Term) -> Term {
        Term::keywords(vec![("do", body)])
    }

    fn env() -> Env {
        let mut e = Env::new("x.ex");
        e.module = Some("Elixir.M".to_owned());
        e
    }

    fn declined(result: Expanded<FunctionClause<'_>>) -> String {
        match result {
            Err(Stop::Unsupported(reason)) => reason,
            Err(_) => panic!("stopped for another reason"),
            Ok(_) => panic!("accepted"),
        }
    }

    #[test]
    fn a_clause_keeps_its_kind_head_and_body_at_its_line() {
        let head = call("f", 3, vec![var("x")]);
        let body = do_body(var("x"));
        for name in ["def", "defp"] {
            let form = call(name, 3, vec![head.clone(), body.clone()]);
            let clause = function_clause(&form, &env()).ok().unwrap();
            assert_eq!(clause.kind, name);
            assert_eq!(*clause.head, head);
            assert_eq!(clause.body, Some(&body));
            assert_eq!(clause.env.line, 3);
        }
    }

    #[test]
    fn a_function_head_has_no_body() {
        let form = call("def", 7, vec![call("f", 7, vec![var("x")])]);
        let clause = function_clause(&form, &env()).ok().unwrap();
        assert!(clause.body.is_none());
        assert_eq!(clause.env.line, 7);
    }

    #[test]
    fn other_arities_and_names_are_not_definitions() {
        let none = call("def", 1, vec![]);
        let three = call("def", 1, vec![var("a"), var("b"), var("c")]);
        let other = call("defguard", 1, vec![var("a")]);
        assert_eq!(
            declined(function_clause(&none, &env())),
            "a module body form def/0"
        );
        assert_eq!(
            declined(function_clause(&three, &env())),
            "a module body form def/3"
        );
        assert_eq!(
            declined(function_clause(&other, &env())),
            "a module body form defguard/1"
        );
        assert!(defines_function("def") && defines_function("defp"));
        assert!(defines_function("defmacro") && defines_function("defmacrop"));
        assert!(!defines_function("defmodule") && !defines_function("defguard"));
    }

    #[test]
    fn an_unquote_fragment_anywhere_declines_the_definition() {
        let fragment = call("unquote", 2, vec![var("name")]);
        let splice = call("unquote_splicing", 2, vec![var("args")]);
        let in_name = call(
            "def",
            2,
            vec![Term::call(
                fragment.clone(),
                Term::list(vec![]),
                Term::list(vec![]),
            )],
        );
        let in_args = call(
            "def",
            2,
            vec![call("f", 2, vec![splice]), do_body(var("x"))],
        );
        let in_body = call(
            "defp",
            2,
            vec![call("f", 2, vec![]), do_body(Term::list(vec![fragment]))],
        );
        for form in [in_name, in_args, in_body] {
            assert_eq!(
                declined(function_clause(&form, &env())),
                "unquote in a definition"
            );
        }
    }

    #[test]
    fn a_name_unquoted_from_an_atom_names_the_function() {
        let name = call("unquote", 2, vec![Term::atom("in")]);
        let head = Term::call(name, Term::list(vec![]), Term::list(vec![var("x")]));
        let guarded = call("when", 2, vec![head.clone(), Term::atom("true")]);
        let plain = Term::call(
            Term::atom("in"),
            Term::list(vec![]),
            Term::list(vec![var("x")]),
        );
        let plain_guarded = call("when", 2, vec![plain.clone(), Term::atom("true")]);
        for (given, stored) in [(head, plain), (guarded, plain_guarded)] {
            let form = call("def", 2, vec![given, do_body(var("x"))]);
            let clause = function_clause(&form, &env()).ok().unwrap();
            assert_eq!(*clause.head, stored);
        }
    }

    #[test]
    fn an_unquote_inside_quote_is_no_fragment() {
        let fragment = call("unquote", 2, vec![var("name")]);
        let quoted = call("quote", 2, vec![Term::keywords(vec![("do", fragment)])]);
        let form = call("def", 2, vec![call("f", 2, vec![]), do_body(quoted)]);
        assert!(function_clause(&form, &env()).is_ok());
        // A dotted unquote within a quote builds a call too.
        let dot = Term::call(
            Term::atom("."),
            Term::list(vec![]),
            Term::list(vec![Term::atom("lists"), Term::atom("unquote")]),
        );
        let dotted = Term::call(dot, Term::list(vec![]), Term::list(vec![var("fun")]));
        let quoted = call(
            "quote",
            2,
            vec![Term::keywords(vec![("do", dotted.clone())])],
        );
        let form = call("def", 2, vec![call("f", 2, vec![]), do_body(quoted)]);
        assert!(function_clause(&form, &env()).is_ok());
        let form = call("def", 2, vec![call("f", 2, vec![]), do_body(dotted)]);
        assert_eq!(
            declined(function_clause(&form, &env())),
            "unquote in a definition"
        );
    }

    #[test]
    fn each_capture_counts_on_the_module_counter_it_shares() {
        let e = env();
        let args = Term::list(vec![var("f")]);
        let first = capture_definition("def", &args, &e);
        let second = capture_definition("defp", &args, &e);
        assert_eq!(e.counter.get(), 2);
        assert!(std::rc::Rc::ptr_eq(&first.counter, &e.counter));
        assert!(std::rc::Rc::ptr_eq(&second.counter, &e.counter));
    }
}
