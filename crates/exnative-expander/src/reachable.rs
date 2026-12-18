// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Elixir code of Elixir's
// lib/elixir/lib/module/types.ex (infer/7) and
// lib/elixir/lib/module/types/expr.ex (of_expr/5's local captures).

//! The private functions no public function reaches, which Elixir's type
//! checker lists in the module's `unreachable` and leaves uncompiled.

use std::collections::{BTreeMap, BTreeSet};

use exnative_syntax::term::{Integer, Term};

use crate::meta::{atom, list, triple};

/// The names Module.Types reads as constructs rather than local calls, of
/// those the expander produces so far: the dot of a remote call included.
const CONSTRUCTS: &[&str] = &["__block__", "=", "{}", "^", "|", "."];

/// `Module.Types.infer/7`'s unreachable list: each private definition, in
/// order, that no public definition reaches through local calls, directly
/// or through other definitions. Definitions are `(name, arity, kind,
/// clauses)`.
pub fn unreachable<'a>(
    definitions: impl Iterator<Item = (&'a str, usize, &'a str, &'a [Term])>,
) -> Vec<(String, usize)> {
    let definitions: BTreeMap<(String, usize), (&str, &[Term])> = definitions
        .map(|(name, arity, kind, clauses)| ((name.to_owned(), arity), (kind, clauses)))
        .collect();
    let mut reached = BTreeSet::new();
    let mut pending: Vec<(String, usize)> = definitions
        .iter()
        .filter(|(_, (kind, _))| matches!(*kind, "def" | "defmacro"))
        .map(|(key, _)| key.clone())
        .collect();
    while let Some(key) = pending.pop() {
        if !reached.insert(key.clone()) {
            continue;
        }
        if let Some((_, clauses)) = definitions.get(&key) {
            let mut calls = Vec::new();
            for clause in *clauses {
                local_calls(clause, &mut calls);
            }
            pending.extend(
                calls
                    .into_iter()
                    .filter(|call| definitions.contains_key(call)),
            );
        }
    }
    definitions
        .iter()
        .filter(|(key, (kind, _))| matches!(*kind, "defp" | "defmacrop") && !reached.contains(*key))
        .map(|(key, _)| key.clone())
        .collect()
}

/// The local calls in an expanded term, `{name, meta, args}` with a list
/// of arguments, outside metadata.
fn local_calls(term: &Term, calls: &mut Vec<(String, usize)>) {
    match term {
        Term::Tuple(items) => {
            if let Some(capture) = local_capture(term) {
                calls.push(capture);
                return;
            }
            if let Some((name, meta, args)) = triple(term) {
                if let (Some(name), Some(args)) = (atom(name), list(args))
                    && !CONSTRUCTS.contains(&name)
                {
                    // A default's `super` calls the definition it names.
                    let name = super_target(name, meta).unwrap_or(name);
                    calls.push((name.to_owned(), args.len()));
                }
                local_calls(name, calls);
                local_calls(args, calls);
                return;
            }
            for item in items {
                local_calls(item, calls);
            }
        }
        Term::List { items, tail } => {
            for item in items {
                local_calls(item, calls);
            }
            if let Some(tail) = tail {
                local_calls(tail, calls);
            }
        }
        _ => {}
    }
}

/// The name of the definition a `super` call names, `super: {kind, name}`.
pub(crate) fn super_target<'a>(name: &str, meta: &'a Term) -> Option<&'a str> {
    if name != "super" {
        return None;
    }
    match crate::meta::get(meta, "super")? {
        Term::Tuple(pair) if pair.len() == 2 => atom(&pair[1]),
        _ => None,
    }
}

/// `&fun/arity`, which `Module.Types.Expr.of_expr/5` reads as a local
/// reference (`Apply.local_capture/5`).
fn local_capture(term: &Term) -> Option<(String, usize)> {
    let (Term::Atom(ampersand), _, args) = triple(term)? else {
        return None;
    };
    let [slash] = list(args)? else {
        return None;
    };
    let (Term::Atom(slash_name), _, parts) = triple(slash)? else {
        return None;
    };
    let [fun, Term::Integer(Integer::Small(arity))] = list(parts)? else {
        return None;
    };
    let (Term::Atom(name), _, _) = triple(fun)? else {
        return None;
    };
    let arity = usize::try_from(*arity).ok()?;
    (ampersand == "&" && slash_name == "/").then(|| (name.clone(), arity))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: Vec<Term>) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
    }

    fn clause(body: Term) -> Term {
        Term::tuple(vec![
            Term::list(vec![]),
            Term::list(vec![]),
            Term::list(vec![]),
            body,
        ])
    }

    #[test]
    fn privates_reached_only_through_other_privates_are_reachable() {
        let main = [clause(call("a", vec![]))];
        let a = [clause(call("b", vec![Term::int(1)]))];
        let b = [clause(Term::atom("ok"))];
        let unused = [clause(call("a", vec![]))];
        let definitions = [
            ("main", 0, "def", &main[..]),
            ("a", 0, "defp", &a[..]),
            ("b", 1, "defp", &b[..]),
            ("unused", 0, "defp", &unused[..]),
        ];
        assert_eq!(
            unreachable(definitions.into_iter()),
            vec![("unused".to_owned(), 0)]
        );
    }
}
