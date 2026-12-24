//! Translate Elixir typespec ASTs into Erlang abstract type forms.

use std::collections::BTreeSet;

use exnative_syntax::term::Term;

use super::super::payload::annotation;
use crate::dispatch::{self, Alias};
use crate::meta::{atom, list, triple};
use crate::state::Env;
use crate::{Expanded, unsupported};

pub(super) struct TypeContext<'a> {
    pub env: &'a Env,
    pub vars: BTreeSet<String>,
    pub allow_pending_bare: bool,
    pub pending_bare: &'a mut Vec<String>,
}

pub(super) fn ty(position: Term, name: &str, args: Vec<Term>) -> Term {
    Term::tuple(vec![
        Term::atom("type"),
        position,
        Term::atom(name),
        Term::list(args),
    ])
}

pub(super) fn atom_node(position: Term, name: &str) -> Term {
    Term::tuple(vec![Term::atom("atom"), position, Term::atom(name)])
}

pub(super) fn types(items: &[Term], ctx: &mut TypeContext<'_>) -> Expanded<Vec<Term>> {
    items.iter().map(|arg| type_form(arg, ctx)).collect()
}

pub(super) fn type_form(form: &Term, ctx: &mut TypeContext<'_>) -> Expanded<Term> {
    match form {
        Term::Atom(name) => return Ok(atom_node(Term::int(0), name)),
        Term::Integer(_) => {
            return Ok(Term::tuple(vec![
                Term::atom("integer"),
                Term::int(0),
                form.clone(),
            ]));
        }
        Term::List { items, tail: None } => return list_type(items, ctx),
        Term::Tuple(parts) if parts.len() == 2 => {
            return Ok(ty(Term::int(0), "tuple", types(parts, ctx)?));
        }
        _ => {}
    }
    let Some((callee, meta, terms)) = triple(form) else {
        return unsupported("a type outside the supported built-in types");
    };
    let pos = annotation(meta)?;
    if let Some((Term::Atom(dot), dot_meta, parts)) = triple(callee)
        && dot == "."
        && let Some([target, name @ Term::Atom(_)]) = list(parts)
    {
        let args = match terms {
            Term::Atom(_) => &[][..],
            _ => match list(terms) {
                Some(items) => items,
                None => return unsupported("a remote type without an argument list"),
            },
        };
        let module = resolve_module(target, ctx.env)?;
        return Ok(Term::tuple(vec![
            Term::atom("remote_type"),
            annotation(dot_meta)?,
            Term::list(vec![
                atom_node(Term::int(0), &module),
                Term::tuple(vec![Term::atom("atom"), Term::int(0), name.clone()]),
                Term::list(types(args, ctx)?),
            ]),
        ]));
    }
    let Term::Atom(name) = callee else {
        return unsupported("a dynamic type");
    };
    if matches!(terms, Term::Atom(_)) {
        return bare_type(name, pos, ctx);
    }
    let Some(args) = list(terms) else {
        return unsupported("a type without an argument list");
    };
    call_type(name, args, pos, form, ctx)
}

fn list_type(items: &[Term], ctx: &mut TypeContext<'_>) -> Expanded<Term> {
    if items.is_empty() {
        return Ok(ty(Term::int(0), "nil", vec![]));
    }
    if let [arrow] = items
        && let Some((Term::Atom(op), arrow_meta, arrow_args)) = triple(arrow)
        && op == "->"
        && let Some([params, ret]) = list(arrow_args)
    {
        return fun_type(annotation(arrow_meta)?, params, ret, ctx);
    }
    if let [item] = items {
        if let Some(pair) = keyword_pair(item, ctx)? {
            return Ok(ty(Term::int(0), "list", vec![pair]));
        }
        return Ok(ty(Term::int(0), "list", vec![type_form(item, ctx)?]));
    }
    if let [item, dots] = items
        && triple(dots).is_some_and(|(head, _, _)| atom(head) == Some("..."))
    {
        return Ok(ty(
            Term::int(0),
            "nonempty_list",
            vec![type_form(item, ctx)?],
        ));
    }
    if items.iter().all(
        |item| matches!(item, Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]).is_some()),
    ) {
        let mut members = Vec::with_capacity(items.len());
        for item in items {
            if let Some(pair) = keyword_pair(item, ctx)? {
                members.push(pair);
            }
        }
        return Ok(ty(
            Term::int(0),
            "list",
            vec![ty(Term::int(0), "union", members)],
        ));
    }
    unsupported("a multi-element list type")
}

