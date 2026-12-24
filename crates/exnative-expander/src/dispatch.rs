// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_dispatch.erl, lib/elixir/src/elixir_aliases.erl
// and lib/elixir/src/elixir_import.erl (record/4).

//! Where a call goes: a local call to an imported function or macro or to
//! a function of the module, a remote call to a function or to a required
//! module's macro; and what an alias names.

use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::at_macro;
use crate::kernel::{contains, exports, required_macros};
use crate::kernel_source;
use crate::lexical::{self, Mode};
use crate::macros;
use crate::meta::{atom, get, is_true, list};
use crate::quoted;
use crate::rewrite::inline;
use crate::state::{Env, Imports};
use crate::{Expanded, file_error, unsupported, worded};

/// Where a local call `name(args)` goes.
#[derive(Debug, PartialEq)]
pub enum Import {
    /// To a function of another module, as a remote call.
    Function { receiver: String, name: String },
    /// To a function of the module being defined.
    Local,
    /// To one of Kernel's macros that the expander expands itself
    /// (crate::at_macro), traced as Elixir traces a macro's dispatch.
    Macro { receiver: String },
    /// To a macro of a module the file defined before, whose payload
    /// holds it, run where it is called (crate::macros).
    Defined { receiver: String, payload: Rc<Term> },
}

/// `elixir_dispatch:dispatch_import/6` and `import_function/4`, without
/// the expansion they call back: the calls to imported macros supported
/// are those to the Kernel macros the expander expands itself
/// (crate::at_macro), to ExNative's Kernel's and to the macros of modules
/// the file defined before (crate::macros). A call imported from two
/// modules is ambiguous; an
/// imported function a function calls is recorded
/// (`elixir_import:record/4`), for a local definition that conflicts
/// with it.
pub fn dispatch_import(meta: &Term, name: &str, arity: usize, e: &Env) -> Expanded<Import> {
    dispatch(meta, name, arity, e, false)
}

/// Kernel declarations such as defoverridable are interpreted only by the
/// module body. Reuse ordinary import resolution and lexical tracing.
pub(crate) fn declaration(meta: &Term, name: &str, arity: usize, e: &Env) -> Expanded<Import> {
    if let Some(receiver) = quoted_receiver(meta, arity) {
        if atom(receiver) == Some("Elixir.Kernel")
            && ((name == "defoverridable" && arity == 1) || at_macro::expands(name, arity))
        {
            e.tracker
                .borrow_mut()
                .remote_dispatch("Elixir.Kernel", Mode::Compile);
            return Ok(Import::Macro {
                receiver: "Elixir.Kernel".into(),
            });
        }
        return quoted_import(receiver, name, arity, e);
    }
    dispatch(meta, name, arity, e, true)
}

