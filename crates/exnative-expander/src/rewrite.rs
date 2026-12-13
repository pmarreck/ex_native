// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Copyright Ericsson AB 1998-2025. All Rights Reserved.
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_rewrite.erl and lib/elixir/src/elixir_utils.erl
// (guard_op/2), and from the guard tables of pinned Erlang/OTP's
// lib/stdlib/src/erl_internal.erl.

//! The calls Elixir writes as calls to Erlang: `inline` maps an Elixir
//! function to the Erlang function it is, `rewrite` turns an expanded
//! remote call into the call compiled, and `guard` does the same inside a
//! guard, where only Erlang's guard functions may be called.

use exnative_syntax::term::Term;

use exnative_syntax::term::Integer;

use crate::meta::{atom, is_number, list, negate, triple};
use crate::{Expanded, file_error, unsupported};

/// `elixir_rewrite:inline/3`: the Erlang module and function an Elixir
/// function is compiled to, or `None`.
pub fn inline(module: &str, function: &str, arity: usize) -> Option<(&'static str, &'static str)> {
    let short = module.strip_prefix("Elixir.")?;
    INLINE
        .iter()
        .find(|&&(m, f, a, _, _)| m == short && f == function && a == arity)
        .map(|&(_, _, _, erl_module, erl_function)| (erl_module, erl_function))
}

/// `elixir_rewrite:rewrite/5`: the expanded remote call `receiver.right(args)`
/// as Elixir compiles it.
pub fn rewrite(
    receiver: &Term,
    dot_meta: &Term,
    right: &str,
    meta: &Term,
    args: Vec<Term>,
) -> Term {
    match (atom(receiver), right, args.as_slice()) {
        (Some("Elixir.String.Chars"), "to_string", [arg]) if is_always_string(arg) => arg.clone(),
        (Some("erlang"), "+", [arg]) if is_number(arg) => arg.clone(),
        (Some("erlang"), "-", [arg]) if is_number(arg) => negate(arg),
        _ => {
            let (receiver, right, args) = inner_rewrite(receiver, right, args);
            remote(dot_meta, receiver, &right, meta, args)
        }
    }
}

/// `elixir_rewrite:guard/6`: the remote call in a guard, or the error
/// Elixir raises for a call a guard cannot make.
pub fn guard(
    receiver: &Term,
    dot_meta: &Term,
    right: &str,
    meta: &Term,
    args: Vec<Term>,
) -> Expanded<Term> {
    let erlang = Term::atom("erlang");
    match (atom(receiver), right, args.as_slice()) {
        (Some("Elixir.Kernel"), "is_map_key", [map, key]) => Ok(remote(
            dot_meta,
            erlang,
            "is_map_key",
            meta,
            vec![key.clone(), map.clone()],
        )),
        (Some("Elixir.Kernel"), "elem", [tuple, index]) => Ok(remote(
            dot_meta,
            erlang,
            "element",
            meta,
            vec![increment(meta, index)?, tuple.clone()],
        )),
        (Some("Elixir.Kernel"), "put_elem", [tuple, index, value]) => Ok(remote(
            dot_meta,
            erlang,
            "setelement",
            meta,
            vec![increment(meta, index)?, tuple.clone(), value.clone()],
        )),
        _ => {
            let arity = args.len();
            let (rewritten, rewritten_right, rewritten_args) = inner_rewrite(receiver, right, args);
            if atom(&rewritten) == Some("erlang")
                && allowed_guard(&rewritten_right, rewritten_args.len())
            {
                Ok(remote(
                    dot_meta,
                    erlang,
                    &rewritten_right,
                    meta,
                    rewritten_args,
                ))
            } else {
                file_error(
                    meta,
                    format!(
                        "invalid_guard {}.{right}/{arity}",
                        exnative_syntax::diff::elixir_like(receiver)
                    ),
                )
            }
        }
    }
}