fn keyword_pair(item: &Term, ctx: &mut TypeContext<'_>) -> Expanded<Option<Term>> {
    let Term::Tuple(pair) = item else {
        return Ok(None);
    };
    let [Term::Atom(key), value] = pair.as_slice() else {
        return Ok(None);
    };
    Ok(Some(ty(
        Term::int(0),
        "tuple",
        vec![atom_node(Term::int(0), key), type_form(value, ctx)?],
    )))
}

fn fun_type(pos: Term, params: &Term, ret: &Term, ctx: &mut TypeContext<'_>) -> Expanded<Term> {
    let Some(params) = list(params) else {
        return unsupported("a function type without parameter list");
    };
    let input = if let [dots] = params
        && triple(dots).is_some_and(|(head, _, _)| atom(head) == Some("..."))
    {
        ty(pos.clone(), "any", vec![])
    } else {
        ty(pos.clone(), "product", types(params, ctx)?)
    };
    Ok(ty(pos, "fun", vec![input, type_form(ret, ctx)?]))
}

fn bare_type(name: &str, pos: Term, ctx: &mut TypeContext<'_>) -> Expanded<Term> {
    if name == "_" {
        return Ok(Term::tuple(vec![Term::atom("var"), pos, Term::atom("_")]));
    }
    if name == "__MODULE__" {
        let Some(module) = ctx.env.module.as_deref() else {
            return unsupported("__MODULE__ outside a module");
        };
        return Ok(atom_node(pos, module));
    }
    if ctx.vars.contains(name) {
        return Ok(Term::tuple(vec![Term::atom("var"), pos, Term::atom(name)]));
    }
    if let Some(built) = builtin_zero_arity(pos.clone(), name) {
        return Ok(built);
    }
    if ctx.allow_pending_bare {
        ctx.pending_bare.push(name.to_owned());
        return Ok(Term::tuple(vec![
            Term::atom("user_type"),
            pos,
            Term::atom(name),
            Term::list(vec![]),
        ]));
    }
    unsupported(format!("type {name} in a specification"))
}

fn call_type(
    name: &str,
    args: &[Term],
    pos: Term,
    form: &Term,
    ctx: &mut TypeContext<'_>,
) -> Expanded<Term> {
    match (name, args) {
        ("__aliases__", _) => {
            let module = resolve_module(form, ctx.env)?;
            Ok(atom_node(pos, &module))
        }
        ("__MODULE__", []) => {
            let Some(module) = ctx.env.module.as_deref() else {
                return unsupported("__MODULE__ outside a module");
            };
            Ok(atom_node(pos, module))
        }
        ("{}", items) => Ok(ty(pos, "tuple", types(items, ctx)?)),
        ("%", [struct_mod, map_form]) => struct_type(pos, struct_mod, map_form, ctx),
        ("%{}", items) => {
            let fields = items
                .iter()
                .map(|item| map_field(item, ctx))
                .collect::<Expanded<_>>()?;
            Ok(ty(pos, "map", fields))
        }
        ("|", [left, right]) => {
            let mut members = Vec::new();
            union_members(left, &mut members, ctx)?;
            union_members(right, &mut members, ctx)?;
            Ok(ty(pos, "union", members))
        }
        ("::", [var, rhs]) => {
            let Some((name @ Term::Atom(_), meta, Term::Atom(_))) = triple(var) else {
                return unsupported("a type annotation without a variable");
            };
            let var = Term::tuple(vec![Term::atom("var"), annotation(meta)?, name.clone()]);
            Ok(Term::tuple(vec![
                Term::atom("ann_type"),
                pos,
                Term::list(vec![var, type_form(rhs, ctx)?]),
            ]))
        }
        ("..", [left, right]) => Ok(ty(
            pos,
            "range",
            vec![type_form(left, ctx)?, type_form(right, ctx)?],
        )),
        ("-", [n @ Term::Integer(_)]) => Ok(Term::tuple(vec![
            Term::atom("op"),
            pos,
            Term::atom("-"),
            Term::tuple(vec![Term::atom("integer"), Term::int(0), n.clone()]),
        ])),
        ("+", [n @ Term::Integer(_)]) => Ok(Term::tuple(vec![
            Term::atom("integer"),
            Term::int(0),
            n.clone(),
        ])),
        ("<<>>", segments) => bitstring_type(pos, segments, ctx),
        (name, []) => {
            if let Some(built) = builtin_zero_arity(pos.clone(), name) {
                Ok(built)
            } else {
                Ok(Term::tuple(vec![
                    Term::atom("user_type"),
                    pos,
                    Term::atom(name),
                    Term::list(vec![]),
                ]))
            }
        }
        ("list" | "nonempty_list", [item]) => Ok(ty(pos, name, vec![type_form(item, ctx)?])),
        (
            "maybe_improper_list" | "nonempty_improper_list" | "nonempty_maybe_improper_list",
            [t1, t2],
        ) => Ok(ty(
            pos,
            name,
            vec![type_form(t1, ctx)?, type_form(t2, ctx)?],
        )),
        ("keyword" | "as_boolean", [item]) => {
            Ok(elixir_remote(pos, name, vec![type_form(item, ctx)?]))
        }
        (name, args) => Ok(Term::tuple(vec![
            Term::atom("user_type"),
            pos,
            Term::atom(name),
            Term::list(types(args, ctx)?),
        ])),
    }
}