fn dispatch(meta: &Term, name: &str, arity: usize, e: &Env, declaration: bool) -> Expanded<Import> {
    if is_import(meta, arity) {
        return unsupported("a call quoted with its imports");
    }
    // `find_import_by_name_arity/2`.
    let find = |imports: &Imports| -> Vec<String> {
        imports
            .iter()
            .filter(|(_, set)| set.iter().any(|(n, a)| n == name && *a == arity))
            .map(|(module, _)| module.clone())
            .collect()
    };
    let (functions, macros) = (find(&e.functions), find(&e.macros));
    let receiver = match (functions.as_slice(), macros.as_slice()) {
        // Reading the module's own macros (`elixir_def:local_for/5`) is
        // left to the end of the module, where a local call to one stops
        // the expander (undefined.rs).
        ([], []) => return Ok(Import::Local),
        ([], [receiver])
            if receiver == "Elixir.Kernel"
                && ((declaration && name == "defoverridable" && arity == 1)
                    || at_macro::expands(name, arity)) =>
        {
            // `{imported_macro, ...}` and `elixir_lexical:record_import/4`.
            e.tracker
                .borrow_mut()
                .import_dispatch(receiver, name, arity, Mode::Compile);
            return Ok(Import::Macro {
                receiver: receiver.clone(),
            });
        }
        // A macro of ExNative's Kernel, run where the call is.
        ([], [receiver]) if receiver == "Elixir.Kernel" => {
            let Some(kernel) = kernel_source::with_macro(name, arity) else {
                return unsupported(format!("a call to the macro Kernel.{name}/{arity}"));
            };
            // `{imported_macro, ...}`, `elixir_lexical:record_import/4` and
            // `elixir_import:record/4`.
            e.tracker
                .borrow_mut()
                .import_dispatch(receiver, name, arity, Mode::Compile);
            if e.function.is_some() && e.module.as_deref() != Some(receiver.as_str()) {
                e.imported
                    .borrow_mut()
                    .insert((name.to_owned(), arity), receiver.clone());
            }
            return Ok(Import::Defined {
                receiver: receiver.clone(),
                payload: kernel.payload.clone(),
            });
        }
        // A macro of a module the file defined before, run where the call
        // is.
        ([], [receiver]) => {
            let Some(payload) = macros::external_payload(receiver, e) else {
                return unsupported(format!(
                    "a call to the macro {}.{name}/{arity}",
                    inspect_module(receiver)
                ));
            };
            e.tracker
                .borrow_mut()
                .import_dispatch(receiver, name, arity, Mode::Compile);
            if e.function.is_some() && e.module.as_deref() != Some(receiver.as_str()) {
                e.imported
                    .borrow_mut()
                    .insert((name.to_owned(), arity), receiver.clone());
            }
            return Ok(Import::Defined {
                receiver: receiver.clone(),
                payload,
            });
        }
        ([receiver], []) => receiver.clone(),
        _ => {
            // `{ambiguous, FunMatch ++ MacMatch}`: the first two modules.
            let mut modules = functions.iter().chain(macros.iter());
            let message = match (modules.next(), modules.next()) {
                (Some(first), Some(second)) => quoted::to_string(&Term::atom(first))
                    .zip(quoted::to_string(&Term::atom(second)))
                    .map(|(first, second)| {
                        format!(
                            "conflicting {name}/{arity} import from modules {first} and {second}"
                        )
                    }),
                _ => None,
            };
            return file_error(meta, worded("import", message));
        }
    };
    // `{imported_function, ...}`, traced with the import's module.
    e.tracker
        .borrow_mut()
        .import_dispatch(&receiver, name, arity, lexical::mode(e));
    if e.function.is_some() && e.module.as_deref() != Some(receiver.as_str()) {
        e.imported
            .borrow_mut()
            .insert((name.to_owned(), arity), receiver.clone());
    }
    Ok(match inline(&receiver, name, arity) {
        Some((module, function)) => Import::Function {
            receiver: module.to_owned(),
            name: function.to_owned(),
        },
        None => Import::Function {
            receiver,
            name: name.to_owned(),
        },
    })
}

/// `is_import/2`: a call a macro quoted with the imports it saw, which
/// names its receiver in `imports` and `context` metadata.
fn is_import(meta: &Term, arity: usize) -> bool {
    quoted_receiver(meta, arity).is_some()
}

/// The receiver `is_import/2` finds: the module of the first import of
/// the call's arity, in a call with `context` metadata.
pub(crate) fn quoted_receiver(meta: &Term, arity: usize) -> Option<&Term> {
    get(meta, "context")?;
    list(get(meta, "imports")?)?
        .iter()
        .find_map(|import| match import {
            Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::int(arity as i64) => {
                Some(&pair[1])
            }
            _ => None,
        })
}

/// `find_import_by_name_arity/4`'s `{import, Receiver}`, for a local call
/// a macro quoted with the imports it saw, then `do_expand_import/7`'s
/// `expand_require/7` as required: one of the receiver's macros, or else
/// its function, traced as a remote dispatch. `None` for any other call.
pub fn dispatch_quoted(meta: &Term, name: &str, arity: usize, e: &Env) -> Option<Expanded<Import>> {
    let receiver = quoted_receiver(meta, arity)?;
    Some(quoted_import(receiver, name, arity, e))
}