/// `{{:., dot_meta, [receiver, right]}, meta, args}`.
pub fn remote(dot_meta: &Term, receiver: Term, right: &str, meta: &Term, args: Vec<Term>) -> Term {
    Term::call(
        Term::call(
            Term::atom("."),
            dot_meta.clone(),
            Term::list(vec![receiver, Term::atom(right)]),
        ),
        meta.clone(),
        Term::list(args),
    )
}

/// `inner_rewrite(ex_to_erl, ...)`: the calls whose arguments change too.
fn inner_rewrite(receiver: &Term, right: &str, args: Vec<Term>) -> (Term, String, Vec<Term>) {
    let erlang = || Term::atom("erlang");
    let short = || Term::list(vec![Term::atom("short")]);
    match (atom(receiver), right, args.as_slice()) {
        (Some("Elixir.Float"), "to_charlist", [arg]) => {
            (erlang(), "float_to_list".into(), vec![arg.clone(), short()])
        }
        (Some("Elixir.Float"), "to_string", [arg]) => (
            erlang(),
            "float_to_binary".into(),
            vec![arg.clone(), short()],
        ),
        (Some("Elixir.Port"), "monitor", [arg]) => (
            erlang(),
            "monitor".into(),
            vec![Term::atom("port"), arg.clone()],
        ),
        (Some("Elixir.Process"), "monitor", [arg]) => (
            erlang(),
            "monitor".into(),
            vec![Term::atom("process"), arg.clone()],
        ),
        (Some("Elixir.Process"), "monitor", [arg, opts]) => (
            erlang(),
            "monitor".into(),
            vec![Term::atom("process"), arg.clone(), opts.clone()],
        ),
        _ => (receiver.clone(), right.to_owned(), args),
    }
}

/// `increment/2`: an index plus one, folded when it is a number.
fn increment(meta: &Term, index: &Term) -> Expanded<Term> {
    match index {
        Term::Integer(Integer::Small(value)) if *value < i64::MAX => Ok(Term::int(value + 1)),
        Term::Float(value) => Ok(Term::Float(value + 1.0)),
        Term::Integer(_) => unsupported("a tuple index beyond 64 bits in a guard"),
        other => Ok(remote(
            meta,
            Term::atom("erlang"),
            "+",
            meta,
            vec![other.clone(), Term::int(1)],
        )),
    }
}

/// `is_always_string/1`: whether an argument of `String.Chars.to_string/1`
/// is known to be a string already.
fn is_always_string(arg: &Term) -> bool {
    if let Some((dot, _meta, _args)) = triple(arg)
        && let Some((Term::Atom(dot_name), _dot_meta, dot_args)) = triple(dot)
        && dot_name == "."
        && let Some([module, function]) = list(dot_args)
    {
        return matches!(
            (atom(module), atom(function)),
            (Some("Elixir.Enum"), Some("join" | "map_join"))
                | (Some("Elixir.Kernel"), Some("inspect"))
                | (Some("Elixir.Macro"), Some("to_string"))
                | (Some("Elixir.String.Chars"), Some("to_string"))
                | (Some("Elixir.Path"), Some("join"))
        );
    }
    matches!(arg, Term::Binary(_))
}

/// `allowed_guard/2`: Erlang's guard functions and operators, without
/// `is_record`.
fn allowed_guard(right: &str, arity: usize) -> bool {
    let listed = |table: &[(&str, usize)]| table.contains(&(right, arity));
    !(right == "is_record" && (arity == 2 || arity == 3))
        && (listed(GUARD_BIFS)
            || matches!((right, arity), ("andalso" | "orelse", 2))
            || listed(GUARD_OPERATORS))
}

