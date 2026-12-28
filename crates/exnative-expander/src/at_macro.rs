//! ExNative's own version of Kernel's `@/1` macro, which sets and reads a
//! module's attributes.
//!
//! Like the other Kernel macros the expander handles itself
//! (kernel_macros.rs), it is not adapted from Elixir's code (decision
//! 0013, The expander): it is written from the macro's documentation and
//! from what pinned Elixir does with it, as the expander's oracle records
//! it. The attributes themselves are kept as `Module` keeps them
//! (attributes.rs).
//!
//! The documented contract it follows:
//! - `@name value` in a module's body sets the attribute `name` to `value`
//!   as the body runs; set again, it takes the new value from there on.
//! - `@name` in a function is the value the attribute had where the
//!   function was defined, put into the function's code; elsewhere in the
//!   module's body it reads the attribute as the body runs.
//! - An attribute is set only in a module's body, outside any function,
//!   and read only in a module.
//! - `@type`, `@spec` and the other typespec attributes declare types, and
//!   the attributes Elixir reserves carry meanings of their own. Of these,
//!   the expander handles module documentation, accumulated compile
//!   options and function specifications for supported built-in types.
//!
//! Each expansion of `@` advances the module's counter, as every macro's
//! does.

use exnative_syntax::term::Term;

use crate::attributes::{escape_in, linify};
use crate::expand::{Out, expand};
use crate::functions::describe;
use crate::lexical::Mode;
use crate::meta::{self, list, triple};
use crate::state::{Context, Env, ExState};
use crate::{Expanded, unsupported};

/// The attributes Elixir reserves, or whose name `@` treats apart, that
/// the expander does not handle yet.
const DECLINED: &[&str] = &[
    "after_compile",
    "after_verify",
    "before_compile",
    "behavior",
    "callback",
    "deprecated",
    "derive",
    "dialyzer",
    "doc",
    "file",
    "macrocallback",
    "nifs",
    "on_definition",
    "on_load",
    "opaque",
    "optional_callbacks",
    "spec",
    "type",
    "typedoc",
    "typep",
    "vsn",
];

/// Ordinary module attributes store user data. Restricted module bodies
/// such as Mix manifests must exclude compiler directives and hooks even
/// when the expander supports them in a regular source module. Include
/// the reserved names from Module.reserved_attributes/0 and Kernel's
/// special cases.
pub fn ordinary_attribute(name: &str) -> bool {
    !DECLINED.contains(&name)
        && !matches!(
            name,
            "__aliases__"
                | "behaviour"
                | "compile"
                | "enforce_keys"
                | "external_resource"
                | "fallback_to_any"
                | "for"
                | "impl"
                | "moduledoc"
                | "protocol"
                | "undefined_impl_description"
        )
}

/// Whether `name/arity` is a Kernel macro the expander expands itself as a
/// call: `@/1`.
pub(crate) fn expands(name: &str, arity: usize) -> bool {
    name == "@" && arity == 1
}

/// What a call of `@` asks for.
#[derive(Debug, PartialEq)]
pub(crate) enum At<'a> {
    /// A function or behaviour specification written in the module body.
    Spec { name: &'a str, value: &'a Term },
    /// `@name value`.
    Set { name: &'a str, value: &'a Term },
    /// `@name`.
    Read { name: &'a str },
}

/// What `@` with `args` asks for in `e`. A call the expander does not
/// handle, or one Elixir raises for, stops it.
pub(crate) fn at<'a>(args: &'a [Term], e: &Env) -> Expanded<At<'a>> {
    let [arg] = args else {
        return unsupported(format!("@ with {} arguments", args.len()));
    };
    let Some((Term::Atom(name), _, rest)) = triple(arg) else {
        return unsupported(format!("@ of {}", describe(arg)));
    };
    if name == "__aliases__" {
        return unsupported("@ of an alias, which raises");
    }
    if e.module.is_none() {
        return unsupported("@ outside a module, which raises");
    }
    let function = e.function.is_some();
    if !function && e.context != Context::None {
        return unsupported("@ in a pattern or a guard outside a function, which raises");
    }
    if !function
        && matches!(
            name.as_str(),
            "spec"
                | "callback"
                | "macrocallback"
                | "optional_callbacks"
                | "type"
                | "typep"
                | "opaque"
        )
        && let Some([value]) = list(rest)
    {
        return Ok(At::Spec { name, value });
    }
    if !function
        && matches!(
            name.as_str(),
            "doc"
                | "file"
                | "typedoc"
                | "deprecated"
                | "dialyzer"
                | "vsn"
                | "behavior"
                | "derive"
                | "before_compile"
                | "on_load"
                | "on_definition"
                | "after_verify"
        )
        && let Some([value]) = list(rest)
    {
        return Ok(At::Set { name, value });
    }
    if DECLINED.contains(&name.as_str()) {
        return unsupported(format!("the module attribute @{name}"));
    }
    match rest {
        Term::Atom(_) => Ok(At::Read { name }),
        _ => match list(rest) {
            Some([value]) if !function => Ok(At::Set { name, value }),
            Some([_]) => unsupported("an attribute set in a function, which raises"),
            Some([]) => unsupported("@name(), which warns as deprecated"),
            _ => unsupported("@name with several arguments, which raises"),
        },
    }
}

