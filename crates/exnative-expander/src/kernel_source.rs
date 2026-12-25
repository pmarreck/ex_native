//! ExNative's own Kernel (sources in `kernel/`): the macros of Kernel that
//! the expander does not expand itself, as Elixir source written from
//! Kernel's documentation and the expansion Elixir records for them, not
//! adapted from Elixir's `kernel.ex`. The expander expands it once per
//! thread, as Elixir expands its own Kernel, without Kernel's imports,
//! and the evaluator loads it to run its macros where a call reaches
//! them (crate::macros).

use std::cell::RefCell;
use std::rc::Rc;

use exnative_eval::{Evaluated, Host, Program, Value, unsupported};
use exnative_syntax::parse::{Options, string_to_quoted};
use exnative_syntax::term::Term;

use crate::definitions::{self, Expansion};
use crate::macros;
use crate::state::Env;

/// The source, as the expander ships it.
// Assemble the source fragments as one module. They share the same
// private helpers and lack of implicit imports as the other macros.
const SOURCE: &str = concat!(
    "defmodule Kernel do\n",
    include_str!("../kernel/kernel.ex"),
    "\n",
    include_str!("../kernel/predicates.ex"),
    "\n",
    include_str!("../kernel/sigils.ex"),
    "\n",
    include_str!("../kernel/use.ex"),
    "\n",
    include_str!("../kernel/debug.ex"),
    "\n",
    include_str!("../kernel/delegate.ex"),
    "\nend\n",
);

/// The file the source expands as.
const FILE: &str = "kernel.ex";

pub(crate) const KERNEL: &str = "Elixir.Kernel";

/// ExNative's Kernel, expanded: its payload, and a program that has
/// loaded it.
#[derive(Debug)]
pub(crate) struct Kernel {
    pub(crate) payload: Rc<Term>,
    pub(crate) program: Program,
}