fn quoted_import(receiver: &Term, name: &str, arity: usize, e: &Env) -> Expanded<Import> {
    let Some(receiver) = atom(receiver) else {
        return unsupported("a call quoted with an import that is not a module");
    };
    if e.module.as_deref() == Some(receiver) {
        return unsupported("a call quoted with an import of the module being defined");
    }
    let available = macros::external_payload(receiver, e);
    let defined = available.as_ref();
    let is_macro = match defined {
        Some(payload) => macros::defines_macro(payload, name, arity),
        None if e.loaded.contains_key(receiver) => {
            return unsupported(
                "a call quoted with an import of a module the expander did not expand",
            );
        }
        None => match required_macros(receiver)
            .or_else(|| exports(receiver).map(|(_, macros)| macros))
        {
            Some(macros) => contains(macros, name, arity),
            None => {
                return unsupported(format!(
                    "a call quoted with an import of {}, whose macros the expander does not know",
                    inspect_module(receiver)
                ));
            }
        },
    };
    let mut tracker = e.tracker.borrow_mut();
    if is_macro {
        // `{remote_macro, ...}`.
        tracker.remote_dispatch(receiver, Mode::Compile);
        return match defined {
            Some(payload) => Ok(Import::Defined {
                receiver: receiver.to_owned(),
                payload: Rc::clone(payload),
            }),
            None if receiver == "Elixir.Kernel" && at_macro::expands(name, arity) => {
                Ok(Import::Macro {
                    receiver: receiver.to_owned(),
                })
            }
            None if receiver == "Elixir.Kernel" => match kernel_source::with_macro(name, arity) {
                Some(kernel) => Ok(Import::Defined {
                    receiver: receiver.to_owned(),
                    payload: kernel.payload.clone(),
                }),
                None => unsupported(format!("a call to the macro Kernel.{name}/{arity}")),
            },
            None => unsupported(format!(
                "a call to the macro {}.{name}/{arity}",
                inspect_module(receiver)
            )),
        };
    }
    // `{remote_function, ...}`, then `elixir_rewrite:inline/3`.
    tracker.remote_dispatch(receiver, lexical::mode(e));
    Ok(match inline(receiver, name, arity) {
        Some((module, function)) => Import::Function {
            receiver: module.to_owned(),
            name: function.to_owned(),
        },
        None => Import::Function {
            receiver: receiver.to_owned(),
            name: name.to_owned(),
        },
    })
}

/// `elixir_dispatch:dispatch_require/7` for an atom receiver, without the
/// expansion it calls back: the module and function a remote call goes to.
/// A call to a macro of a required module is not supported yet.
pub fn dispatch_require(
    meta: &Term,
    receiver: &str,
    name: &str,
    arity: usize,
    e: &Env,
) -> Expanded<(String, String)> {
    // `{remote_function, ...}` for an inlined function or any other, and
    // `{remote_macro, ...}`, needed at compile time, for a macro.
    let mut tracker = e.tracker.borrow_mut();
    if let Some((module, function)) = inline(receiver, name, arity) {
        tracker.remote_dispatch(receiver, lexical::mode(e));
        return Ok((module.to_owned(), function.to_owned()));
    }
    let required = e.module.as_deref() == Some(receiver)
        || is_true(meta, "required")
        || e.requires
            .binary_search_by(|module| module.as_str().cmp(receiver))
            .is_ok();
    // Without require even a known macro compiles as a remote
    // function. The checker warns about it after expansion.
    let file_macro = e
        .compiled
        .get(receiver)
        .is_some_and(|payload| macros::defines_macro(payload, name, arity));
    if !required
        && (file_macro || exports(receiver).is_some_and(|(_, table)| contains(table, name, arity)))
    {
        crate::warnings::missing_require(meta, e, receiver, name, arity);
    }
    if required && file_macro {
        return unsupported(format!(
            "a capture of the required macro {}.{name}/{arity}",
            inspect_module(receiver)
        ));
    }
    // `is_macro/4` asks a required module for its macros: Elixir's
    // modules' are known, the module being defined has none loaded yet,
    // and the payload of a module of the file holds its macros.
    if required {
        let known = required_macros(receiver)
            .or_else(|| exports(receiver).map(|(_, macros)| macros))
            .or_else(|| {
                let expanded = e.module.as_deref() == Some(receiver)
                    || matches!(e.loaded.get(receiver), Some(Some(_)));
                expanded.then_some(&[][..])
            });
        match known {
            Some(macros) if contains(macros, name, arity) => {
                tracker.remote_dispatch(receiver, Mode::Compile);
                return unsupported(format!(
                    "a call to the macro {}.{name}/{arity}",
                    inspect_module(receiver)
                ));
            }
            Some(_) => {}
            None => {
                return unsupported(format!(
                    "a call to {}.{name}/{arity}, of a required module whose macros the expander does not know",
                    inspect_module(receiver)
                ));
            }
        }
    }
    tracker.remote_dispatch(receiver, lexical::mode(e));
    Ok((receiver.to_owned(), name.to_owned()))
}

