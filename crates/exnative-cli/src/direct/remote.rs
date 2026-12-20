//! Preserve the directory as a receiver parameter rather than erasing
//! its identity in the layout of the entire {:via, directory, key} tuple.
use super::variable;
use super::{Lowering, Term, atom, list, triple};
use crate::diagnostic::Span;
use crate::wire::Node;
use std::collections::BTreeMap;
mod child_spec;
pub(super) use child_spec::{ChildTarget, bind_child};

#[derive(Clone)]
pub(super) enum Directory {
    Global,
    Via(Term),
}

fn global_key(term: &Term) -> Option<&Term> {
    match super::tuple(term) {
        [tag, key] if atom(tag) == Some("global") => Some(key),
        _ => None,
    }
}

// A saved registration must use the evaluated key, including when the
// original expression has side effects. Rebuild only the address operand.
fn address(tuple: &Term, refs: &Lowering) -> Option<Term> {
    let meta = Term::list(vec![]);
    let global = || Term::atom("Elixir.ExNative.Native.GlobalDirectory");
    let (directory, key) = if let Some(key) = global_key(tuple) {
        (global(), key.clone())
    } else {
        let (directory, position) = match refs.directories.get(&variable(tuple)?)? {
            Directory::Via(directory) => (directory.clone(), 3),
            Directory::Global => (global(), 2),
        };
        let selector = Term::call(
            Term::atom("."),
            meta.clone(),
            Term::list(vec![Term::atom("erlang"), Term::atom("element")]),
        );
        let key = Term::call(
            selector,
            meta.clone(),
            Term::list(vec![Term::int(position), tuple.clone()]),
        );
        (directory, key)
    };
    Some(Term::call(
        Term::atom("{}"),
        meta,
        Term::list(vec![Term::atom("via"), directory, key]),
    ))
}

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
        && let Some(address) = address(tuple, refs)
    {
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
    // Both startup arities lower to the actor runtime. The ordinary
    // Supervisor source supplies init, child_spec and stop. Only link it
    // when one of those operations or a separate dependency needs it.
    if !matches!(
        (module, name, args.len()),
        ("Elixir.Supervisor", "start_link", 2 | 3)
    ) {
        refs.report.linked_modules.insert(module.to_owned());
    }
    refs.report
        .calls
        .insert((span.line as usize, span.column as usize, module.to_owned()));
    // Backend IDs omit the Elixir prefix. Preserve an explicit atom
    // when stripping the other module's prefix would change the call.
    let known =
        |atom: &str| refs.exports.defines_module(atom) || super::library::known_module(atom);
    if !known(module)
        && match module.strip_prefix("Elixir.") {
            Some(bare) => !bare.starts_with("Elixir.") && known(bare),
            None => known(&format!("Elixir.{module}")),
        }
    {
        let receiver = super::expressions::expression(
            &Term::atom(module),
            format!("{id}.receiver"),
            span,
            refs,
        )?;
        return Ok(Node::DynamicCall {
            receiver: Box::new(receiver),
            name: name.into(),
            arity: args.len(),
            args: refs.operands(args, id, span)?,
        });
    }
    if module == "Elixir.Supervisor"
        && name == "init"
        && !refs.exports.defines_module(module)
        && let Some(spec) = child_spec::prepare_init(args, refs)
    {
        return Ok(super::expressions::expression(&spec, id.to_owned(), span, refs)?.node);
    }
    if module == "Elixir.Supervisor"
        && name == "child_spec"
        && !refs.exports.defines_module(module)
        && let Some(spec) = child_spec::specialize(args, refs)
    {
        return Ok(super::expressions::expression(&spec, id.to_owned(), span, refs)?.node);
    }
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
        let saved = address(first, refs);
        let first = saved.as_ref().unwrap_or(first);
        if let Some((_, fields)) = via_fields(std::slice::from_ref(first)) {
            return directory_call(operation, (&fields[1], &fields[2]), rest, id, span, refs);
        }
    }
    Ok(Node::Call {
        module: Some(refs.exports.module_id(module).into_owned()),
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
    let args = refs.operands([directory, key].into_iter().chain(rest), id, span)?;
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
    project: impl FnOnce(&'a Term, Option<&'a Term>) -> T,
) {
    let Some(version) = variable(left) else {
        return;
    };
    let value = if let Some((_, fields)) = via_fields(std::slice::from_ref(right))
        && (atom(&fields[1]).is_some() || variable(&fields[1]).is_some())
    {
        Some(project(right, Some(&fields[1])))
    } else if global_key(right).is_some() {
        Some(project(right, None))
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
