//! Preserve a child map's known fields across literal overrides. A
//! computed list still runs through the source implementation.
use super::super::{tuple, variable};
use super::{Lowering, Term, atom, list, triple};

fn call(module: &str, name: &str, args: Vec<Term>) -> Term {
    let meta = Term::list(vec![]);
    let head = Term::call(
        Term::atom("."),
        meta.clone(),
        Term::list(vec![Term::atom(module), Term::atom(name)]),
    );
    Term::call(head, meta, Term::list(args))
}

pub(super) fn specialize(args: &[Term], refs: &mut Lowering) -> Option<Term> {
    let [child, options] = args else { return None };
    const HELPER: &str = "Elixir.ExNative.Native.Supervisor";
    let helper = |refs: &mut Lowering, name, args| {
        refs.report
            .helpers
            .insert(super::super::helpers::Helper::Supervisor);
        call(HELPER, name, args)
    };
    // Evaluate the argument and all override values before invoking
    // child_spec/1. Keep the receiver separate from the argument tuple.
    let target = match tuple(child) {
        [module, arg] if atom(module).is_some() || variable(module).is_some() => {
            Some((module.clone(), arg.clone()))
        }
        _ if let Some(module) = variable(child).and_then(|v| refs.child_modules.get(&v)) => Some((
            module.clone(),
            call("erlang", "element", vec![Term::int(2), child.clone()]),
        )),
        _ => atom(child).map(|_| (child.clone(), Term::list(vec![]))),
    };
    if let Some((module, arg)) = target {
        return Some(helper(
            refs,
            "from_module",
            vec![module, arg, options.clone()],
        ));
    }
    let (head, meta, fields) = triple(child)?;
    if atom(head)? != "%{}" {
        return None;
    }
    let mut entries = list(fields)?.to_vec();
    if !entries.iter().all(|entry| tuple(entry).len() == 2) {
        return None;
    }
    for option in list(options)? {
        let [key, _] = tuple(option) else {
            return None;
        };
        match atom(key)? {
            "id" | "start" | "restart" | "shutdown" | "type" | "modules" | "significant" => {
                entries.push(option.clone());
            }
            _ => {
                return Some(helper(
                    refs,
                    "invalid_key",
                    vec![child.clone(), options.clone(), key.clone()],
                ));
            }
        }
    }
    Some(Term::call(head.clone(), meta.clone(), Term::list(entries)))
}

// Use the bound tuple's second element. Replaying the original argument
// would evaluate its effects twice and in the wrong position.
pub(in crate::direct) fn bind_child(left: &Term, right: &Term, refs: &mut Lowering) {
    let Some(v) = variable(left) else { return };
    if let [module, _] = tuple(right)
        && (atom(module).is_some() || variable(module).is_some())
    {
        refs.child_modules.insert(v, module.clone());
    } else if let Some(module) = variable(right)
        .and_then(|v| refs.child_modules.get(&v))
        .cloned()
    {
        refs.child_modules.insert(v, module);
    }
}