fn builtin_zero_arity(pos: Term, name: &str) -> Option<Term> {
    match name {
        "any"
        | "arity"
        | "atom"
        | "binary"
        | "bitstring"
        | "boolean"
        | "byte"
        | "char"
        | "dynamic"
        | "float"
        | "fun"
        | "identifier"
        | "integer"
        | "iodata"
        | "iolist"
        | "list"
        | "maybe_improper_list"
        | "mfa"
        | "module"
        | "neg_integer"
        | "no_return"
        | "node"
        | "non_neg_integer"
        | "none"
        | "nonempty_list"
        | "nonempty_maybe_improper_list"
        | "nonempty_string"
        | "number"
        | "pid"
        | "port"
        | "pos_integer"
        | "reference"
        | "string"
        | "term"
        | "timeout" => Some(ty(pos, name, vec![])),
        "function" => Some(ty(pos, "fun", vec![])),
        "map" | "tuple" => Some(Term::tuple(vec![
            Term::atom("type"),
            pos,
            Term::atom(name),
            Term::atom("any"),
        ])),
        "charlist" | "nonempty_charlist" | "keyword" | "struct" => {
            Some(elixir_remote(pos, name, vec![]))
        }
        _ => None,
    }
}

fn elixir_remote(pos: Term, name: &str, args: Vec<Term>) -> Term {
    Term::tuple(vec![
        Term::atom("remote_type"),
        pos,
        Term::list(vec![
            atom_node(Term::int(0), "elixir"),
            atom_node(Term::int(0), name),
            Term::list(args),
        ]),
    ])
}

fn struct_type(
    pos: Term,
    struct_mod: &Term,
    map_form: &Term,
    ctx: &mut TypeContext<'_>,
) -> Expanded<Term> {
    let Some((Term::Atom(map_op), _, map_args)) = triple(map_form) else {
        return unsupported("a struct type without a map body");
    };
    let Some(items) = list(map_args).filter(|_| map_op == "%{}") else {
        return unsupported("a struct type without a map body");
    };
    let struct_value = if triple(struct_mod).is_some_and(|(h, _, _)| atom(h) == Some("_")) {
        ty(pos.clone(), "atom", vec![])
    } else {
        atom_node(pos.clone(), &resolve_module(struct_mod, ctx.env)?)
    };
    let mut fields = Vec::with_capacity(items.len() + 1);
    fields.push(ty(
        pos.clone(),
        "map_field_exact",
        vec![atom_node(pos.clone(), "__struct__"), struct_value],
    ));
    for item in items {
        fields.push(map_field(item, ctx)?);
    }
    Ok(ty(pos, "map", fields))
}

