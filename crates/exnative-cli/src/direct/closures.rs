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
    // An unmatched else raises inside an anonymous one-argument function.
    // Its stack arity includes the variables captured from the parent.
    pub(super) fn with_failure(&mut self, parent: Option<Scope>) -> crate::wire::WithFailureFrame {
        let scope = std::mem::replace(&mut self.scope, parent).expect("else scope");
        let mut arity = 1;
        for version in scope.used.difference(&scope.bound) {
            self.read(*version);
            arity += 1;
        }
        let (name, args) = &self.parent;
        let index = self.next_anonymous;
        self.next_anonymous += 1;
        crate::wire::WithFailureFrame {
            name: format!("-{name}/{args}-fun-{index}-"),
            arity,
            caller: Some(crate::wire::StackOrigin {
                name: name.clone(),
                arity: *args,
            }),
        }
    }

    pub(super) fn read(&mut self, version: u32) {
        self.binding_limit = self.binding_limit.max(version + 1);
        if let Some(scope) = &mut self.scope {
            scope.used.insert(version);
        }
    }
    pub(super) fn bind(&mut self, version: u32) {
        self.binding_limit = self.binding_limit.max(version + 1);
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
    let index = ctx.next_anonymous;
    ctx.next_anonymous += 1;
    let node = lift_named(name, forms, id, span, ctx)?;
    let lifted = ctx
        .lifted
        .last_mut()
        .expect("lift_named inserts the outer closure last");
    let (parent, arity) = &ctx.parent;
    lifted.stack_origin = Some(crate::wire::StackOrigin {
        name: format!("-{parent}/{arity}-fun-{index}-"),
        arity: lifted.arity,
    });
    Ok(node)
}

pub(super) fn lift_named(
    name: String,
    forms: &[Term],
    id: &str,
    span: &Span,
    ctx: &mut Lowering,
) -> Result<Node, String> {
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

/// A named capture retains the module atom and its printed form. Local
/// captures can refer to private functions and have no remote target.
pub(super) fn capture(args: &[Term]) -> Result<Node, String> {
    let [signature] = args else {
        return Err("invalid function capture".into());
    };
    let Some((op, _, parts)) = triple(signature) else {
        return Err("missing capture signature".into());
    };
    let Some([target, arity]) = list(parts) else {
        return Err("invalid capture signature".into());
    };
    if atom(op) != Some("/") {
        return Err("invalid capture operator".into());
    }
    let arity = super::number(arity).ok_or("missing capture arity")? as usize;
    let Some((head, _, context)) = triple(target) else {
        return Err("invalid capture target".into());
    };
    if let Some(name) = atom(head)
        && atom(context).is_some()
    {
        return Ok(Node::FunctionRef {
            module: None,
            module_atom: None,
            name: name.to_owned(),
            arity,
            inspected: None,
        });
    }
    let Some((dot, _, pair)) = triple(head) else {
        return Err("invalid remote capture".into());
    };
    let Some([Term::Atom(module), Term::Atom(name)]) = list(pair) else {
        return Err("unsupported dynamic function capture".into());
    };
    if atom(dot) != Some(".") || list(context) != Some(&[]) {
        return Err("invalid remote capture signature".into());
    }
    let printed =
        exnative_expander::quoted::inspect_atom(module).ok_or("unsupported module spelling")?;
    let function =
        exnative_expander::quoted::remote_name(name).ok_or("unsupported function spelling")?;
    Ok(Node::FunctionRef {
        module: Some(super::module_name(module).to_owned()),
        module_atom: Some(module.clone()),
        name: name.clone(),
        arity,
        inspected: Some(format!("&{printed}.{function}/{arity}")),
    })
}
