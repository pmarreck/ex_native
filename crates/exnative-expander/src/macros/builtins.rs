//! Independent macro providers. Only an invocation of a bundled child
//! macro needs the private child specification builder in its evaluator.
use super::{Env, Expanded, Program, Rc, Term, unsupported, why};

const CHILDREN: &[&str] = &[
    "Elixir.Agent",
    "Elixir.Task",
    "Elixir.Supervisor",
    "Elixir.DynamicSupervisor",
];

thread_local! {
    static INTEGER: Option<Rc<Term>> = integer_guards();
    static ASSERTIONS: Option<Rc<Term>> = builtin("Elixir.ExUnit.Assertions", "assertions.ex", include_str!("assertions.ex"));
    static SERVER: Option<Rc<Term>> = builtin("Elixir.GenServer", "gen_server.ex", include_str!("gen_server.ex"));
    static APPLICATION: Option<Rc<Term>> = builtin("Elixir.Application", "application.ex", include_str!("application.ex"));
    static LOGGER: Option<Rc<Term>> = builtin("Elixir.Logger", "logger.ex", include_str!("logger.ex"));
    static RECORD: Option<Rc<Term>> = builtin("Elixir.Record", "record.ex", include_str!("record.ex"));
    static EEX: Option<Rc<Term>> = builtin("Elixir.EEx", "eex.ex", include_str!("eex.ex"));
    static MIX_TASKS: std::collections::BTreeMap<String, Rc<Term>> = builtin_modules("mix_task.ex", include_str!("mix_task.ex"))
        .expect("bundled macro source mix_task.ex must expand");
    static TREES: std::collections::BTreeMap<String,Rc<Term>> = builtin_modules("children.ex", include_str!("children.ex"))
        .expect("bundled macro source children.ex must expand");
}

pub(super) fn provider(receiver: &str) -> Option<Rc<Term>> {
    match receiver {
        "Elixir.Integer" => INTEGER.with(Clone::clone),
        "Elixir.ExUnit.Assertions" => ASSERTIONS.with(Clone::clone),
        "Elixir.GenServer" => SERVER.with(Clone::clone),
        "Elixir.Application" => APPLICATION.with(Clone::clone),
        "Elixir.Logger" => LOGGER.with(Clone::clone),
        "Elixir.Record" => RECORD.with(Clone::clone),
        "Elixir.EEx" => EEX.with(Clone::clone),
        "Elixir.Mix.Task" | "Elixir.Mix.Task.Compiler" | "Elixir.Mix.Generator" => {
            MIX_TASKS.with(|m| m.get(receiver).cloned())
        }
        name if CHILDREN.contains(&name) => TREES.with(|m| m.get(name).cloned()),
        _ => None,
    }
}

pub(super) fn dependencies(program: &mut Program, receiver: &str, payload: &Term) -> Expanded<()> {
    if (receiver == "Elixir.GenServer" || CHILDREN.contains(&receiver))
        && provider(receiver).is_some_and(|module| std::ptr::eq(module.as_ref(), payload))
    {
        const HELPER: &str = "Elixir.ExNative.Macros.ChildSpec";
        thread_local! {
            static CHILD: Option<Rc<Term>> = builtin(HELPER, "child_spec.ex", include_str!("child_spec.ex"));
        }
        let Some(child) = CHILD.with(Clone::clone) else {
            return unsupported("the child specification macro helper did not expand");
        };
        if let Err(stop) = program.load(HELPER, &child) {
            return unsupported(format!(
                "loading child specification overrides: {}",
                why(stop)
            ));
        }
    }
    Ok(())
}
fn integer_guards() -> Option<Rc<Term>> {
    let source = r#"
      defmodule Integer do
        defguard is_odd(n) when is_integer(n) and :erlang.band(n, 1) == 1
        defguard is_even(n) when is_integer(n) and :erlang.band(n, 1) == 0
      end
    "#;
    builtin("Elixir.Integer", "integer_guards.ex", source)
}

fn builtin(module: &str, file: &str, source: &str) -> Option<Rc<Term>> {
    builtin_modules(file, source)?.remove(module)
}

fn builtin_modules(
    file: &str,
    source: &str,
) -> Option<std::collections::BTreeMap<String, Rc<Term>>> {
    use crate::definitions::{self, Expansion};
    use exnative_syntax::parse::{Options, string_to_quoted};
    let forms = string_to_quoted(
        source,
        file,
        Options {
            columns: true,
            token_metadata: false,
        },
    )
    .ok()?;
    let Expansion::Modules { modules, .. } = definitions::expand_in(&forms, Env::new(file)).ok()?
    else {
        return None;
    };
    modules
        .into_iter()
        .map(|m| Some((m.name, Rc::new(m.payload.ok()?))))
        .collect()
}

#[test]
fn child_macro_sources_and_registration_agree() {
    let mut expected = CHILDREN.to_vec();
    expected.sort_unstable();
    TREES.with(|modules| {
        assert_eq!(
            modules.keys().map(String::as_str).collect::<Vec<_>>(),
            expected
        );
        for payload in modules.values() {
            assert!(super::defines_macro(payload, "__using__", 1));
        }
    });
    let assertions = provider("Elixir.ExUnit.Assertions").expect("assertion macros must expand");
    for (name, arity) in [
        ("assert", 1),
        ("assert_receive", 1),
        ("assert_receive", 2),
        ("assert_receive", 3),
        ("assert_received", 1),
        ("assert_received", 2),
        ("refute_received", 1),
        ("refute_received", 2),
    ] {
        assert!(
            super::defines_macro(&assertions, name, arity),
            "missing ExUnit.Assertions.{name}/{arity}"
        );
    }
    let logger = provider("Elixir.Logger").expect("bundled Logger macros must expand");
    for (name, arity) in crate::kernel::LOGGER_MACROS {
        assert!(
            super::defines_macro(&logger, name, *arity),
            "missing Logger.{name}/{arity}"
        );
    }
    let record = provider("Elixir.Record").expect("bundled Record macros must expand");
    for (name, arity) in [
        ("defrecord", 2),
        ("defrecord", 3),
        ("defrecordp", 2),
        ("defrecordp", 3),
        ("is_record", 1),
        ("is_record", 2),
    ] {
        assert!(
            super::defines_macro(&record, name, arity),
            "missing Record.{name}/{arity}"
        );
    }
    let eex = provider("Elixir.EEx").expect("bundled EEx macros must expand");
    for (name, arity) in crate::kernel::EEX_MACROS {
        assert!(
            super::defines_macro(&eex, name, *arity),
            "missing EEx.{name}/{arity}"
        );
    }
}
