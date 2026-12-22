//! Recover arithmetic warnings and stack formats from expanded definitions.
//! When a private helper receives only float literals the failing float
//! operation reports its source location. A generic multiplication can
//! additionally report both argument values. The analyzer still checks
//! the actual operand types for each specialization.
use crate::wire::{DirectFloatFrame, Function, Implementation, Node};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Calls<'a> {
    sites: BTreeMap<&'a str, Vec<(&'a Term, &'a [Term])>>,
    module: &'a str,
    qualified: BTreeMap<&'a str, Vec<(&'a Term, &'a [Term])>>,
    // Default wrappers constrain operands but do not prove which float
    // literals were supplied at explicit calls.
    defaults: BTreeMap<&'a str, Vec<(&'a Term, &'a [Term])>>,
}

fn float(term: &Term) -> bool {
    if matches!(term, Term::Float(_)) {
        return true;
    }
    let Some((op, _, args)) = triple(term) else {
        return false;
    };
    let Some((dot, _, receiver)) = triple(op) else {
        return false;
    };
    atom(dot) == Some(".")
        && matches!(list(receiver),Some([module,name]) if atom(module)==Some("erlang") && matches!(atom(name),Some("-"|"+")))
        && matches!(list(args), Some([Term::Float(_)]))
}

impl<'a> Calls<'a> {
    pub(super) fn collect(module: &'a str, definitions: &'a [Term]) -> Self {
        let mut calls = Self {
            module,
            ..Self::default()
        };
        for definition in definitions {
            if let [_, _, _, clauses] = super::tuple(definition) {
                calls.visit(clauses)
            }
        }
        calls
    }

    fn visit(&mut self, term: &'a Term) {
        if let Some((Term::Atom(name), meta, args)) = triple(term)
            && let Some(args) = list(args)
            && !args.is_empty()
        {
            if name == "super"
                && exnative_expander::meta::is_true(meta, "default")
                && let Some(target) = super::get(meta, "super")
                && let [_, Term::Atom(callee)] = super::tuple(target)
            {
                self.defaults.entry(callee).or_default().push((meta, args));
            } else {
                self.sites.entry(name).or_default().push((meta, args));
            }
        } else if let Some((op, meta, args)) = triple(term)
            && let Some((dot, _, target)) = triple(op)
            && atom(dot) == Some(".")
            && let Some([module, Term::Atom(name)]) = list(target)
            && atom(module) == Some(self.module)
            && let Some(args) = list(args)
            && !args.is_empty()
        {
            // Match the expanded module atom. Another module can export
            // the same name and arity with an unrelated argument domain.
            self.qualified.entry(name).or_default().push((meta, args));
        }
        match term {
            Term::Tuple(items) => {
                for item in items {
                    self.visit(item)
                }
            }
            Term::List { items, tail } => {
                for item in items {
                    self.visit(item)
                }
                if let Some(tail) = tail {
                    self.visit(tail)
                }
            }
            Term::Map(entries) => {
                for (key, value) in entries {
                    self.visit(key);
                    self.visit(value)
                }
            }
            Term::Atom(_)
            | Term::Binary(_)
            | Term::BitBinary { .. }
            | Term::Integer(_)
            | Term::Float(_) => {}
        }
    }

    pub(super) fn frame(&self, function: &Function) -> Option<DirectFloatFrame> {
        let Implementation::Direct { body, .. } = function.implementation.as_ref()? else {
            return None;
        };
        let Node::Call {
            module: Some(module),
            name,
            args,
        } = &body.node
        else {
            return None;
        };
        if module != "erlang"
            || args.len() != 2
            || !args.iter().all(|a| {
                matches!(
                    a.node,
                    Node::Variable { .. } | Node::Float { .. } | Node::Integer { .. }
                )
            })
        {
            return None;
        }
        let specialized = !function.public
            && function.arity == 2
            && self.sites.get(function.name.as_str()).is_some_and(|sites| {
                let mut pairs = sites.iter().filter(|(_, args)| args.len() == 2).peekable();
                pairs.peek().is_some() && pairs.all(|(_, args)| args.iter().all(float))
            });
        match name.as_str() {
            "+" | "-" | "*" | "/" if specialized => Some(DirectFloatFrame::Bare),
            "*" => Some(DirectFloatFrame::Multiply),
            _ => None,
        }
    }
}

// A direct helper has a single callee. Work backwards from
// arithmetic operations, carrying only parameters used as operands.
// A recursive cycle has no arithmetic root and contributes no facts.
struct Requirement<'a> {
    operation: &'a str,
    integers: bool,
    positions: Vec<usize>,
}

