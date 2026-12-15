// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl (rewrite_case_clauses/1,4) and
// lib/elixir/src/elixir_utils.erl (returns_boolean/1).

//! A `case` a macro marks `optimize_boolean`, such as `if` or `and`
//! build, whose subject is known to be a boolean once expanded: only its
//! `false` and `true` clauses are kept.

use exnative_syntax::term::Term;

use crate::meta::{atom, list, triple};

/// `returns_boolean/1`: whether expanded code is known to give a boolean.
pub(crate) fn returns_boolean(expr: &Term) -> bool {
    if let Term::Atom(name) = expr {
        return name == "true" || name == "false";
    }
    let Some((head, _, args)) = triple(expr) else {
        return false;
    };
    let Some(args) = list(args) else {
        return false;
    };
    if let Some((module, function)) = remote(head) {
        return match (module, function, args) {
            ("erlang", "not", [_]) => true,
            ("erlang", op, [_, _]) if BOOLEAN_OPERATORS.contains(&op) => true,
            ("erlang", "andalso" | "orelse", [_, right]) => returns_boolean(right),
            ("erlang", check, [_]) if TYPE_CHECKS.contains(&check) => true,
            ("erlang", "is_map_key" | "is_function" | "is_record", [_, _]) => true,
            ("erlang", "function_exported" | "is_record", [_, _, _]) => true,
            ("lists", "member", [_, _]) => true,
            _ => false,
        };
    }
    match (atom(head), args) {
        (Some("case"), [_, options]) => match do_clauses(options) {
            Some(clauses) => clauses.iter().all(clause_returns_boolean),
            None => false,
        },
        (Some("cond"), [options]) => match do_clauses(options) {
            Some(clauses) => clauses.iter().all(clause_returns_boolean),
            None => false,
        },
        (Some("__block__"), [.., last]) => returns_boolean(last),
        _ => false,
    }
}

const BOOLEAN_OPERATORS: &[&str] = &[
    "and", "or", "xor", "==", "/=", "=<", ">=", "<", ">", "=:=", "=/=",
];

const TYPE_CHECKS: &[&str] = &[
    "is_atom",
    "is_binary",
    "is_bitstring",
    "is_boolean",
    "is_float",
    "is_function",
    "is_integer",
    "is_list",
    "is_number",
    "is_pid",
    "is_port",
    "is_reference",
    "is_tuple",
    "is_map",
    "is_process_alive",
];

/// The module and function of a remote call's head, `{:., _, [m, f]}`.
fn remote(head: &Term) -> Option<(&str, &str)> {
    let (dot, _, parts) = triple(head)?;
    match (atom(dot)?, list(parts)?) {
        (".", [module, function]) => Some((atom(module)?, atom(function)?)),
        _ => None,
    }
}

/// The clauses of `[do: clauses]`.
fn do_clauses(options: &Term) -> Option<&[Term]> {
    match list(options)? {
        [Term::Tuple(pair)] if pair.len() == 2 && atom(&pair[0]) == Some("do") => list(&pair[1]),
        _ => None,
    }
}

/// `{:->, _, [_, expr]}` whose expression returns a boolean.
fn clause_returns_boolean(clause: &Term) -> bool {
    match triple(clause) {
        Some((arrow, _, parts)) if atom(arrow) == Some("->") => match list(parts) {
            Some([_, expr]) => returns_boolean(expr),
            _ => false,
        },
        _ => false,
    }
}

