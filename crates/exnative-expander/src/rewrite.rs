// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_rewrite.erl and lib/elixir/src/elixir_utils.erl
// (guard_op/2). The tables it reads, in rewrite/tables.rs, come also from
// pinned Erlang/OTP's lib/stdlib/src/erl_internal.erl.

//! The calls Elixir writes as calls to Erlang: `inline` maps an Elixir
//! function to the Erlang function it is, `rewrite` turns an expanded
//! remote call into the call compiled, and `guard` does the same inside a
//! guard, where only Erlang's guard functions may be called.

use exnative_syntax::term::Term;

use exnative_syntax::term::Integer;

use crate::kernel;
use crate::meta::{atom, is_number, list, negate, triple};
use crate::quoted;
use crate::state::Env;
use crate::{Expanded, file_error, unsupported, worded};

mod tables;
pub use tables::{GUARD_BIFS, GUARD_OPERATORS, INLINE, REWRITTEN};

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
    (e, context): (&Env, &str),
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
                let message = cannot_invoke(receiver, right, arity, e)
                    .map(|lead| format!("{lead} inside a {context}"));
                file_error(meta, worded("invalid_guard", message))
            }
        }
    }
}

/// `cannot_invoke_or_maybe_require/3` and the call: how Elixir's messages
/// begin for a remote call a match or a guard may not make. Whether the
/// function is a macro Elixir asks the receiver; the expander knows the
/// macros of Elixir's modules, of the modules the file compiled before,
/// which have none, and that an Erlang module has none. `None` for
/// another module, which may be a dependency's.
fn cannot_invoke(receiver: &Term, right: &str, arity: usize, e: &Env) -> Option<String> {
    let printed = quoted::to_string(receiver)?;
    let is_macro = match receiver {
        Term::Atom(module) if module.starts_with("Elixir.") => {
            let macros = kernel::exports(module)
                .map(|(_, macros)| macros)
                .or_else(|| kernel::required_macros(module));
            match macros {
                Some(macros) => kernel::contains(macros, right, arity),
                None if matches!(e.loaded.get(module), Some(Some(_))) => false,
                None => return None,
            }
        }
        _ => false,
    };
    let lead = if is_macro {
        format!("you must require the module {printed} before invoking macro")
    } else {
        "cannot invoke remote function".to_owned()
    };
    Some(format!("{lead} {printed}.{right}/{arity}"))
}

/// The message of `{invalid_match, Receiver, Right, Arity}`.
pub fn invalid_match(receiver: &Term, right: &str, arity: usize, e: &Env) -> Option<String> {
    cannot_invoke(receiver, right, arity, e).map(|lead| format!("{lead} inside a match"))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn guard_in(
        receiver: &Term,
        dot_meta: &Term,
        right: &str,
        meta: &Term,
        args: Vec<Term>,
    ) -> Expanded<Term> {
        guard(
            receiver,
            dot_meta,
            right,
            meta,
            args,
            (&Env::new("test.ex"), "guard"),
        )
    }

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
        assert!(guard_in(&erlang, &meta, "is_integer", &meta, vec![Term::int(1)]).is_ok());
        assert!(
            guard_in(
                &erlang,
                &meta,
                "++",
                &meta,
                vec![Term::int(1), Term::int(2)]
            )
            .is_err()
        );
        assert!(
            guard_in(
                &erlang,
                &meta,
                "is_record",
                &meta,
                vec![Term::int(1), Term::int(2)]
            )
            .is_err()
        );
        let elem = guard_in(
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
