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
    pub(super) fn collect(definitions: &'a [Term]) -> Self {
        let mut calls = Self::default();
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
            self.sites.entry(name).or_default().push((meta, args));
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

impl Calls<'_> {
    /// A private single-expression arithmetic helper requires numeric
    /// parameters only where it uses them as operands. Warn at a call
    /// only for a literal that cannot satisfy the required type. The
    /// analyzer separately reports the operation that can fail.
    pub(super) fn warnings(&self, function: &Function, diagnostics: &mut Vec<super::Diagnostic>) {
        if function.public {
            return;
        }
        let Some(Implementation::Direct { params, body }) = &function.implementation else {
            return;
        };
        let Node::Call {
            module: Some(module),
            name,
            args,
        } = &body.node
        else {
            return;
        };
        if module != "erlang" {
            return;
        }
        let integers = match name.as_str() {
            "div" | "rem" => true,
            "+" | "-" | "*" | "/" => false,
            _ => return,
        };
        let Some(sites) = self.sites.get(function.name.as_str()) else {
            return;
        };
        for (meta, values) in sites {
            if values.len() != params.len() {
                continue;
            }
            let conflict = args.iter().any(|operand| {
                let Node::Variable { version } = operand.node else {
                    return false;
                };
                let Some(index) = params.iter().position(|v| *v == version) else {
                    return false;
                };
                match &values[index] {
                    Term::Float(_) => integers,
                    Term::Atom(_)
                    | Term::Binary(_)
                    | Term::BitBinary { .. }
                    | Term::List { .. } => true,
                    _ => false,
                }
            });
            if conflict
                && super::get(meta, "generated").is_none()
                && super::get(meta, "line").is_some()
            {
                let span = super::location(meta, &function.span);
                let expected = if integers { "an integer" } else { "a number" };
                let mut warning = super::Diagnostic::error(
                    "EXN-SOURCE",
                    format!(
                        "incompatible types given to {}/{}: {name} requires {expected} operand",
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