/// `rewrite_case_clauses/1`: the clauses `if` and `!` build, a falsy
/// clause then `_`, or clauses starting `false` then `true`, as the two
/// clauses `false` and `true`; any other options as they are.
pub(crate) fn rewrite_case_clauses(options: &Term) -> Term {
    let Some(clauses) = do_clauses(options) else {
        return options.clone();
    };
    let arrows: Vec<_> = clauses.iter().map(arrow).collect();
    let pair = match arrows.as_slice() {
        [
            Some((false_meta, [falsy], false_expr)),
            Some((true_meta, [anything], true_expr)),
        ] if is_falsy_guard(falsy) && is_underscore(anything) => {
            (false_meta, false_expr, true_meta, true_expr)
        }
        [
            Some((false_meta, [Term::Atom(f)], false_expr)),
            Some((true_meta, [Term::Atom(t)], true_expr)),
            ..,
        ] if f == "false" && t == "true" => (false_meta, false_expr, true_meta, true_expr),
        _ => return options.clone(),
    };
    let (false_meta, false_expr, true_meta, true_expr) = pair;
    let arrow = |meta: &Term, pattern: &str, expr: &Term| {
        Term::call(
            Term::atom("->"),
            meta.clone(),
            Term::list(vec![Term::list(vec![Term::atom(pattern)]), expr.clone()]),
        )
    };
    Term::keywords(vec![(
        "do",
        Term::list(vec![
            arrow(false_meta, "false", false_expr),
            arrow(true_meta, "true", true_expr),
        ]),
    )])
}

/// `{:->, meta, [patterns, expr]}`.
fn arrow(clause: &Term) -> Option<(&Term, &[Term], &Term)> {
    let (name, meta, parts) = triple(clause)?;
    match (atom(name)?, list(parts)?) {
        ("->", [patterns, expr]) => Some((meta, list(patterns)?, expr)),
        _ => None,
    }
}

/// `{:_, _, _}`.
fn is_underscore(pattern: &Term) -> bool {
    triple(pattern).is_some_and(|(name, _, _)| atom(name) == Some("_"))
}

/// `var when var === false or var === nil`, of one variable of Kernel's
/// context, as `:erlang` calls.
fn is_falsy_guard(pattern: &Term) -> bool {
    let Some((when, _, parts)) = triple(pattern) else {
        return false;
    };
    let Some([var, guard]) = list(parts) else {
        return false;
    };
    let Some(name) = kernel_var(var) else {
        return false;
    };
    if atom(when) != Some("when") {
        return false;
    }
    let Some(("erlang", "orelse", [left, right])) = erlang_call(guard) else {
        return false;
    };
    let compares = |test: &Term, value: &str| match erlang_call(test) {
        Some(("erlang", "=:=", [operand, Term::Atom(literal)])) => {
            kernel_var(operand) == Some(name) && literal == value
        }
        _ => false,
    };
    compares(left, "false") && compares(right, "nil")
}

/// The name of a variable of Kernel's context.
fn kernel_var(var: &Term) -> Option<&str> {
    match triple(var)? {
        (Term::Atom(name), _, Term::Atom(context)) if context == "Elixir.Kernel" => Some(name),
        _ => None,
    }
}

/// A remote call's module, function and arguments.
fn erlang_call(call: &Term) -> Option<(&str, &str, &[Term])> {
    let (head, _, args) = triple(call)?;
    let (module, function) = remote(head)?;
    Some((module, function, list(args)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn erlang(op: &str, args: Vec<Term>) -> Term {
        let dot = Term::call(
            Term::atom("."),
            Term::list(vec![]),
            Term::list(vec![Term::atom("erlang"), Term::atom(op)]),
        );
        Term::call(dot, Term::list(vec![]), Term::list(args))
    }

    fn var(name: &str) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), Term::atom("nil"))
    }

    #[test]
    fn comparisons_and_type_checks_return_booleans_a_variable_does_not() {
        assert!(returns_boolean(&erlang("==", vec![var("a"), var("b")])));
        assert!(returns_boolean(&erlang("is_atom", vec![var("a")])));
        assert!(returns_boolean(&erlang(
            "andalso",
            vec![var("a"), erlang("<", vec![var("a"), var("b")])]
        )));
        assert!(!returns_boolean(&erlang(
            "andalso",
            vec![var("a"), var("b")]
        )));
        assert!(!returns_boolean(&erlang("+", vec![var("a"), var("b")])));
        assert!(!returns_boolean(&var("a")));
    }
}