/// `@` called within code: a read or a module-body attribute set inside a
/// control-flow or comprehension expression. In a function, a read puts the
/// attribute's escaped value at the call's line; elsewhere in a module body,
/// reads and sets emit `Module.__get_attribute__/4` and
/// `Module.__put_attribute__/5`, which the evaluator's host answers.
pub(crate) fn expand_call(meta: &Term, args: &[Term], s: ExState, e: Env) -> Expanded<Out> {
    let line = meta::line(meta);
    let name = match at(args, &e)? {
        At::Read { name } => name,
        At::Set { name, value } => {
            if name == "before_compile" {
                return unsupported("@before_compile within code, outside the module's body");
            }
            let Some(module) = e.module.clone() else {
                return unsupported("@ outside a module, which raises");
            };
            let (expanded, s, e) = expand(value, s, e)?;
            e.counter.set(e.counter.get() + 1);
            e.tracker
                .borrow_mut()
                .remote_dispatch("Elixir.Module", Mode::Compile);
            let at_line = Term::keywords(vec![("line", Term::int(line))]);
            let dot = Term::call(
                Term::atom("."),
                at_line.clone(),
                Term::list(vec![
                    Term::atom("Elixir.Module"),
                    Term::atom("__put_attribute__"),
                ]),
            );
            let call_args = vec![
                Term::atom(&module),
                Term::atom(name),
                expanded,
                Term::int(line),
                Term::list(vec![]),
            ];
            return Ok((Term::call(dot, at_line, Term::list(call_args)), s, e));
        }
        At::Spec { .. } => {
            if e.module.is_some() && e.function.is_none() && e.loader.is_some() {
                return Ok((Term::atom("ok"), s, e));
            }
            return unsupported("a typespec attribute set within code, outside the module's body");
        }
    };
    if e.function.is_none() {
        if name == "moduledoc" {
            return unsupported("@moduledoc read outside a function");
        }
        let Some(module) = e.module.clone() else {
            return unsupported("@ outside a module, which raises");
        };
        e.counter.set(e.counter.get() + 1);
        // The call's dispatch, as the expansion of the macro's result
        // traces it.
        e.tracker
            .borrow_mut()
            .remote_dispatch("Elixir.Module", Mode::Compile);
        let at_line = Term::keywords(vec![("line", Term::int(line))]);
        let dot = Term::call(
            Term::atom("."),
            at_line.clone(),
            Term::list(vec![
                Term::atom("Elixir.Module"),
                Term::atom("__get_attribute__"),
            ]),
        );
        let args = vec![
            Term::atom(&module),
            Term::atom(name),
            Term::int(line),
            Term::atom("true"),
        ];
        return Ok((Term::call(dot, at_line, Term::list(args)), s, e));
    }
    let quoted = read_quoted(name, line, &e)?;
    expand(&quoted, s, e)
}

/// The escaped value of an attribute read in a function, before
/// the caller decides how much of the quoted expression to expand.
pub(crate) fn read_quoted(name: &str, line: i64, e: &Env) -> Expanded<Term> {
    let value = e
        .attributes
        .borrow_mut()
        .read(name)
        .unwrap_or_else(|| Term::atom("nil"));
    let value = match (name, value) {
        ("moduledoc", Term::Tuple(parts)) if parts.len() == 2 => parts[1].clone(),
        (_, value) => value,
    };
    let escaped = escape_in(&value, e)?;
    e.counter.set(e.counter.get() + 1);
    Ok(linify(&escaped, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module_env() -> Env {
        let mut e = Env::new("nofile");
        e.module = Some("Elixir.A".into());
        e
    }

    fn call(name: &str, args: Term) -> Term {
        Term::call(Term::atom(name), Term::list(vec![]), args)
    }

    #[test]
    fn a_set_and_a_read_are_told_apart_by_the_argument() {
        let e = module_env();
        let set = [call("x", Term::list(vec![Term::int(1)]))];
        assert_eq!(
            at(&set, &e),
            Ok(At::Set {
                name: "x",
                value: &Term::int(1)
            })
        );
        let read = [call("x", Term::atom("nil"))];
        assert_eq!(at(&read, &e), Ok(At::Read { name: "x" }));
    }

    #[test]
    fn reserved_attributes_a_set_in_a_function_and_a_use_outside_a_module_stop() {
        let e = module_env();
        let doc = [call("doc", Term::list(vec![Term::binary("hi")]))];
        assert!(matches!(at(&doc, &e), Ok(At::Set { name: "doc", .. })));
        let typedoc = [call("typedoc", Term::list(vec![Term::binary("hi")]))];
        assert!(matches!(
            at(&typedoc, &e),
            Ok(At::Set {
                name: "typedoc",
                ..
            })
        ));
        let type_attr = [call("type", Term::list(vec![Term::atom("t")]))];
        assert!(matches!(
            at(&type_attr, &e),
            Ok(At::Spec { name: "type", .. })
        ));
        assert!(at(&[call("doc", Term::atom("nil"))], &e).is_err());
        assert!(at(&[call("typedoc", Term::atom("nil"))], &e).is_err());
        assert!(matches!(
            at(&[call("on_load", Term::list(vec![Term::atom("init")]))], &e),
            Ok(At::Set {
                name: "on_load",
                ..
            })
        ));
        assert!(!ordinary_attribute("on_load"));
        let mut in_function = module_env();
        in_function.function = Some(("f".into(), 0));
        let set = [call("x", Term::list(vec![Term::int(1)]))];
        assert!(at(&set, &in_function).is_err());
        assert!(at(&set, &Env::new("nofile")).is_err());
    }

    #[test]
    fn a_read_outside_a_function_calls_module_and_counts() {
        let e = module_env();
        let meta = Term::keywords(vec![("line", Term::int(4))]);
        let (call, _, e) =
            expand_call(&meta, &[call("x", Term::atom("nil"))], ExState::new(), e).unwrap();
        assert_eq!(e.counter.get(), 1);
        assert!(
            exnative_syntax::diff::elixir_like(&call).contains("__get_attribute__"),
            "{call:?}"
        );
    }
}