/// `erl_internal:guard_bif/2`, with the type tests of `new_type_test/2`.
/// `expander-compare --erl-internal` checks it against pinned OTP's.
pub const GUARD_BIFS: &[(&str, usize)] = &[
    ("abs", 1),
    ("binary_part", 2),
    ("binary_part", 3),
    ("bit_size", 1),
    ("byte_size", 1),
    ("ceil", 1),
    ("element", 2),
    ("float", 1),
    ("floor", 1),
    ("hd", 1),
    ("is_map_key", 2),
    ("length", 1),
    ("map_size", 1),
    ("map_get", 2),
    ("max", 2),
    ("min", 2),
    ("node", 0),
    ("node", 1),
    ("round", 1),
    ("self", 0),
    ("size", 1),
    ("tl", 1),
    ("trunc", 1),
    ("tuple_size", 1),
    ("is_atom", 1),
    ("is_binary", 1),
    ("is_bitstring", 1),
    ("is_boolean", 1),
    ("is_float", 1),
    ("is_function", 1),
    ("is_function", 2),
    ("is_integer", 1),
    ("is_list", 1),
    ("is_map", 1),
    ("is_number", 1),
    ("is_pid", 1),
    ("is_port", 1),
    ("is_record", 2),
    ("is_record", 3),
    ("is_reference", 1),
    ("is_tuple", 1),
];

/// The operators `elixir_utils:guard_op/2` allows besides `andalso` and
/// `orelse`: those `erl_internal:op_type/2` calls arithmetic, comparison or
/// boolean. `expander-compare --erl-internal` checks it against pinned
/// OTP's.
pub const GUARD_OPERATORS: &[(&str, usize)] = &[
    ("+", 1),
    ("-", 1),
    ("*", 2),
    ("/", 2),
    ("+", 2),
    ("-", 2),
    ("bnot", 1),
    ("div", 2),
    ("rem", 2),
    ("band", 2),
    ("bor", 2),
    ("bxor", 2),
    ("bsl", 2),
    ("bsr", 2),
    ("not", 1),
    ("and", 2),
    ("or", 2),
    ("xor", 2),
    ("==", 2),
    ("/=", 2),
    ("=<", 2),
    ("<", 2),
    (">=", 2),
    (">", 2),
    ("=:=", 2),
    ("=/=", 2),
];

/// The calls whose arguments `elixir_rewrite`'s `?rewrite` rules change
/// (`inner_rewrite/3` handles each), as Elixir module, function and arity.
/// `expander-compare --rewrite-source` checks it against pinned Elixir's.
pub const REWRITTEN: &[(&str, &str, usize)] = &[
    ("Float", "to_charlist", 1),
    ("Float", "to_string", 1),
    ("Port", "monitor", 1),
    ("Process", "monitor", 1),
    ("Process", "monitor", 2),
];