fn requirements(functions: &[Function]) -> BTreeMap<usize, Requirement<'_>> {
    let mut callers: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    let mut pending = Vec::new();
    for (index, f) in functions.iter().enumerate() {
        // Calls in the same module have the same argument constraints
        // even when the helper is also exported.
        let Some(Implementation::Direct { body, .. }) = &f.implementation else {
            continue;
        };
        let Node::Call { module, name, args } = &body.node else {
            continue;
        };
        match module.as_deref() {
            None => callers
                .entry((name.as_str(), args.len()))
                .or_default()
                .push(index),
            Some("erlang") => {
                let integers = match name.as_str() {
                    "div" | "rem" => true,
                    "+" | "-" | "*" | "/" => false,
                    _ => continue,
                };
                pending.push((
                    index,
                    Requirement {
                        operation: name,
                        integers,
                        positions: (0..args.len()).collect(),
                    },
                ));
            }
            _ => (),
        }
    }
    let mut inferred = BTreeMap::new();
    while let Some((index, mut required)) = pending.pop() {
        let f = &functions[index];
        let Some(Implementation::Direct { params, body }) = &f.implementation else {
            unreachable!()
        };
        let Node::Call { args, .. } = &body.node else {
            unreachable!()
        };
        required.positions = required
            .positions
            .iter()
            .filter_map(|&i| {
                let Node::Variable { version } = args[i].node else {
                    return None;
                };
                params.iter().position(|v| *v == version)
            })
            .collect();
        if required.positions.is_empty() {
            continue;
        }
        if let Some(users) = callers.remove(&(f.name.as_str(), params.len())) {
            for user in users {
                pending.push((
                    user,
                    Requirement {
                        operation: required.operation,
                        integers: required.integers,
                        positions: required.positions.clone(),
                    },
                ));
            }
        }
        inferred.insert(index, required);
    }
    inferred
}

impl Calls<'_> {
    /// Warn only at incompatible literal arguments. The analyzer
    /// separately reports operations that can fail at run time.
    pub(super) fn warnings(
        &self,
        functions: &[Function],
        diagnostics: &mut Vec<super::Diagnostic>,
    ) {
        for (index, required) in requirements(functions) {
            self.warn(&functions[index], required, diagnostics);
        }
    }

    fn warn(
        &self,
        function: &Function,
        required: Requirement<'_>,
        diagnostics: &mut Vec<super::Diagnostic>,
    ) {
        let Requirement {
            operation: name,
            integers,
            positions,
        } = required;
        let function_name = function.name.as_str();
        let explicit = self.sites.get(function_name).into_iter().flatten();
        let defaults = self.defaults.get(function_name).into_iter().flatten();
        let qualified = self
            .qualified
            .get(function_name)
            .filter(|_| function.public)
            .into_iter()
            .flatten();
        for ((meta, values), remote) in explicit
            .chain(defaults)
            .map(|site| (site, false))
            .chain(qualified.map(|site| (site, true)))
        {
            if values.len() != function.arity {
                continue;
            }
            let conflict = positions.iter().any(|&index| match &values[index] {
                Term::Float(_) => integers,
                // Quoted pairs are raw tuples. Larger tuples and maps
                // have constructor nodes. A generic three-element
                // tuple could instead be a variable or numeric call.
                Term::Tuple(pair) if pair.len() == 2 => true,
                Term::Tuple(_) => triple(&values[index]).is_some_and(|(op, _, args)| {
                    matches!(atom(op), Some("{}" | "%{}")) && list(args).is_some()
                }),
                Term::Map(_) => true,
                Term::Atom(_) | Term::Binary(_) | Term::BitBinary { .. } | Term::List { .. } => {
                    true
                }
                _ => false,
            });
            if conflict
                && super::get(meta, "generated").is_none()
                && super::get(meta, "line").is_some()
            {
                let span = super::location(meta, &function.span);
                let expected = if integers { "an integer" } else { "a number" };
                let prefix = if remote {
                    format!("{}.", function.module)
                } else {
                    String::new()
                };
                let context = if exnative_expander::meta::is_true(meta, "default") {
                    " as default arguments"
                } else {
                    ""
                };
                let mut warning = super::Diagnostic::error(
                    "EXN-SOURCE",
                    format!(
                        "incompatible types given{context} to {prefix}{}/{}: {name} requires {expected} operand",
                        function.name, function.arity
                    ),
                )
                .at(&span);
                warning.severity = "warning".into();
                diagnostics.push(warning);
            }
        }
    }
}

