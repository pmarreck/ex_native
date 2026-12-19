//! Preserve the directory as a receiver parameter rather than erasing
//! its identity in the layout of the entire {:via, directory, key} tuple.
use super::variable;
use super::{Lowering, Term, atom, list, module_name, triple};
use crate::diagnostic::Span;
use crate::wire::{Expr, Node};
use std::collections::BTreeMap;

pub(super) fn via_fields(args: &[Term]) -> Option<(&Term, &[Term])> {
    let [arg] = args else { return None };
    let (head, meta, fields) = triple(arg)?;
    let fields = list(fields)?;
    let [tag, _, _] = fields else { return None };
    (atom(head) == Some("{}") && atom(tag) == Some("via")).then_some((meta, fields))
}

pub(super) fn call(
    module: &str,
    name: &str,
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    if !refs.exports.defines_module(module)
        && let Some(tuple) = registration(module, name, args)
        && let Some(directory) = variable(tuple).and_then(|v| refs.directories.get(&v))
    {
        // The evaluated key belongs to the original tuple. Rebuild only
        // the registration operand, keeping the callback argument and
        // timeout in their original evaluation positions.
        let meta = Term::list(vec![]);
        let selector = Term::call(
            Term::atom("."),
            meta.clone(),
            Term::list(vec![Term::atom("erlang"), Term::atom("element")]),
        );
        let key = Term::call(
            selector,
            meta.clone(),
            Term::list(vec![Term::int(3), tuple.clone()]),
        );
        let address = Term::call(
            Term::atom("{}"),
            meta,
            Term::list(vec![Term::atom("via"), directory.clone(), key]),
        );
        let mut rewritten = args.to_vec();
        if module == "gen_server" {
            rewritten[0] = address;
        } else if let Term::List { items, .. } = &mut rewritten[2] {
            let Some(pair) = items
                .iter_mut()
                .find(|term| matches!(super::tuple(term),[key,_] if atom(key)==Some("name")))
            else {
                return Err("missing registration option".into());
            };
            *pair = Term::tuple(vec![Term::atom("name"), address]);
        } else {
            return Err("expected registration options".into());
        }
        return call(module, name, &rewritten, id, span, refs);
    }
    refs.report.exception_message |=
        module == "Elixir.Exception" && name == "message" && args.len() == 1;
    refs.report.unicode_conversion |= super::helpers::unicode(module, name, args.len());
    super::helpers::request(&mut refs.report, module, name, args.len());
    refs.report
        .calls
        .insert((span.line as usize, span.column as usize, module.to_owned()));
    if !refs.exports.defines_module(module)
        && let Some(input) = registration(module, name, args)
        && let Some((_, fields)) = via_fields(std::slice::from_ref(input))
    {
        refs.report
            .helpers
            .insert(super::helpers::Helper::ServerReport);
        if let Some(provider) = atom(&fields[1]) {
            refs.report.linked_modules.insert(provider.to_owned());
        }
    }
    if !refs.exports.defines_module(module)
        && let Some(operation) = directory_operation(module, name, args.len())
        && let Some((first, rest)) = args.split_first()
    {
        if let Some((_, fields)) = via_fields(std::slice::from_ref(first)) {
            return directory_call(
                operation,
                (&fields[1], &fields[2]),
                rest,
                false,
                id,
                span,
                refs,
            );
        }
        if let Some(version) = variable(first)
            && let Some(directory) = refs.directories.get(&version).cloned()
        {
            return directory_call(operation, (&directory, first), rest, true, id, span, refs);
        }
    }
    Ok(Node::Call {
        module: Some(module_name(module).into()),
        name: name.into(),
        args: refs.operands(args, id, span)?,
    })
}

pub(super) fn directory_operation(module: &str, name: &str, arity: usize) -> Option<&'static str> {
    match (module, name, arity) {
        ("Elixir.GenServer", "whereis", 1) => Some("resolve"),
        ("Elixir.GenServer", "call", 2 | 3) => Some("call"),
        ("gen_server", "call", 2 | 3) => Some("erlang_call"),
        ("gen_server", "send_request", 2 | 4) => Some("send_request"),
        ("Elixir.GenServer", "stop", 1..=3) => Some("stop"),
        ("gen_server", "stop", 1 | 3) => Some("erlang_stop"),
        ("Elixir.GenServer" | "gen_server", "cast", 2) => Some("cast"),
        _ => None,
    }
}

fn directory_call(
    operation: &str,
    (directory, key): (&Term, &Term),
    rest: &[Term],
    bound: bool,
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    if let Some(provider) = atom(directory) {
        refs.report.linked_modules.insert(provider.to_owned());
    }
    refs.report
        .helpers
        .insert(super::helpers::Helper::ServerReport);
    let mut args = refs.operands([directory, key].into_iter().chain(rest), id, span)?;
    if bound {
        let saved = args.remove(1);
        let index = Expr {
            id: format!("{id}.index"),
            span: span.clone(),
            node: Node::Integer {
                decimal: "3".into(),
            },
        };
        args.insert(
            1,
            Expr {
                id: format!("{id}.key"),
                span: span.clone(),
                node: Node::Call {
                    module: Some("erlang".into()),
                    name: "element".into(),
                    args: vec![index, saved],
                },
            },
        );
    }
    Ok(Node::Call {
        module: Some("ExNative.Native.ServerDirectory".into()),
        name: operation.into(),
        args,
    })
}

// Variables have unique versions within a clause. Only carry a receiver
// we can read again without evaluating an expression twice. The key
// itself always comes from the saved tuple, even if it had effects.
pub(super) fn bind<'a, T: Clone>(
    names: &mut BTreeMap<u32, T>,
    left: &Term,
    right: &'a Term,
    project: impl FnOnce(&'a Term, &'a Term) -> T,
) {
    let Some(version) = variable(left) else {
        return;
    };
    let value = if let Some((_, fields)) = via_fields(std::slice::from_ref(right))
        && (atom(&fields[1]).is_some() || variable(&fields[1]).is_some())
    {
        Some(project(right, &fields[1]))
    } else {
        variable(right).and_then(|v| names.get(&v).cloned())
    };
    if let Some(value) = value {
        names.insert(version, value);
    }
}

pub(super) fn registration<'a>(module: &str, name: &str, args: &'a [Term]) -> Option<&'a Term> {
    let tuple = match (module, name, args) {
        ("Elixir.GenServer", "start" | "start_link", [_, _, opts]) => {
            exnative_expander::meta::get(opts, "name")?
        }
        ("gen_server", "start" | "start_link" | "start_monitor", [tuple, _, _, _]) => tuple,
        _ => return None,
    };
    Some(tuple)
}
