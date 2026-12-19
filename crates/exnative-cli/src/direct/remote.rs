//! Preserve the directory as a receiver parameter rather than erasing
//! its identity in the layout of the entire {:via, directory, key} tuple.
use super::{Lowering, Term, atom, list, module_name, triple};
use super::{expression, variable};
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
    refs.report.exception_message |=
        module == "Elixir.Exception" && name == "message" && args.len() == 1;
    refs.report.unicode_conversion |= super::helpers::unicode(module, name, args.len());
    super::helpers::request(&mut refs.report, module, name, args.len());
    refs.report
        .calls
        .insert((span.line as usize, span.column as usize, module.to_owned()));
    let lookup =
        module == "Elixir.GenServer" && name == "whereis" && !refs.exports.defines_module(module);
    if lookup
        && let [tuple] = args
        && let Some(version) = variable(tuple)
        && let Some(directory) = refs.directories.get(&version).cloned()
    {
        return bound_lookup(directory, tuple, id, span, refs);
    }
    let (target, name, args) = if lookup && let Some((_, fields)) = via_fields(args) {
        if let Some(provider) = atom(&fields[1]) {
            refs.report.linked_modules.insert(provider.to_owned());
        }
        ("ExNative.Native.ServerDirectory", "resolve", &fields[1..])
    } else {
        (module_name(module), name, args)
    };
    Ok(Node::Call {
        module: Some(target.into()),
        name: name.into(),
        args: refs.operands(args, id, span)?,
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

fn bound_lookup(
    module: Term,
    tuple: &Term,
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    if let Some(provider) = atom(&module) {
        refs.report.linked_modules.insert(provider.to_owned());
    }
    let directory = expression(&module, format!("{id}.directory"), span, refs)?;
    let index = Expr {
        id: format!("{id}.index"),
        span: span.clone(),
        node: Node::Integer {
            decimal: "3".into(),
        },
    };
    let saved = expression(tuple, format!("{id}.tuple"), span, refs)?;
    let key = Expr {
        id: format!("{id}.key"),
        span: span.clone(),
        node: Node::Call {
            module: Some("erlang".into()),
            name: "element".into(),
            args: vec![index, saved],
        },
    };
    Ok(Node::Call {
        module: Some("ExNative.Native.ServerDirectory".into()),
        name: "resolve".into(),
        args: vec![directory, key],
    })
}
