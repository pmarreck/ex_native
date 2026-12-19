//! Preserve a child map's known fields across literal overrides. A
//! computed list still runs through the source implementation.
use super::super::tuple;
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
        [module @ Term::Atom(_), arg] => Some((module, arg.clone())),
        _ => atom(child).map(|_| (child, Term::list(vec![]))),
    };
    if let Some((module, arg)) = target {
        return Some(helper(
            refs,
            "from_module",
            vec![module.clone(), arg, options.clone()],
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
