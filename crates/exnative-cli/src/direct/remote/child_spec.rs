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
        [module, arg] => module_operand(module, refs).map(|m| (m, arg.clone())),
        _ => match variable(child).and_then(|v| refs.child_modules.get(&v)) {
            Some(ChildTarget::Pair(module)) => Some((
                module.clone(),
                call("erlang", "element", vec![Term::int(2), child.clone()]),
            )),
            Some(ChildTarget::Module(module)) => Some((module.clone(), Term::list(vec![]))),
            None => atom(child).map(|_| (child.clone(), Term::list(vec![]))),
        },
    };
    if let Some((module, arg)) = target {
        // Call the error helper with all the original arguments. Evaluating
        // those expressions precedes checking for the missing callback.
        let operation = match atom(&module) {
            Some(name) => match refs.exports.exports_function(name, "child_spec", 1) {
                Some(false) => "missing_callback",
                None if name.starts_with("Elixir.") && !refs.exports.defines_module(name) => {
                    "missing_module"
                }
                _ => "from_module",
            },
            None => "from_module",
        };
        return Some(helper(refs, operation, vec![module, arg, options.clone()]));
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

#[derive(Clone)]
pub(in crate::direct) enum ChildTarget {
    Module(Term),
    Pair(Term),
}

fn module_operand(value: &Term, refs: &Lowering) -> Option<Term> {
    if atom(value).is_some() {
        return Some(value.clone());
    }
    match refs.child_modules.get(&variable(value)?) {
        Some(ChildTarget::Module(module)) => Some(module.clone()),
        Some(ChildTarget::Pair(_)) => None,
        None => Some(value.clone()),
    }
}

// A saved atom is inert. Read a pair's argument from the original binding
// so its effects execute exactly once, before any override expressions.
pub(in crate::direct) fn bind_child(left: &Term, right: &Term, refs: &mut Lowering) {
    let Some(v) = variable(left) else { return };
    let target = match tuple(right) {
        [module, _] => module_operand(module, refs).map(ChildTarget::Pair),
        _ if atom(right).is_some() => Some(ChildTarget::Module(right.clone())),
        _ => variable(right)
            .and_then(|v| refs.child_modules.get(&v))
            .cloned(),
    };
    if let Some(target) = target {
        refs.child_modules.insert(v, target);
    }
}

// Evaluate child arguments and options before calling any child module.
// Capturing known functions keeps each callback available after the list
// takes on a common storage layout.
pub(super) fn prepare_init(args: &[Term], refs: &Lowering) -> Option<Term> {
    const HELPER: &str = "Elixir.ExNative.Native.Supervisor";
    let [children, options] = args else {
        return None;
    };
    let unary =
        |name: &str, args| Term::call(Term::atom(name), Term::list(vec![]), Term::list(args));
    let mut prepared = Vec::new();
    let mut callbacks = false;
    for child in list(children)? {
        let (module, function, arg) = match tuple(child) {
            [Term::Atom(module), arg] => (module.as_str(), "child_spec", arg.clone()),
            _ if let Some(module) = atom(child) => (module, "child_spec", Term::list(vec![])),
            _ if let Some((op, _, items)) = triple(child)
                && (atom(op) == Some("%{}")
                    || atom(op) == Some("{}") && list(items)?.len() == 6) =>
            {
                (HELPER, "prepared", child.clone())
            }
            _ => return None,
        };
        if function == "child_spec" {
            if refs.exports.exports_function(module, function, 1) != Some(true) {
                return None;
            }
            callbacks = true;
        }
        let capture = unary(
            "&",
            vec![unary(
                "/",
                vec![call(module, function, vec![]), Term::int(1)],
            )],
        );
        prepared.push(Term::tuple(vec![capture, arg]));
    }
    callbacks.then(|| {
        call(
            HELPER,
            "init_prepared",
            vec![Term::list(prepared), options.clone()],
        )
    })
}