/// `elixir_rewrite`'s `?inline` rules and the Bitwise operators and
/// Port.demonitor it writes out: Elixir module (without `Elixir.`),
/// function, arity, Erlang module, Erlang function.
/// `expander-compare --rewrite-source` checks it against pinned Elixir's.
pub const INLINE: &[(&str, &str, usize, &str, &str)] = &[
    ("Atom", "to_charlist", 1, "erlang", "atom_to_list"),
    ("Atom", "to_string", 1, "erlang", "atom_to_binary"),
    ("Bitwise", "bnot", 1, "erlang", "bnot"),
    ("Bitwise", "band", 2, "erlang", "band"),
    ("Bitwise", "bor", 2, "erlang", "bor"),
    ("Bitwise", "bxor", 2, "erlang", "bxor"),
    ("Bitwise", "bsl", 2, "erlang", "bsl"),
    ("Bitwise", "bsr", 2, "erlang", "bsr"),
    ("Function", "capture", 3, "erlang", "make_fun"),
    ("Function", "info", 1, "erlang", "fun_info"),
    ("Function", "info", 2, "erlang", "fun_info"),
    ("Integer", "to_charlist", 1, "erlang", "integer_to_list"),
    ("Integer", "to_charlist", 2, "erlang", "integer_to_list"),
    ("Integer", "to_string", 1, "erlang", "integer_to_binary"),
    ("Integer", "to_string", 2, "erlang", "integer_to_binary"),
    ("IO", "iodata_length", 1, "erlang", "iolist_size"),
    ("IO", "iodata_to_binary", 1, "erlang", "iolist_to_binary"),
    ("Kernel", "!=", 2, "erlang", "/="),
    ("Kernel", "!==", 2, "erlang", "=/="),
    ("Kernel", "*", 2, "erlang", "*"),
    ("Kernel", "+", 1, "erlang", "+"),
    ("Kernel", "+", 2, "erlang", "+"),
    ("Kernel", "++", 2, "erlang", "++"),
    ("Kernel", "-", 1, "erlang", "-"),
    ("Kernel", "-", 2, "erlang", "-"),
    ("Kernel", "--", 2, "erlang", "--"),
    ("Kernel", "/", 2, "erlang", "/"),
    ("Kernel", "<", 2, "erlang", "<"),
    ("Kernel", "<=", 2, "erlang", "=<"),
    ("Kernel", "==", 2, "erlang", "=="),
    ("Kernel", "===", 2, "erlang", "=:="),
    ("Kernel", ">", 2, "erlang", ">"),
    ("Kernel", ">=", 2, "erlang", ">="),
    ("Kernel", "abs", 1, "erlang", "abs"),
    ("Kernel", "apply", 2, "erlang", "apply"),
    ("Kernel", "apply", 3, "erlang", "apply"),
    ("Kernel", "binary_part", 3, "erlang", "binary_part"),
    ("Kernel", "bit_size", 1, "erlang", "bit_size"),
    ("Kernel", "byte_size", 1, "erlang", "byte_size"),
    ("Kernel", "ceil", 1, "erlang", "ceil"),
    ("Kernel", "div", 2, "erlang", "div"),
    ("Kernel", "exit", 1, "erlang", "exit"),
    ("Kernel", "floor", 1, "erlang", "floor"),
    (
        "Kernel",
        "function_exported?",
        3,
        "erlang",
        "function_exported",
    ),
    ("Kernel", "hd", 1, "erlang", "hd"),
    ("Kernel", "is_atom", 1, "erlang", "is_atom"),
    ("Kernel", "is_binary", 1, "erlang", "is_binary"),
    ("Kernel", "is_bitstring", 1, "erlang", "is_bitstring"),
    ("Kernel", "is_boolean", 1, "erlang", "is_boolean"),
    ("Kernel", "is_float", 1, "erlang", "is_float"),
    ("Kernel", "is_function", 1, "erlang", "is_function"),
    ("Kernel", "is_function", 2, "erlang", "is_function"),
    ("Kernel", "is_integer", 1, "erlang", "is_integer"),
    ("Kernel", "is_list", 1, "erlang", "is_list"),
    ("Kernel", "is_map", 1, "erlang", "is_map"),
    ("Kernel", "is_number", 1, "erlang", "is_number"),
    ("Kernel", "is_pid", 1, "erlang", "is_pid"),
    ("Kernel", "is_port", 1, "erlang", "is_port"),
    ("Kernel", "is_reference", 1, "erlang", "is_reference"),
    ("Kernel", "is_tuple", 1, "erlang", "is_tuple"),
    ("Kernel", "length", 1, "erlang", "length"),
    ("Kernel", "make_ref", 0, "erlang", "make_ref"),
    ("Kernel", "map_size", 1, "erlang", "map_size"),
    ("Kernel", "max", 2, "erlang", "max"),
    ("Kernel", "min", 2, "erlang", "min"),
    ("Kernel", "node", 0, "erlang", "node"),
    ("Kernel", "node", 1, "erlang", "node"),
    ("Kernel", "not", 1, "erlang", "not"),
    ("Kernel", "rem", 2, "erlang", "rem"),
    ("Kernel", "round", 1, "erlang", "round"),
    ("Kernel", "self", 0, "erlang", "self"),
    ("Kernel", "send", 2, "erlang", "send"),
    ("Kernel", "spawn", 1, "erlang", "spawn"),
    ("Kernel", "spawn", 3, "erlang", "spawn"),
    ("Kernel", "spawn_link", 1, "erlang", "spawn_link"),
    ("Kernel", "spawn_link", 3, "erlang", "spawn_link"),
    ("Kernel", "spawn_monitor", 1, "erlang", "spawn_monitor"),
    ("Kernel", "spawn_monitor", 3, "erlang", "spawn_monitor"),
    ("Kernel", "throw", 1, "erlang", "throw"),
    ("Kernel", "tl", 1, "erlang", "tl"),
    ("Kernel", "trunc", 1, "erlang", "trunc"),
    ("Kernel", "tuple_size", 1, "erlang", "tuple_size"),
    ("List", "to_atom", 1, "erlang", "list_to_atom"),
    (
        "List",
        "to_existing_atom",
        1,
        "erlang",
        "list_to_existing_atom",
    ),
    ("List", "to_float", 1, "erlang", "list_to_float"),
    ("List", "to_integer", 1, "erlang", "list_to_integer"),
    ("List", "to_integer", 2, "erlang", "list_to_integer"),
    ("List", "to_tuple", 1, "erlang", "list_to_tuple"),
    ("Map", "from_keys", 2, "maps", "from_keys"),
    ("Map", "intersect", 2, "maps", "intersect"),
    ("Map", "keys", 1, "maps", "keys"),
    ("Map", "merge", 2, "maps", "merge"),
    ("Map", "to_list", 1, "maps", "to_list"),
    ("Map", "values", 1, "maps", "values"),
    ("Node", "list", 0, "erlang", "nodes"),
    ("Node", "list", 1, "erlang", "nodes"),
    ("Node", "spawn", 2, "erlang", "spawn"),
    ("Node", "spawn", 3, "erlang", "spawn_opt"),
    ("Node", "spawn", 4, "erlang", "spawn"),
    ("Node", "spawn", 5, "erlang", "spawn_opt"),
    ("Node", "spawn_link", 2, "erlang", "spawn_link"),
    ("Node", "spawn_link", 4, "erlang", "spawn_link"),
    ("Node", "spawn_monitor", 2, "erlang", "spawn_monitor"),
    ("Node", "spawn_monitor", 4, "erlang", "spawn_monitor"),
    ("Port", "close", 1, "erlang", "port_close"),
    ("Port", "command", 2, "erlang", "port_command"),
    ("Port", "command", 3, "erlang", "port_command"),
    ("Port", "connect", 2, "erlang", "port_connect"),
    ("Port", "list", 0, "erlang", "ports"),
    ("Port", "open", 2, "erlang", "open_port"),
    ("Process", "alias", 0, "erlang", "alias"),
    ("Process", "alias", 1, "erlang", "alias"),
    ("Process", "alive?", 1, "erlang", "is_process_alive"),
    ("Process", "cancel_timer", 1, "erlang", "cancel_timer"),
    ("Process", "cancel_timer", 2, "erlang", "cancel_timer"),
    ("Process", "demonitor", 1, "erlang", "demonitor"),
    ("Process", "demonitor", 2, "erlang", "demonitor"),
    ("Process", "exit", 2, "erlang", "exit"),
    ("Process", "flag", 2, "erlang", "process_flag"),
    ("Process", "flag", 3, "erlang", "process_flag"),
    ("Process", "get", 0, "erlang", "get"),
    ("Process", "get_keys", 0, "erlang", "get_keys"),
    ("Process", "get_keys", 1, "erlang", "get_keys"),
    ("Process", "group_leader", 0, "erlang", "group_leader"),
    ("Process", "hibernate", 3, "erlang", "hibernate"),
    ("Process", "link", 1, "erlang", "link"),
    ("Process", "list", 0, "erlang", "processes"),
    ("Process", "read_timer", 1, "erlang", "read_timer"),
    ("Process", "registered", 0, "erlang", "registered"),
    ("Process", "send", 3, "erlang", "send"),
    ("Process", "spawn", 2, "erlang", "spawn_opt"),
    ("Process", "spawn", 4, "erlang", "spawn_opt"),
    ("Process", "unalias", 1, "erlang", "unalias"),
    ("Process", "unlink", 1, "erlang", "unlink"),
    ("Process", "unregister", 1, "erlang", "unregister"),
    ("String", "duplicate", 2, "binary", "copy"),
    ("String", "to_atom", 1, "erlang", "binary_to_atom"),
    (
        "String",
        "to_existing_atom",
        1,
        "erlang",
        "binary_to_existing_atom",
    ),
    ("String", "to_float", 1, "erlang", "binary_to_float"),
    ("String", "to_integer", 1, "erlang", "binary_to_integer"),
    ("String", "to_integer", 2, "erlang", "binary_to_integer"),
    ("System", "monotonic_time", 0, "erlang", "monotonic_time"),
    ("System", "os_time", 0, "os", "system_time"),
    ("System", "system_time", 0, "erlang", "system_time"),
    ("System", "time_offset", 0, "erlang", "time_offset"),
    ("System", "unique_integer", 0, "erlang", "unique_integer"),
    ("System", "unique_integer", 1, "erlang", "unique_integer"),
    ("Tuple", "to_list", 1, "erlang", "tuple_to_list"),
    ("Bitwise", "~~~", 1, "erlang", "bnot"),
    ("Bitwise", "&&&", 2, "erlang", "band"),
    ("Bitwise", "|||", 2, "erlang", "bor"),
    ("Bitwise", "^^^", 2, "erlang", "bxor"),
    ("Bitwise", "<<<", 2, "erlang", "bsl"),
    ("Bitwise", ">>>", 2, "erlang", "bsr"),
    ("Port", "demonitor", 1, "erlang", "demonitor"),
    ("Port", "demonitor", 2, "erlang", "demonitor"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inlines_elixir_functions_that_are_erlang_ones() {
        assert_eq!(inline("Elixir.Kernel", "<=", 2), Some(("erlang", "=<")));
        assert_eq!(
            inline("Elixir.Integer", "to_string", 2),
            Some(("erlang", "integer_to_binary"))
        );
        assert_eq!(inline("Elixir.Kernel", "elem", 2), None);
        assert_eq!(inline("erlang", "+", 2), None);
    }

    #[test]
    fn folds_signs_and_known_strings() {
        let meta = Term::list(vec![]);
        assert_eq!(
            rewrite(&Term::atom("erlang"), &meta, "-", &meta, vec![Term::int(4)]),
            Term::int(-4)
        );
        let text = Term::binary("x");
        assert_eq!(
            rewrite(
                &Term::atom("Elixir.String.Chars"),
                &meta,
                "to_string",
                &meta,
                vec![text.clone()]
            ),
            text
        );
    }

    #[test]
    fn every_rewritten_call_changes_its_receiver() {
        let meta = Term::list(vec![]);
        for &(module, function, arity) in REWRITTEN {
            let receiver = Term::atom(&format!("Elixir.{module}"));
            let args = vec![Term::atom("x"); arity];
            let call = rewrite(&receiver, &meta, function, &meta, args.clone());
            assert_ne!(
                call,
                remote(&meta, receiver, function, &meta, args),
                "{module}.{function}/{arity}"
            );
        }
    }

    #[test]
    fn guards_allow_only_erlang_guard_functions() {
        let meta = Term::list(vec![]);
        let erlang = Term::atom("erlang");
        assert!(guard(&erlang, &meta, "is_integer", &meta, vec![Term::int(1)]).is_ok());
        assert!(
            guard(
                &erlang,
                &meta,
                "++",
                &meta,
                vec![Term::int(1), Term::int(2)]
            )
            .is_err()
        );
        assert!(
            guard(
                &erlang,
                &meta,
                "is_record",
                &meta,
                vec![Term::int(1), Term::int(2)]
            )
            .is_err()
        );
        let elem = guard(
            &Term::atom("Elixir.Kernel"),
            &meta,
            "elem",
            &meta,
            vec![Term::atom("t"), Term::int(0)],
        );
        assert_eq!(
            elem,
            Ok(remote(
                &meta,
                erlang,
                "element",
                &meta,
                vec![Term::int(1), Term::atom("t")]
            ))
        );
    }
}
