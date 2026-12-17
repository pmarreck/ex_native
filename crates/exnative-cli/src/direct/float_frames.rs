//! Recover the two arithmetic error formats from expanded definitions.
//! When a private helper receives only float literals the failing float
//! operation reports its source location. A generic multiplication can
//! additionally report both argument values. The analyzer still checks
//! the actual operand types for each specialization.
use crate::wire::{DirectFloatFrame, Function, Implementation, Node};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Calls(BTreeMap<String, bool>);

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

impl Calls {
    pub(super) fn collect(definitions: &[Term]) -> Self {
        let mut calls = Self::default();
        for definition in definitions {
            if let [_, _, _, clauses] = super::tuple(definition) {
                calls.visit(clauses)
            }
        }
        calls
    }

    fn visit(&mut self, term: &Term) {
        if let Some((Term::Atom(name), _, args)) = triple(term)
            && let Some([a, b]) = list(args)
        {
            *self.0.entry(name.clone()).or_insert(true) &= float(a) && float(b);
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
        let specialized =
            !function.public && function.arity == 2 && self.0.get(&function.name) == Some(&true);
        match name.as_str() {
            "+" | "-" | "*" | "/" if specialized => Some(DirectFloatFrame::Bare),
            "*" => Some(DirectFloatFrame::Multiply),
            _ => None,
        }
    }
}