/// What `elixir_aliases:expand_or_concat/4` makes of an alias.
#[derive(Debug, PartialEq)]
pub enum Alias {
    /// The module it names.
    Module(String),
    /// An alias whose head is not an atom, such as `__MODULE__.Child`: the
    /// head to expand and the parts to append.
    Concat(Term, Vec<Term>),
}

/// `elixir_aliases:expand_or_concat/4`: an alias's head looked up in the
/// environment's aliases, then joined with the rest.
pub fn expand_or_concat(meta: &Term, parts: &[Term], e: &Env) -> Expanded<Alias> {
    let Some(head) = parts.first() else {
        return unsupported("an empty alias");
    };
    match atom(head) {
        None => Ok(Alias::Concat(head.clone(), parts[1..].to_vec())),
        Some("Elixir") => concat(parts).map(Alias::Module),
        Some(first) => match get(meta, "alias") {
            Some(Term::Atom(name)) if name != "false" => Ok(Alias::Module(name.clone())),
            // A quoted alias may use a binding introduced by this same
            // invocation, never one introduced by an unrelated caller.
            Some(Term::Atom(_)) => {
                let lookup = format!("Elixir.{first}");
                if let Some(counter) = get(meta, "counter")
                    && let Some((_, _, module)) = e
                        .macro_aliases
                        .iter()
                        .find(|(key, id, _)| key == &lookup && id == counter)
                {
                    let mut all = vec![Term::atom(module)];
                    all.extend(parts[1..].iter().cloned());
                    concat(&all).map(Alias::Module)
                } else {
                    concat(parts).map(Alias::Module)
                }
            }
            None => {
                let lookup = format!("Elixir.{first}");
                match e.aliases.iter().find(|(new, _)| *new == lookup) {
                    Some((_, module)) => {
                        // `{alias_expansion, ...}`: the alias is used.
                        e.tracker.borrow_mut().alias_dispatch(&lookup);
                        let mut all = vec![Term::atom(module)];
                        all.extend(parts[1..].iter().cloned());
                        concat(&all).map(Alias::Module)
                    }
                    None => concat(parts).map(Alias::Module),
                }
            }
            Some(_) => unsupported("an alias whose alias metadata is not an atom"),
        },
    }
}

/// `elixir_aliases:concat/1`: the module of joined parts, each an atom or a
/// binary, `nil` skipped.
pub fn concat(parts: &[Term]) -> Expanded<String> {
    let text = |part: &Term| -> Option<String> {
        match part {
            Term::Atom(name) => Some(name.clone()),
            Term::Binary(bytes) => String::from_utf8(bytes.clone()).ok(),
            _ => None,
        }
    };
    let mut iter = parts.iter().peekable();
    let mut acc = match iter.peek().and_then(|first| {
        if matches!(first, Term::Atom(name) if name == "nil") {
            None
        } else {
            text(first)
        }
    }) {
        Some(first) if first.starts_with("Elixir.") || first == "Elixir" => {
            iter.next();
            first
        }
        _ => "Elixir".to_owned(),
    };
    for part in iter {
        if matches!(part, Term::Atom(name) if name == "nil") {
            continue;
        }
        let Some(part) = text(part) else {
            return unsupported("an alias of something other than atoms and binaries");
        };
        let partial = part
            .strip_prefix("Elixir.")
            .or_else(|| part.strip_prefix('.'))
            .unwrap_or(&part);
        acc.push('.');
        acc.push_str(partial);
    }
    Ok(acc)
}

