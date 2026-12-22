//! Translate evaluator failures at a macro invocation. The definition
//! that failed can be a helper called by the macro, while the source
//! location belongs to the caller whose code triggered expansion.
use crate::kernel_source::KERNEL;
use crate::{Expanded, unsupported};
use exnative_eval::{Stop as Stopped, Value};
use exnative_syntax::diff::elixir_like;
use exnative_syntax::term::Term;

pub(super) fn failure<T>(
    stop: Stopped,
    receiver: &str,
    name: &str,
    arity: usize,
    call_meta: &Term,
) -> Expanded<T> {
    match stop {
        Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason,
            ..
        } if receiver == KERNEL && name == "defdelegate" => delegate_error(&reason, call_meta),
        Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason: Value::Map(fields),
            ..
        } if exnative_eval::value::get(&fields, &Value::atom("__exception__"))
            .is_some_and(|tag| matches!(tag, Value::Atom(name) if name == "true"))
            && matches!(exnative_eval::value::get(&fields, &Value::atom("__struct__")),
                Some(Value::Atom(name)) if name == "Elixir.RuntimeError") =>
        {
            let Some(Value::Binary(bytes)) =
                exnative_eval::value::get(&fields, &Value::atom("message"))
            else {
                return crate::raise("Elixir.RuntimeError");
            };
            crate::macro_error(call_meta, "RuntimeError", &String::from_utf8_lossy(bytes))
        }
        Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason: Value::Atom(reason),
            origin:
                Some(exnative_eval::Origin::Function {
                    module,
                    function,
                    arity,
                }),
        } if reason == "function_clause" && receiver != KERNEL && module != KERNEL => {
            let (Some(module), Some(function)) = (
                crate::quoted::inspect_atom(&module),
                crate::quoted::remote_name(&function),
            ) else {
                return crate::raise("Elixir.FunctionClauseError");
            };
            crate::macro_error(
                call_meta,
                "FunctionClauseError",
                &format!("no function clause matching in {module}.{function}/{arity}"),
            )
        }
        Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason: Value::Atom(reason),
            ..
        } if receiver == KERNEL
            && matches!(name, "if" | "unless")
            && reason == "Elixir.ArgumentError" =>
        {
            crate::macro_error(
                call_meta,
                "ArgumentError",
                &format!(
                    "invalid or duplicate keys for {name}, only \"do\" and an optional \"else\" are permitted"
                ),
            )
        }
        Stopped::Raised {
            class: exnative_eval::Class::Error,
            reason: Value::Atom(reason),
            ..
        } if receiver == KERNEL
            && matches!(
                (name, reason.as_str()),
                ("sigil_r" | "sigil_R", "Elixir.Regex.CompileError")
                    | (
                        "get_in"
                            | "pop_in"
                            | "..//"
                            | "sigil_D"
                            | "sigil_T"
                            | "sigil_N"
                            | "sigil_U",
                        "Elixir.ArgumentError"
                    )
            ) =>
        {
            crate::raise(&reason)
        }
        stop => unsupported(format!(
            "cannot evaluate {receiver}.{name}/{arity}: {}",
            why(stop),
        )),
    }
}

pub(super) fn why(stop: Stopped) -> String {
    match stop {
        Stopped::Unsupported(why) => why,
        Stopped::Raised { reason, .. } => match reason.to_term() {
            Some(reason) => format!("it raises {}", elixir_like(&reason)),
            None => "it raises".to_owned(),
        },
    }
}

fn delegate_error<T>(reason: &Value, call_meta: &Term) -> Expanded<T> {
    let message = match reason {
        Value::Atom(error) if error == "missing_delegate_target" => {
            "expected to: to be given as argument".to_owned()
        }
        Value::Atom(error) if error == "recursive_delegate" => concat!(
            "defdelegate function is calling itself, which will lead to an infinite loop. ",
            "You should either change the value of the :to option or specify the :as option"
        )
        .to_owned(),
        Value::Tuple(items) => {
            let [Value::Atom(tag), guard] = items.as_slice() else {
                return unsupported("unsupported defdelegate/2 arguments");
            };
            if tag != "delegate_guard" {
                return unsupported("unsupported defdelegate/2 arguments");
            }
            let Some(test) = guard
                .to_term()
                .and_then(|term| crate::quoted::to_string(&term))
            else {
                return crate::raise("Elixir.ArgumentError");
            };
            format!("guards are not allowed in defdelegate/2, got: when {test}")
        }
        _ => return unsupported("unsupported defdelegate/2 arguments"),
    };
    crate::macro_error(call_meta, "ArgumentError", &message)
}
