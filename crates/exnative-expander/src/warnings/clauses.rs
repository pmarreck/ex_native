//! Clauses the Erlang compiler drops after a covering match.
//! Work on final definitions so overrides and omitted private functions
//! have the same effect as in the emitted module.

use std::collections::{BTreeMap, BTreeSet};

use exnative_syntax::term::Term;

use super::{CheckerWarning, small};
use crate::functions::Definition;
use crate::meta::{self, atom, list, triple};
use crate::state::Env;

mod arrows;
mod patterns;
mod redundancy;
type Key = (String, usize);

pub(crate) fn check_clauses(
    e: &Env,
    definitions: &BTreeMap<Key, Definition>,
    unreachable: &[Key],
    options: &Term,
) {
    let otp = !list(options)
        .is_some_and(|opts| opts.iter().any(|opt| atom(opt) == Some("nowarn_nomatch")));
    let mut bindings = redundancy::ListBindings::default();
    for (key, definition) in definitions.iter().rev() {
        if unreachable.binary_search(key).is_ok() {
            continue;
        }
        let (name, arity) = key;
        let mut first = None;
        let mut partial = patterns::Patterns::default();
        let mut types = redundancy::Previous::default();
        for clause in &definition.clauses {
            let Term::Tuple(fields) = clause else {
                continue;
            };
            let [at, args, guards, body] = fields.as_slice() else {
                continue;
            };
            arrows::walk(e, body, otp);
            if let Some(args) = list(args) {
                for arg in args {
                    bindings.observe(arg);
                }
            }
            if definition.clauses.len() < 2 {
                continue;
            }
            if !matches!(triple(body),Some((Term::Atom(op),at,_)) if op=="super" && meta::is_true(at,"default"))
                && let (Some(args), Some(guards)) = (list(args), list(guards))
            {
                types.check(
                    e,
                    redundancy::Site::Definition(&definition.kind, name, &bindings),
                    at,
                    args,
                    guards,
                );
            }
            if !otp {
                continue;
            }
            if let Some(line) = first {
                if !meta::is_true(at, "generated") {
                    e.warnings.borrow_mut().checker.push(CheckerWarning {
                        line: meta::line(at),
                        column: small(meta::get(at, "column")),
                        message: format!(
                            "this clause for {name}/{arity} cannot match because a previous clause at line {line} always matches"
                        ),
                reason: None,
                        missing_require: None,
                    });
                }
            } else if unconditional(args, guards) {
                first = Some(meta::line(at));
            } else if let Some(args) = list(args) {
                partial.check(e, at, args, unguarded(guards));
            }
        }
    }
}

fn unguarded(guards: &Term) -> bool {
    list(guards).is_some_and(|gs| gs.is_empty() || gs.iter().any(|g| atom(g) == Some("true")))
}

fn unconditional(args: &Term, guards: &Term) -> bool {
    if !unguarded(guards) {
        return false;
    }
    let mut bound = BTreeSet::new();
    list(args).is_some_and(|args| args.iter().all(|arg| unrestricted(arg, &mut bound)))
}

// Repeated variables impose equality even across separate arguments.
// Expanded versions also distinguish hygienic variables with one name.
fn unrestricted(pattern: &Term, bound: &mut BTreeSet<i64>) -> bool {
    let Some((Term::Atom(name), at, context)) = triple(pattern) else {
        return false;
    };
    if atom(context).is_some() {
        return name == "_" || small(meta::get(at, "version")).is_some_and(|v| bound.insert(v));
    }
    name == "="
        && matches!(list(context), Some([left, right])
        if unrestricted(left, bound) && unrestricted(right, bound))
}

#[test]
fn hidden_wrapper_points_at_the_default_declaration() {
    use crate::definitions::{Expansion, expand_file};
    use exnative_syntax::parse::{Options, string_to_quoted};
    let source = r"defmodule Hidden do
  def add(x), do: x
  def add(x, y \\ 1), do: x + y
end";
    let options = Options {
        columns: true,
        ..Options::default()
    };
    let forms = string_to_quoted(source, "hidden.ex", options).unwrap();
    let Expansion::Modules { warnings, .. } = expand_file(&forms, "hidden.ex").unwrap() else {
        panic!("valid definitions rejected")
    };
    let [warning] = warnings.checker.as_slice() else {
        panic!(
            "expected only the hidden wrapper warning, got {:?}",
            warnings.checker
        );
    };
    assert_eq!((warning.line, warning.column), (3, Some(7)));
    assert_eq!(
        warning.message,
        "this clause for add/1 cannot match because a previous clause at line 2 always matches"
    );
}

#[test]
fn partial_patterns_respect_guards_and_repeated_variables() {
    use crate::definitions::{Expansion, expand_file};
    use exnative_syntax::parse::{Options, string_to_quoted};
    let source = r"defmodule Partial do
  def exact({a, a}), do: a
  def exact({_, _}), do: :pair
  def exact({:a, :b}), do: :hidden
  def guarded(:atom), do: 1
  def guarded(x) when is_integer(x), do: x
  def guarded(:atom), do: 3
end";
    let forms = string_to_quoted(
        source,
        "partial.ex",
        Options {
            columns: true,
            ..Options::default()
        },
    )
    .unwrap();
    let Expansion::Modules { warnings, .. } = expand_file(&forms, "partial.ex").unwrap() else {
        panic!("valid definitions rejected")
    };
    assert_eq!(warnings.checker.len(), 3);
    let warning = warnings
        .checker
        .iter()
        .find(|w| w.message.starts_with("this clause"))
        .unwrap();
    for (line, head) in [(4, "def exact({:a, :b})"), (7, "def guarded(:atom)")] {
        assert!(
            warnings
                .checker
                .iter()
                .any(|w| w.line == line && w.column == Some(7) && w.message.contains(head))
        );
    }
    assert_eq!((warning.line, warning.column), (4, Some(7)));
    assert_eq!(
        warning.message,
        "this clause cannot match because a previous clause at line 3 matches the same pattern as this clause"
    );
}

#[test]
fn catch_reason_covers_throws_only_but_case_covers_every_later_clause() {
    use crate::definitions::{Expansion, expand_file};
    use exnative_syntax::parse::{Options, string_to_quoted};
    let source = r"defmodule Hidden do
  def run(x) do
    case x do
      _ -> :one
      :two -> :two
      _ -> :three
    end
  catch
    _ -> 1
    :exit, _ -> 2
    :throw, _ -> 3
    :error, _ -> 4
  end
end";
    let forms = string_to_quoted(
        source,
        "hidden.ex",
        Options {
            columns: true,
            ..Options::default()
        },
    )
    .unwrap();
    let Expansion::Modules { warnings, .. } = expand_file(&forms, "hidden.ex").unwrap() else {
        panic!("valid clauses rejected")
    };
    let mut actual = warnings
        .checker
        .iter()
        .map(|w| (w.line, w.message.as_str()))
        .collect::<Vec<_>>();
    actual.sort_unstable();
    let always = "this clause cannot match because a previous clause at line 4 always matches";
    let same = "this clause cannot match because a previous clause at line 9 matches the same pattern as this clause";
    let redundant = "the following clause is redundant:\n\n    :throw, _ ->\n\nprevious clauses have already matched on the following types:\n\n    :throw, term()\n    :exit, term()\n";
    assert_eq!(
        actual,
        [(5, always), (6, always), (11, redundant), (11, same)]
    );
}