/// A module as Elixir writes it, without `Elixir.`.
pub fn inspect_module(module: &str) -> &str {
    module.strip_prefix("Elixir.").unwrap_or(module)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        let mut e = Env::new("x.ex");
        e.module = Some("Elixir.M".to_owned());
        e.function = Some(("f".to_owned(), 0));
        e
    }

    #[test]
    fn imports_go_to_kernel_or_to_erlang() {
        let meta = Term::list(vec![]);
        assert_eq!(
            dispatch_import(&meta, "+", 2, &env()),
            Ok(Import::Function {
                receiver: "erlang".into(),
                name: "+".into()
            })
        );
        assert_eq!(
            dispatch_import(&meta, "elem", 2, &env()),
            Ok(Import::Function {
                receiver: "Elixir.Kernel".into(),
                name: "elem".into()
            })
        );
        assert_eq!(
            dispatch_import(&meta, "helper", 1, &env()),
            Ok(Import::Local)
        );
        // A macro of ExNative's Kernel runs; one it does not define stops.
        assert!(matches!(
            dispatch_import(&meta, "if", 2, &env()),
            Ok(Import::Defined { receiver, .. }) if receiver == "Elixir.Kernel"
        ));
        for name in ["sigil_D", "sigil_T", "sigil_N", "sigil_U"] {
            assert!(matches!(
                dispatch_import(&meta, name, 2, &env()),
                Ok(Import::Defined { receiver, .. }) if receiver == "Elixir.Kernel"
            ));
        }
        for arity in 0..=2 {
            assert!(
                matches!(dispatch_import(&meta, "dbg", arity, &env()), Ok(Import::Defined { receiver, .. }) if receiver == "Elixir.Kernel")
            );
        }
        let mut unknown = env();
        unknown.macros = Rc::new(vec![(
            "Elixir.Kernel".into(),
            Rc::new(vec![("unknown".into(), 2)]),
        )]);
        assert!(dispatch_import(&meta, "unknown", 2, &unknown).is_err());
    }

    #[test]
    fn remote_calls_to_required_macros_are_not_supported_yet() {
        let meta = Term::list(vec![]);
        assert_eq!(
            dispatch_require(&meta, "Elixir.Integer", "to_string", 1, &env()),
            Ok(("erlang".into(), "integer_to_binary".into()))
        );
        assert_eq!(
            dispatch_require(&meta, "Elixir.IO", "puts", 1, &env()),
            Ok(("Elixir.IO".into(), "puts".into()))
        );
        assert!(dispatch_require(&meta, "Elixir.Kernel", "if", 2, &env()).is_err());
        // Integer is not required, so its macro is called as a function.
        assert!(dispatch_require(&meta, "Elixir.Integer", "is_even", 1, &env()).is_ok());
    }

    #[test]
    fn concatenates_aliases_as_elixir_does() {
        let atom = Term::atom;
        assert_eq!(concat(&[atom("IO")]), Ok("Elixir.IO".into()));
        assert_eq!(
            concat(&[atom("Elixir.A"), atom("B")]),
            Ok("Elixir.A.B".into())
        );
        assert_eq!(concat(&[atom("Elixir"), atom("C")]), Ok("Elixir.C".into()));
        assert_eq!(concat(&[atom("nil"), atom("D")]), Ok("Elixir.D".into()));
        assert_eq!(
            concat(&[atom("A"), Term::binary(".B")]),
            Ok("Elixir.A.B".into())
        );
    }
}
