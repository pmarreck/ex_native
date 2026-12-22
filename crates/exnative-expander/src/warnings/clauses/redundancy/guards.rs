//! Refinements that can establish coverage without evaluating guards.
use super::domain::Domain;
use super::{Term, atom, list, meta, small, triple};
use crate::quoted::to_string;

pub(super) struct Guard<'a> {
    pub(super) index: usize,
    pub(super) domain: Domain,
    pub(super) at: &'a Term,
    pub(super) text: String,
}

fn erlang(expr: &Term) -> Option<(&str, &Term, &[Term])> {
    let (head, at, args) = triple(expr)?;
    let (dot, _, target) = triple(head)?;
    let [module, name] = list(target)? else {
        return None;
    };
    if atom(dot)? != "." || atom(module)? != "erlang" {
        return None;
    }
    Some((atom(name)?, at, list(args)?))
}

fn index(args: &[Term], variable: &Term) -> Option<usize> {
    let (name, at, ctx) = triple(variable)?;
    atom(ctx)?;
    let version = small(meta::get(at, "version"))?;
    args.iter().position(|arg| {
        matches!(triple(arg), Some((id, meta, context))
        if id == name && ctx == context && small(meta::get(meta,"version")) == Some(version))
    })
}

fn length(expr: &Term) -> Option<&Term> {
    let ("length", _, [var]) = erlang(expr)? else {
        return None;
    };
    Some(var)
}

pub(super) fn refine<'a>(guard: &'a Term, args: &[Term]) -> Option<Guard<'a>> {
    let (op, at, operands) = erlang(guard)?;
    let (var, domain, text) = match (op, operands) {
        ("is_atom" | "is_number" | "is_integer" | "is_float" | "is_binary", [var]) => {
            let domain = match op {
                "is_atom" => Domain::Atoms,
                "is_number" => Domain::Number,
                "is_integer" => Domain::Integer,
                "is_float" => Domain::Float,
                _ => Domain::Binary,
            };
            (var, domain, format!("{op}({})", to_string(var)?))
        }
        ("==" | "=:=", [left, right]) => {
            let operator = if op == "=:=" { "===" } else { "==" };
            if small(Some(left)) == Some(0) {
                let var = length(right)?;
                (
                    var,
                    Domain::Empty,
                    format!("0 {operator} length({})", to_string(var)?),
                )
            } else if small(Some(right)) == Some(0) {
                let var = length(left)?;
                (
                    var,
                    Domain::Empty,
                    format!("length({}) {operator} 0", to_string(var)?),
                )
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(Guard {
        index: index(args, var)?,
        domain,
        at,
        text,
    })
}

// In pinned 1.20.5 the checker visits definitions in descending
// name/arity order. It retains the version numbers of variables bound
// by an open list pattern. A guard on one of those versions no longer
// proves coverage. This state belongs only to diagnostics and is
// discarded at the end of the module.
#[derive(Default)]
pub(in super::super) struct ListBindings(std::collections::BTreeSet<i64>);

impl ListBindings {
    pub(in super::super) fn observe(&mut self, term: &Term) {
        if let Some(items) = list(term) {
            if let [item] = items
                && let Some((op, _, args)) = triple(item)
                && atom(op) == Some("|")
                && let Some([head, tail]) = list(args)
                && let Some((_, _, ctx)) = triple(tail)
                && atom(ctx).is_some()
            {
                for binding in [head, tail] {
                    if let Some(version) = version(binding) {
                        self.0.insert(version);
                    }
                }
            }
            for item in items {
                self.observe(item);
            }
        } else if let Some((_, _, fields)) = triple(term) {
            if let Some(items) = list(fields) {
                for field in items {
                    self.observe(field);
                }
            }
        } else if let Term::Tuple(fields) = term {
            for field in fields {
                self.observe(field);
            }
        }
    }

    pub(super) fn contains(&self, arg: &Term) -> bool {
        version(arg).is_some_and(|v| self.0.contains(&v))
    }
}

fn version(arg: &Term) -> Option<i64> {
    let (name, at, ctx) = triple(arg)?;
    if atom(name)? == "_" || atom(ctx).is_none() {
        return None;
    }
    small(meta::get(at, "version"))
}
