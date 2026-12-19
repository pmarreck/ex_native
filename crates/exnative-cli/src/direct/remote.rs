//! Preserve the directory as a receiver parameter rather than erasing
//! its identity in the layout of the entire {:via, directory, key} tuple.
use super::{Lowering, Term, atom, list, module_name, triple};
use crate::diagnostic::Span;
use crate::wire::Node;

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
    let (target, name, args) = if module == "Elixir.GenServer"
        && name == "whereis"
        && !refs.exports.defines_module(module)
        && let Some((_, fields)) = via_fields(args)
    {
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
