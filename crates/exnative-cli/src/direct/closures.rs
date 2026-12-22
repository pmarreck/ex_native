//! Lift an anonymous function into a private function. Its environment
//! contains only the outer variable versions used by the function.
use super::{Lowering, expression, function, location, patterns};
use crate::diagnostic::Span;
use crate::wire::{Clause, Expr, Implementation, Node};
use exnative_expander::meta::{atom, get, list, triple};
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
    let node = lift_named(name, forms, id, span, ctx)?;
    ctx.origins.functions.push(ctx.lifted.len() - 1);
    ctx.origins.slots.push(ctx.next_anonymous);
    ctx.next_anonymous += 1;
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
        ctx.argument_sites
            .locate_return(meta, &body, &mut ctx.report);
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

pub(super) struct Capture<'a> {
    pub(super) module: Option<&'a Term>,
    pub(super) name: &'a str,
    pub(super) arity: usize,
}

pub(super) fn capture_target(args: &[Term]) -> Result<Capture<'_>, String> {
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
        return Ok(Capture {
            module: None,
            name,
            arity,
        });
    }
    let Some((dot, _, pair)) = triple(head) else {
        return Err("invalid remote capture".into());
    };
    let Some([module, Term::Atom(name)]) = list(pair) else {
        return Err("invalid remote capture selector".into());
    };
    if atom(dot) != Some(".") || list(context) != Some(&[]) {
        return Err("invalid remote capture signature".into());
    }
    Ok(Capture {
        module: Some(module),
        name,
        arity,
    })
}

/// A named capture retains the module atom and its printed form. Local
/// captures can refer to private functions and have no remote target.
pub(super) fn capture(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let Capture {
        module,
        name,
        arity,
    } = capture_target(args)?;
    let Some(module) = module else {
        return Ok(Node::FunctionRef {
            module: None,
            module_atom: None,
            name: name.to_owned(),
            arity,
            inspected: None,
        });
    };
    // Expansion turns a computed receiver into a local closure. A variable
    // here instead captures the current module value as an external fun.
    let Some(module) = atom(module) else {
        if super::variable(module).is_none() {
            return Err("expected an expanded module variable in a remote capture".into());
        }
        return Ok(Node::Call {
            module: Some("erlang".into()),
            name: "make_fun".into(),
            args: refs.operands(
                [module, &Term::Atom(name.into()), &Term::int(arity as i64)],
                id,
                span,
            )?,
        });
    };
    let printed =
        exnative_expander::quoted::inspect_atom(module).ok_or("unsupported module spelling")?;
    let function =
        exnative_expander::quoted::remote_name(name).ok_or("unsupported function spelling")?;
    Ok(Node::FunctionRef {
        module: Some(super::module_name(module).to_owned()),
        module_atom: Some(module.to_owned()),
        name: name.to_owned(),
        arity,
        inspected: Some(format!("&{printed}.{function}/{arity}")),
    })
}

// A relative display filename is valid only for ordinary definitions
// from the input file. Macro-provided locations retain their own paths.
pub(super) fn ordinary_source(meta: &Term, clauses: &[Term]) -> bool {
    fn explicit(term: &Term) -> bool {
        if let Some((_, meta, _)) = triple(term)
            && (get(meta, "file").is_some() || get(meta, "keep").is_some())
        {
            return true;
        }
        match term {
            Term::Tuple(items) | Term::List { items, .. } => items.iter().any(explicit),
            _ => false,
        }
    }
    let ordinary = |meta| {
        ["file", "keep", "context", "generated"]
            .iter()
            .all(|key| get(meta, key).is_none())
    };
    ordinary(meta)
        && clauses.iter().all(|clause| {
            let [meta, _, _, body] = super::tuple(clause) else {
                return false;
            };
            ordinary(meta) && !explicit(body)
        })
}

// OTP numbers nested closures before their enclosing fn. It visits
// consecutive expressions in order but visits sibling operands from
// right to left. Keep lowering in evaluation order for bindings,
// diagnostics and effects. Only reorder the stack identities.
#[derive(Default)]
pub(super) struct Origins {
    functions: Vec<usize>,
    slots: Vec<usize>,
}

impl Lowering {
    pub(super) fn finish_origins(&mut self) {
        let (parent, arity) = &self.parent;
        let origins = &mut self.origins;
        for (function, index) in origins.functions.drain(..).zip(origins.slots.drain(..)) {
            let lifted = &mut self.lifted[function];
            lifted.stack_origin = Some(crate::wire::StackOrigin {
                name: format!("-{parent}/{arity}-fun-{index}-"),
                arity: lifted.arity,
            });
        }
    }

    pub(super) fn operands<'a>(
        &mut self,
        args: impl IntoIterator<Item = &'a Term>,
        id: &str,
        span: &Span,
    ) -> Result<Vec<Expr>, String> {
        let start = self.origins.functions.len();
        let items = args
            .into_iter()
            .enumerate()
            .map(|(i, arg)| {
                let from = self.origins.functions.len();
                let item = expression(arg, format!("{id}.{i}"), span, self)?;
                // Reverse each group before reversing the whole sequence so
                // nested operands keep their own internal numbering.
                self.origins.functions[from..].reverse();
                Ok::<_, String>(item)
            })
            .collect::<Result<_, _>>()?;
        self.origins.functions[start..].reverse();
        Ok(items)
    }
}

#[test]
fn closure_names_follow_operand_groups_without_reordering_bindings() {
    // Pinned Elixir reports these names via :erlang.fun_info(f, :name)
    // for the functions returning 0 through 3, respectively.
    let source = r#"
defmodule Operands do
  def entry do
    saved = fn -> 0 end
    {saved, pass(fn -> 1 end), [fn -> 2 end, fn -> 3 end]}
  end
  defp pass(value), do: value
end
"#;
    let program = super::lower("operands.ex", source, Some(Default::default())).unwrap();
    let names: Vec<_> = program
        .functions
        .iter()
        .filter_map(|f| f.stack_origin.as_ref().map(|origin| origin.name.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            "-entry/0-fun-0-",
            "-entry/0-fun-3-",
            "-entry/0-fun-2-",
            "-entry/0-fun-1-"
        ]
    );
}

#[test]
fn delegate_cleanup_closures_belong_to_their_defining_module() {
    // Projecting a delegated try/after introduces a pair of callbacks.
    // A later module must never inherit their indexes or stack names.
    let source = r#"
defmodule Sequence do
  defstruct [:items]
end

defmodule Bridge do
  def forward(items, state, reducer) do
    try do
      Enumerable.reduce(items, state, reducer)
    after
      IO.puts("cleanup")
    end
  end
end

defimpl Enumerable, for: Sequence do
  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}
  def reduce(%Sequence{items: items}, state, reducer) do
    Bridge.forward(items, state, reducer)
  end
end

defmodule NativeProtocolDelegate do
  def main, do: :ok
end
"#;
    let program = super::lower("delegate.ex", source, Some(Default::default())).unwrap();
    let names: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.module == "Bridge")
        .filter_map(|function| {
            function
                .stack_origin
                .as_ref()
                .map(|origin| origin.name.as_str())
        })
        .collect();
    assert_eq!(names, ["-forward/3-fun-1-", "-forward/3-fun-0-"]);
}
