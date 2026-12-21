//! Ordinary guarded functions keep dispatch in the usual type analysis.
//! Only a matching implementation receives the original arguments.
use super::contract::Contract;
use crate::meta;
use exnative_syntax::term::Term;
use std::collections::BTreeMap;

const BUILTINS: &[(&str, &str)] = &[
    ("Atom", "is_atom"),
    ("BitString", "is_bitstring"),
    ("Float", "is_float"),
    ("Function", "is_function"),
    ("Integer", "is_integer"),
    ("List", "is_list"),
    ("Map", "is_map"),
    ("PID", "is_pid"),
    ("Port", "is_port"),
    ("Reference", "is_reference"),
    ("Tuple", "is_tuple"),
];

pub(super) fn generate(contract: &Contract, targets: &BTreeMap<&str, &str>) -> Term {
    let m = meta::prepend(&contract.meta, "generated", Term::atom("true"));
    let call = |name: &str, args| Term::call(Term::atom(name), m.clone(), Term::list(args));
    let remote = |module: &str, name: &str, args| {
        Term::call(
            call(".", vec![Term::atom(module), Term::atom(name)]),
            m.clone(),
            Term::list(args),
        )
    };
    let var = |name: &str| Term::call(Term::atom(name), m.clone(), Term::atom("nil"));
    let mut forms = Vec::new();
    // Register real callbacks so behaviour_info/1 and compile-time
    // behaviour queries see exactly the declared signature set.
    for (name, arity) in &contract.callbacks {
        let call = |name: &str, args| {
            Term::call(Term::atom(name), contract.meta.clone(), Term::list(args))
        };
        let term = call("term", vec![]);
        let signature = call("::", vec![call(name, vec![term.clone(); *arity]), term]);
        forms.push(call("@", vec![call("callback", vec![signature])]));
    }
    let mut define = |head: Term, body: Term| {
        forms.push(call("def", vec![head, Term::keywords(vec![("do", body)])]))
    };
    let functions = Term::list(
        contract
            .callbacks
            .iter()
            .map(|(name, n)| Term::tuple(vec![Term::atom(name), Term::int(*n as i64)]))
            .collect(),
    );
    for (key, value) in [
        ("module", Term::atom(&contract.name)),
        ("functions", functions),
        ("impls", Term::atom("not_consolidated")),
        ("consolidated?", Term::atom("false")),
    ] {
        define(call("__protocol__", vec![Term::atom(key)]), value);
    }
    let any = targets.get("Any").copied().filter(|_| contract.fallback);
    let structure = |tag| {
        call(
            "%{}",
            vec![Term::tuple(vec![Term::atom("__struct__"), tag])],
        )
    };
    for (name, arity) in contract
        .callbacks
        .iter()
        .map(|(n, a)| (n.as_str(), *a))
        .chain([("impl_for", 1), ("impl_for!", 1)])
    {
        let args: Vec<_> = (0..arity).map(|n| var(&format!("arg{n}"))).collect();
        let value = args[0].clone();
        let mut clause =
            |pattern: Option<Term>, guard: Option<Term>, implementation: Option<&str>| {
                let mut params = args.clone();
                if let Some(pattern) = pattern {
                    params[0] = call("=", vec![pattern, value.clone()]);
                }
                let mut head = call(name, params);
                if let Some(guard) = guard {
                    head = call("when", vec![head, guard]);
                }
                let body = match (name, implementation) {
                    ("impl_for" | "impl_for!", Some(module)) => Term::atom(module),
                    ("impl_for", None) => Term::atom("nil"),
                    (_, Some(module)) => remote(module, name, args.clone()),
                    (_, None) => {
                        let fields = Term::keywords(vec![
                            ("protocol", Term::atom(&contract.name)),
                            ("value", value.clone()),
                        ]);
                        let exception = call(
                            "%",
                            vec![
                                Term::atom("Elixir.Protocol.UndefinedError"),
                                Term::call(Term::atom("%{}"), m.clone(), fields),
                            ],
                        );
                        remote("erlang", "error", vec![exception])
                    }
                };
                define(head, body);
            };
        // Unconsolidated protocols look up the implementation module by
        // name. A tag :Parcel and a tag Parcel both select P.Parcel.
        // Preserve the original map and tag passed to the callback.
        // This also applies to maps tagged with a built-in type name.
        for (&suffix, &module) in targets {
            if !suffix.starts_with("Elixir.") {
                clause(Some(structure(Term::atom(suffix))), None, Some(module));
            }
            let qualified = format!("Elixir.{suffix}");
            clause(Some(structure(Term::atom(&qualified))), None, Some(module));
        }
        // A struct without its own implementation falls back to Any or
        // raises, even when the protocol also implements Map.
        if targets.contains_key("Map") {
            let tag = var("struct_tag");
            clause(
                Some(structure(tag.clone())),
                Some(remote("erlang", "is_atom", vec![tag])),
                any,
            );
        }
        for &(target, test) in BUILTINS {
            if let Some(module) = targets.get(target) {
                clause(
                    None,
                    Some(remote("erlang", test, vec![value.clone()])),
                    Some(module),
                );
            }
        }
        clause(None, None, any);
    }
    call("__block__", forms)
}