enum State {
    Building,
    Built(Option<Rc<Kernel>>),
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// ExNative's Kernel, expanded on first use; none while its source
/// expands, whose own code reaches only the macros it defined before, and
/// none when the source does not expand.
pub(crate) fn kernel() -> Option<Rc<Kernel>> {
    let known = STATE.with_borrow(|state| match state {
        Some(State::Built(kernel)) => Some(kernel.clone()),
        Some(State::Building) => Some(None),
        None => None,
    });
    if let Some(kernel) = known {
        return kernel;
    }
    STATE.set(Some(State::Building));
    let kernel = build().ok().map(Rc::new);
    STATE.set(Some(State::Built(kernel.clone())));
    kernel
}

/// Whether the Kernel source is expanding now.
pub(crate) fn building() -> bool {
    STATE.with_borrow(|state| matches!(state, Some(State::Building)))
}

/// ExNative's Kernel, when it defines the public macro `name/arity`.
pub(crate) fn with_macro(name: &str, arity: usize) -> Option<Rc<Kernel>> {
    let kernel = kernel()?;
    macros::defines_macro(&kernel.payload, name, arity).then_some(kernel)
}

/// The source expanded as the module Kernel, with no imports but `@`'s,
/// which the expander expands itself; or why it does not expand.
pub(crate) fn build() -> Result<Kernel, String> {
    let options = Options {
        columns: true,
        token_metadata: false,
    };
    let forms =
        string_to_quoted(SOURCE, FILE, options).map_err(|error| format!("parse: {error:?}"))?;
    let mut e = Env::new(FILE);
    e.functions = Rc::new(Vec::new());
    let at = Rc::new([("@".to_owned(), 1)].into_iter().collect());
    e.macros = Rc::new(vec![(KERNEL.to_owned(), at)]);
    let modules = match definitions::expand_in(&forms, e) {
        Ok(Expansion::Modules {
            modules, warnings, ..
        }) if warnings.list.is_empty() => modules,
        Ok(Expansion::Modules { warnings, .. }) => return Err(format!("warns: {warnings:?}")),
        Ok(Expansion::Rejected(rejection)) => return Err(format!("rejected: {rejection:?}")),
        Err(stop) => return Err(format!("stops: {stop:?}")),
    };
    let Some(module) = modules.into_iter().find(|module| module.name == KERNEL) else {
        return Err("defines no module Kernel".to_owned());
    };
    let payload = module.payload.map_err(|stop| format!("stops: {stop:?}"))?;
    let mut program = Program::new().with_host(Rc::new(KernelHost));
    program
        .load(KERNEL, &payload)
        .map_err(|stop| format!("does not load: {stop:?}"))?;
    Ok(Kernel {
        payload: Rc::new(payload),
        program,
    })
}

/// Native operations available to the independent Kernel's macros.
#[derive(Debug)]
struct KernelHost;

impl Host for KernelHost {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (module, function, args) {
            (
                "exnative_debug",
                "header",
                [
                    Value::Binary(file),
                    Value::Int(line),
                    Value::Atom(module),
                    Value::Tuple(function),
                ],
            ) => {
                let [Value::Atom(name), Value::Int(arity)] = function.as_slice() else {
                    return Some(unsupported("dbg outside a function"));
                };
                let (Some(module), Some(name)) = (
                    crate::quoted::inspect_atom(module),
                    crate::quoted::remote_name(name),
                ) else {
                    return Some(unsupported("dbg caller name"));
                };
                let Ok(file) = std::str::from_utf8(file) else {
                    return Some(unsupported("dbg caller path"));
                };
                let cwd = std::env::current_dir().ok();
                let file = cwd
                    .as_ref()
                    .and_then(|cwd| std::path::Path::new(file).strip_prefix(cwd).ok())
                    .and_then(|relative| relative.to_str())
                    .unwrap_or(file);
                Some(Ok(Value::Binary(
                    format!("[{file}:{line}: {module}.{name}/{arity}]").into_bytes(),
                )))
            }
            ("exnative_debug", "header", _) => Some(unsupported(
                "dbg outside a function requires compile-time output",
            )),
            (
                "exnative_regex",
                "validate",
                [Value::Binary(pattern), Value::List { items, tail: None }],
            ) => Some(crate::regex::validate(pattern, items)),
            ("exnative_regex", "validate", _) => Some(unsupported(
                "invalid arguments for literal regex validation",
            )),
            ("exnative_calendar", "fields", [Value::Atom(module), Value::Binary(source)]) => {
                Some(crate::calendar::fields(module, source))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_strings_read_escapes_between_literal_runs() {
        use exnative_syntax::parse::{Options, string_to_quoted};
        let text = "abé".repeat(1024);
        let source =
            format!("defmodule LongSigil do\n def text, do: ~s({text}\\n{text}\\x21)\nend");
        let options = Options {
            columns: true,
            token_metadata: true,
        };
        let form = string_to_quoted(&source, "long.ex", options).unwrap();
        let crate::Expansion::Modules { modules, .. } =
            crate::definitions::expand_file(&form, "long.ex").unwrap()
        else {
            panic!("long sigil was rejected")
        };
        let mut program = exnative_eval::Program::new();
        for module in modules {
            program
                .load(&module.name, &module.payload.unwrap())
                .unwrap();
        }
        let result = program
            .call("Elixir.LongSigil", "text", vec![], false)
            .unwrap();
        assert!(matches!(result, exnative_eval::Value::Binary(bytes)
            if bytes == format!("{text}\n{text}!").as_bytes()));
    }

    #[test]
    fn the_kernel_source_expands_whole_with_its_macros() {
        let kernel = build().unwrap_or_else(|why| panic!("{why}"));
        for (name, arity) in [
            ("if", 2),
            ("unless", 2),
            ("!", 1),
            ("&&", 2),
            ("||", 2),
            ("and", 2),
            ("or", 2),
            ("|>", 2),
            ("to_string", 1),
            ("to_charlist", 1),
            ("to_char_list", 1),
            ("tap", 2),
            ("use", 1),
            ("use", 2),
            ("then", 2),
            ("is_nil", 1),
            ("alias!", 1),
            ("destructure", 2),
            ("dbg", 0),
            ("dbg", 1),
            ("dbg", 2),
            ("reraise", 2),
            ("reraise", 3),
            ("is_non_struct_map", 1),
            ("is_exception", 1),
            ("is_exception", 2),
            ("is_struct", 2),
            ("..", 0),
            ("sigil_w", 2),
            ("<>", 2),
            ("in", 2),
            ("..", 2),
            ("..//", 3),
        ] {
            assert!(
                macros::defines_macro(&kernel.payload, name, arity),
                "no macro {name}/{arity}"
            );
        }
        assert!(!macros::defines_macro(&kernel.payload, "falsy_clause", 1));
    }
    // The comparison checks KERNEL_MACROS against pinned __info__/1.
    // These declarations have dedicated expansion paths in Rust. Every
    // other public macro must have an independent source definition.
    #[test]
    fn every_kernel_macro_has_an_expansion_path() {
        let kernel = build().unwrap();
        let expected = crate::kernel::KERNEL_MACROS
            .iter()
            .copied()
            .filter(|&(name, arity)| {
                !crate::at_macro::expands(name, arity)
                    && !matches!(
                        (name, arity),
                        ("def" | "defp" | "defmacro" | "defmacrop", 1 | 2)
                            | ("defmodule" | "defprotocol", 2)
                            | ("defimpl", 2 | 3)
                            | (
                                "defstruct"
                                    | "defexception"
                                    | "defguard"
                                    | "defguardp"
                                    | "defoverridable",
                                1
                            )
                    )
            })
            .map(|(name, arity)| (name.to_owned(), arity))
            .collect::<std::collections::BTreeSet<_>>();
        let actual = macros::public_macros(&kernel.payload)
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(expected, actual);
    }
}
