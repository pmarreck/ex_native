//! Lift an anonymous function into a private function. Its environment
//! contains only the outer variable versions used by the function.
use super::{Lowering, expression, function, location, patterns};
use crate::diagnostic::Span;
use crate::wire::{Clause, Expr, Implementation, Node};
use exnative_expander::meta::{atom, list, triple};
use exnative_syntax::term::Term;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Scope {
    used: BTreeSet<u32>,
    bound: BTreeSet<u32>,
}

impl Lowering {
    pub(super) fn read(&mut self, version: u32) {
        if let Some(scope) = &mut self.scope {
            scope.used.insert(version);
        }
    }
    pub(super) fn bind(&mut self, version: u32) {
        if let Some(scope) = &mut self.scope {
            scope.bound.insert(version);
        }
    }
    fn fresh_name(&mut self) -> String {
        loop {
            let candidate = format!("__exnative_fn_{}", self.next);
            self.next += 1;
            if self.reserved.insert(candidate.clone()) {
                return candidate;
            }
        }
    }
}

pub(super) fn lift(
    forms: &[Term],
    id: &str,
    span: &Span,
    ctx: &mut Lowering,
) -> Result<Node, String> {
    let name = ctx.fresh_name();
    let parent = ctx.scope.replace(Scope::default());
    let mut clauses = Vec::new();
    for (index, form) in forms.iter().enumerate() {
        let Some((arrow, meta, args)) = triple(form) else {
            return Err("invalid anonymous clause".into());
        };
        let Some([heads, body]) = list(args) else {
            return Err("invalid anonymous body".into());
        };
        if atom(arrow) != Some("->") {
            return Err("invalid anonymous arrow".into());
        }
        let id = format!("{id}.clause.{index}");
        let origin = location(meta, span);
        let heads = list(heads).ok_or("invalid anonymous parameters")?;
        let (args, guards) = if let [single] = heads
            && let Some((op, _, parts)) = triple(single)
            && atom(op) == Some("when")
        {
            let Some((guard, params)) = list(parts).and_then(|parts| parts.split_last()) else {
                return Err("invalid anonymous guard".into());
            };
            (
                params,
                vec![expression(guard, format!("{id}.guard.0"), &origin, ctx)?],
            )
        } else {
            (heads, vec![])
        };
        let patterns = patterns::patterns(args, &format!("{id}.pattern"), &origin, ctx)?;
        let body = expression(body, format!("{id}.body"), &origin, ctx)?;
        clauses.push(Clause {
            patterns,
            guards,
            body,
            head: None,
        });
    }
    let arity = clauses
        .first()
        .ok_or("empty anonymous function")?
        .patterns
        .len();
    if clauses.iter().any(|clause| clause.patterns.len() != arity) {
        return Err("inconsistent anonymous arity".into());
    }
    let scope = ctx.scope.take().ok_or("missing closure scope")?;
    ctx.scope = parent;
    let versions: Vec<u32> = scope.used.difference(&scope.bound).copied().collect();
    let mut captures = Vec::new();
    for &version in &versions {
        // Constructing a nested function reads its captures in the parent.
        ctx.read(version);
        captures.push(Expr {
            id: format!("{id}.capture.{version}"),
            span: span.clone(),
            node: Node::Variable { version },
        });
    }
    let mut lifted = function(
        &ctx.module,
        &name,
        arity + versions.len(),
        span.clone(),
        Implementation::Clauses {
            captures: versions,
            clauses,
        },
    );
    lifted.lifted = true;
    ctx.lifted.push(lifted);
    Ok(Node::Closure {
        name,
        arity,
        captures,
    })
}