#[test]
fn arithmetic_call_warnings_follow_parameters_and_arity() {
    let source = r#"defmodule Inputs do
  def main(x) do
    pick("unused", 5)
    pick(1, "wrong")
    pick(2, x)
    pick(3, 1.5)
    pick("ok")
  end
  defp pick(_unused, n), do: div(n, 2)
  defp pick(n), do: n
end"#;
    let program = super::lower("inputs.ex", source, Some(Default::default())).unwrap();
    let warnings: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| w.span.as_ref().unwrap().line)
        .collect();
    assert_eq!(warnings, [4, 6]);
}

#[test]
fn arithmetic_warnings_follow_forwarded_arguments_by_position() {
    let source = r#"defmodule Wrapped do
  def main(x) do
    outer(1, "unused")
    outer("bad", 2)
    outer(1.5, x)
    outer(x, x)
    outer("different arity")
  end
  defp outer(x, ignored), do: step(ignored, x)
  defp step(_ignored, n), do: quotient(n, 2)
  defp quotient(a, b), do: div(a, b)
  defp outer(x), do: x
end"#;
    let program = super::lower("wrapped.ex", source, Some(Default::default())).unwrap();
    let warnings: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| (w.span.as_ref().unwrap().line, w.message.as_str()))
        .collect();
    let message = "incompatible types given to outer/2: div requires an integer operand";
    assert_eq!(warnings, [(4, message), (5, message)]);
}

#[test]
fn arithmetic_warnings_cross_public_helpers_in_the_same_module() {
    let source = r#"defmodule Exported do
  def main do
    outer(1, "unused")
    outer("bad", 2)
    outer("different arity")
  end
  def outer(x, ignored), do: step(ignored, x)
  def step(_ignored, n), do: quotient(n, 2)
  def quotient(a, b), do: div(a, b)
  def outer(x), do: x
end"#;
    let program = super::lower("exported.ex", source, Some(Default::default())).unwrap();
    let warnings: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| (w.span.as_ref().unwrap().line, w.message.as_str()))
        .collect();
    assert_eq!(
        warnings,
        [(
            4,
            "incompatible types given to outer/2: div requires an integer operand"
        )]
    );
}

#[test]
fn qualified_arithmetic_warnings_match_the_expanded_module() {
    let source = r#"defmodule Exported do
  def main do
    __MODULE__.outer("bad", 2)
    Exported.outer(42, "valid")
    Other.outer("ok", 2)
    Exported.outer("other arity")
  end
  def outer(x, _), do: div(x, 2)
  def outer(x), do: x
end
defmodule Other do
  def outer(x, _), do: x
end"#;
    let program = super::lower("qualified.ex", source, Some(Default::default())).unwrap();
    let warnings: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| {
            let span = w.span.as_ref().unwrap();
            (span.line, span.column, w.message.as_str())
        })
        .collect();
    assert_eq!(
        warnings,
        [(
            3,
            16,
            "incompatible types given to Exported.outer/2: div requires an integer operand"
        )]
    );
}

#[test]
fn arithmetic_calls_distinguish_quoted_containers_from_computations() {
    let source = r#"defmodule Containers do
  defp wrapped(n), do: quotient(n, 2)
  defp quotient(a, b), do: div(a, b)
  def main(x) do
    wrapped({:ok, 2})
    wrapped({:ok, 2, x})
    wrapped(%{value: x})
    wrapped(x)
    wrapped(abs(-5))
    wrapped(1 + 2)
  end
end"#;
    let program = super::lower("containers.ex", source, Some(Default::default())).unwrap();
    let lines: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .map(|w| w.span.as_ref().unwrap().line)
        .collect();
    assert_eq!(lines, [5, 6, 7]);
}

#[test]
fn invalid_default_points_to_the_default_argument() {
    let source = r#"defmodule Defaults do
  def main, do: {f(3), g(3)}
  defp f(n, d \\ :x), do: div(n, d)
  defp g(n, d \\ 2), do: div(n, d)
end"#;
    let program = super::lower("defaults.ex", source, Some(Default::default())).unwrap();
    let warnings: Vec<_> = program
        .warnings
        .iter()
        .filter(|w| w.code == "EXN-SOURCE")
        .collect();
    assert_eq!(warnings.len(), 1);
    let span = warnings[0].span.as_ref().unwrap();
    assert_eq!((span.line, span.column), (3, 15));
    assert!(warnings[0].message.contains("default arguments to f/2"));
}
