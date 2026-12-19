//! Check final expanded arrow heads, including the common exception
//! dispatch that tries rescue clauses before the catch clauses.
use super::{BTreeSet, Env, Term, atom, list, meta, patterns::Patterns, triple, unrestricted};

pub(super) fn walk(e: &Env, term: &Term) {
    if let Some((head, at, arguments)) = triple(term)
        && let Some(args) = list(arguments)
    {
        if !meta::is_true(at, "generated") {
            match (atom(head), args) {
                (Some("try"), [opts]) => {
                    let mut errors = Patterns::default();
                    if let Some(rescues) = meta::get(opts, "rescue").and_then(list) {
                        for clause in rescues {
                            if let Some((at, [pattern])) = arrow(clause) {
                                // A named exception type becomes a guard. Only
                                // a plain variable covers every error reason.
                                let broad =
                                    triple(pattern).is_some_and(|(_, _, ctx)| atom(ctx).is_some());
                                let wildcard = Term::call(
                                    Term::atom("_"),
                                    Term::list(vec![]),
                                    Term::atom("nil"),
                                );
                                errors.check(e, at, &[Term::atom("error"), wildcard], broad);
                            }
                        }
                    }
                    if let Some(catches) = meta::get(opts, "catch").and_then(list) {
                        check(e, catches, errors, true);
                    }
                    option(e, opts, "else");
                }
                (Some("case"), [_, opts]) | (Some("receive"), [opts]) => option(e, opts, "do"),
                (Some("fn"), _) => check(e, args, Patterns::default(), false),
                _ => {}
            }
        }
        for arg in args {
            walk(e, arg);
        }
    } else if let Term::List { items, .. } | Term::Tuple(items) = term {
        for item in items {
            walk(e, item);
        }
    }
}

fn option(e: &Env, opts: &Term, key: &str) {
    if let Some(clauses) = meta::get(opts, key).and_then(list) {
        check(e, clauses, Patterns::default(), false);
    }
}

fn arrow(term: &Term) -> Option<(&Term, &[Term])> {
    let (op, at, args) = triple(term)?;
    let [head, _] = list(args)? else { return None };
    if atom(op) != Some("->") {
        return None;
    }
    Some((at, list(head)?))
}

fn check(e: &Env, clauses: &[Term], mut patterns: Patterns, catch: bool) {
    let mut first = None;
    for clause in clauses {
        let Some((at, args)) = arrow(clause) else {
            continue;
        };
        let (args, unguarded) = if let [single] = args
            && let Some((op, _, body)) = triple(single)
            && atom(op) == Some("when")
            && let Some((guard, args)) = list(body).and_then(|all| all.split_last())
        {
            (args, atom(guard) == Some("true"))
        } else {
            (args, true)
        };
        if let Some(line) = first {
            if !meta::is_true(at, "generated") {
                e.warnings.borrow_mut().checker.push(super::CheckerWarning {
                    line: meta::line(at),
                    column: super::small(meta::get(at, "column")),
                    message: format!("this clause cannot match because a previous clause at line {line} always matches"),
                    missing_require: None,
                });
            }
            continue;
        }
        // A bare catch reason is shorthand for :throw, reason. Even a
        // wildcard there leaves exits and errors reachable.
        if catch && let [reason] = args {
            patterns.check(e, at, &[Term::atom("throw"), reason.clone()], unguarded);
            continue;
        }
        let mut bound = BTreeSet::new();
        if unguarded && args.iter().all(|arg| unrestricted(arg, &mut bound)) {
            first = Some(meta::line(at));
        } else {
            patterns.check(e, at, args, unguarded);
        }
    }
}