fn bitstring_type(pos: Term, segments: &[Term], ctx: &mut TypeContext<'_>) -> Expanded<Term> {
    let int_zero = || Term::tuple(vec![Term::atom("integer"), Term::int(0), Term::int(0)]);
    let mut base = int_zero();
    let mut unit = int_zero();
    for segment in segments {
        let Some((Term::Atom(op), _, parts)) = triple(segment) else {
            return unsupported("a bitstring type segment");
        };
        let Some([_, spec]) = list(parts).filter(|_| op == "::") else {
            return unsupported("a bitstring type segment");
        };
        if let Some((Term::Atom(star), _, mul)) = triple(spec)
            && star == "*"
            && let Some([_, u]) = list(mul)
        {
            unit = type_form(u, ctx)?;
        } else {
            base = type_form(spec, ctx)?;
        }
    }
    Ok(ty(pos, "binary", vec![base, unit]))
}

fn map_field(form: &Term, ctx: &mut TypeContext<'_>) -> Expanded<Term> {
    let Term::Tuple(pair) = form else {
        return unsupported("a map type field without a key-value pair");
    };
    let [key, value] = pair.as_slice() else {
        return unsupported("a map type field without a key-value pair");
    };
    if let Some((Term::Atom(mode), meta, terms)) = triple(key)
        && matches!(mode.as_str(), "optional" | "required")
        && let Some([inner]) = list(terms)
    {
        let field = if mode == "optional" {
            "map_field_assoc"
        } else {
            "map_field_exact"
        };
        return Ok(ty(
            annotation(meta)?,
            field,
            vec![type_form(inner, ctx)?, type_form(value, ctx)?],
        ));
    }
    Ok(ty(
        Term::int(0),
        "map_field_exact",
        vec![type_form(key, ctx)?, type_form(value, ctx)?],
    ))
}

fn union_members(form: &Term, members: &mut Vec<Term>, ctx: &mut TypeContext<'_>) -> Expanded<()> {
    if let Some((Term::Atom(name), _, parts)) = triple(form)
        && name == "|"
        && let Some([left, right]) = list(parts)
    {
        union_members(left, members, ctx)?;
        union_members(right, members, ctx)?;
    } else {
        members.push(type_form(form, ctx)?);
    }
    Ok(())
}

fn resolve_module(target: &Term, e: &Env) -> Expanded<String> {
    if let Term::Atom(module) = target {
        return Ok(module.clone());
    }
    if let Some((Term::Atom(name), _, _)) = triple(target)
        && name == "__MODULE__"
    {
        return e
            .module
            .clone()
            .ok_or_else(|| crate::Stop::Unsupported("__MODULE__ outside a module".into()));
    }
    if let Some((Term::Atom(aliases), alias_meta, parts)) = triple(target)
        && aliases == "__aliases__"
        && let Some(parts) = list(parts)
    {
        let mut resolved = parts.to_vec();
        if let Some(first) = resolved.first()
            && triple(first).is_some_and(|(h, _, _)| atom(h) == Some("__MODULE__"))
        {
            let Some(current) = e.module.as_deref() else {
                return unsupported("__MODULE__ outside a module");
            };
            resolved[0] = Term::atom(current);
        }
        let module = match dispatch::expand_or_concat(alias_meta, &resolved, e)? {
            Alias::Module(module) => module,
            Alias::Concat(..) => {
                return unsupported("a type module named by an alias that is not all atoms");
            }
        };
        crate::lexical::alias_reference(&module, e);
        return Ok(module);
    }
    if let Some((Term::Atom(at), _, args)) = triple(target)
        && at == "@"
        && let Some([attr_node]) = list(args)
        && let Some((Term::Atom(attr_name), _, Term::Atom(_))) = triple(attr_node)
        && let Some(Term::Atom(module)) = e.attributes.borrow_mut().read(attr_name)
    {
        return Ok(module);
    }
    unsupported("a type module named by an expression")
}
