//! Protocol roles start at the destination call. Resolve them through
//! the same return graph as addresses and server callbacks, so returning
//! a tuple to a data-only caller does not mark that caller's arguments.
use super::returns::Role;
use super::{BTreeMap, Term, atom, list, triple, variable};

fn input<'a>(module: &str, function: &str, args: &'a [Term]) -> Option<(Role, &'a Term)> {
    match (module, function, args) {
        ("io", "request", [q] | [_, q]) => Some((Role::Request, q)),
        ("io", "requests", [qs] | [_, qs]) => Some((Role::Batch, qs)),
        ("Elixir.Registry", "dispatch", [_, _, q] | [_, _, q, _]) => Some((Role::Registry, q)),
        _ => None,
    }
}

pub(super) fn usage<'a>(
    module: &str,
    name: &str,
    args: &'a [Term],
    specs: &BTreeMap<u32, (&'a Term, &'a Term)>,
    exports: &super::super::exports::Exports,
) -> Option<(Role, &'a Term)> {
    if !matches!(
        module,
        "io" | "Elixir.Registry" | "Elixir.Kernel" | "erlang"
    ) {
        return None;
    }
    if exports.defines_module(module) {
        return None;
    }
    if let ("Elixir.Kernel" | "erlang", "apply", [owner, method, values]) = (module, name, args) {
        let target = atom(owner)?;
        if exports.defines_module(target) {
            return None;
        }
        let arguments = variable(values)
            .and_then(|v| specs.get(&v))
            .map(|(_, rhs)| *rhs)
            .unwrap_or(values);
        return input(target, atom(method)?, list(arguments)?);
    }
    input(module, name, args)
}

// Only the final three fields of a matching tuple are callback data.
// The selector specializes code but is never a module reference.
pub(super) fn fields(term: &Term) -> Option<(Role, &Term, &[Term])> {
    let (op, meta, args) = triple(term)?;
    if atom(op) != Some("{}") {
        return None;
    }
    let fields = list(args)?;
    let protocol = match fields.len() {
        5 | 6 if atom(&fields[0]) == Some("get_until") => Role::Request,
        3 => Role::Registry,
        _ => return None,
    };
    Some((protocol, meta, fields))
}

#[cfg(test)]
mod tests;
