//! Helper routines for `Macro.expand*` caller matching, literal expansion,
//! and module-body macro detection.

use exnative_eval::Value;
use exnative_eval::order::exactly_equal;
use exnative_eval::value::get;
use exnative_syntax::term::Term;

use crate::meta::{atom, list, triple};
use crate::state::{Context, Env};
use crate::{Expanded, macros};

pub(super) fn expand_literals(form: Term, e: &Env) -> Expanded<Term> {
    match form {
        Term::List { items, tail: None } => items
            .into_iter()
            .map(|item| expand_literals(item, e))
            .collect::<Expanded<Vec<_>>>()
            .map(Term::list),
        Term::Tuple(mut parts) if parts.len() == 2 => {
            let right = expand_literals(parts.pop().unwrap(), e)?;
            let left = expand_literals(parts.pop().unwrap(), e)?;
            Ok(Term::Tuple(vec![left, right]))
        }
        Term::Tuple(mut parts) if parts.len() == 3 => {
            if let Term::Atom(ref head) = parts[0] {
                match head.as_str() {
                    "__aliases__" => return super::root(Term::Tuple(parts), e),
                    "__MODULE__" if matches!(parts[2], Term::Atom(_)) => {
                        return super::root(Term::Tuple(parts), e);
                    }
                    "{}" => {
                        let args = parts.pop().unwrap();
                        let meta = parts.pop().unwrap();
                        let h = parts.pop().unwrap();
                        let args = match args {
                            Term::List { items, tail: None } => Term::list(
                                items
                                    .into_iter()
                                    .map(|item| expand_literals(item, e))
                                    .collect::<Expanded<Vec<_>>>()?,
                            ),
                            other => other,
                        };
                        return Ok(Term::Tuple(vec![h, meta, args]));
                    }
                    "%{}" => {
                        let args = parts.pop().unwrap();
                        let meta = parts.pop().unwrap();
                        let h = parts.pop().unwrap();
                        let args = match args {
                            Term::List { items, tail: None } => Term::list(
                                items
                                    .into_iter()
                                    .map(|item| match item {
                                        Term::Tuple(pair) if pair.len() == 2 => {
                                            expand_literals(Term::Tuple(pair), e)
                                        }
                                        other => Ok(other),
                                    })
                                    .collect::<Expanded<Vec<_>>>()?,
                            ),
                            other => other,
                        };
                        return Ok(Term::Tuple(vec![h, meta, args]));
                    }
                    "%" => {
                        let args = parts.pop().unwrap();
                        let meta = parts.pop().unwrap();
                        let h = parts.pop().unwrap();
                        let args = match args {
                            Term::List {
                                mut items,
                                tail: None,
                            } if items.len() == 2 => {
                                let map = expand_literals(items.pop().unwrap(), e)?;
                                let name = expand_literals(items.pop().unwrap(), e)?;
                                Term::list(vec![name, map])
                            }
                            other => other,
                        };
                        return Ok(Term::Tuple(vec![h, meta, args]));
                    }
                    _ => {}
                }
            }
            Ok(Term::Tuple(parts))
        }
        other => Ok(other),
    }
}

/// True when a module-body call should expand via `macro_expand::once` so its
/// emitted declarations (`def`, `defstruct`, `for`, `if`, etc.) flatten into
/// the enclosing module body.
pub(crate) fn is_body_macro(head: &Term, meta: &Term, args: &Term, e: &Env) -> bool {
    if triple(head).is_some_and(|(dot, _, _)| atom(dot) == Some(".")) {
        return true;
    }
    let Some(name) = atom(head) else {
        return false;
    };
    if matches!(name, "use" | "defdelegate" | "|>") {
        return true;
    }
    if matches!(
        name,
        "alias"
            | "require"
            | "import"
            | "defguard"
            | "defguardp"
            | "defoverridable"
            | "defprotocol"
            | "defimpl"
            | "defmodule"
            | "defstruct"
            | "defexception"
            | "for"
            | "if"
            | "unless"
            | "@"
    ) {
        return false;
    }
    let Some(items) = list(args) else {
        return false;
    };
    let arity = items.len();
    if let Some(receiver) = crate::dispatch::quoted_receiver(meta, arity).and_then(atom) {
        return receiver != "Elixir.Kernel";
    }
    macros::is_local_macro(name, arity, e)
        || e.macros.iter().any(|(m, set)| {
            m != "Elixir.Kernel" && set.iter().any(|(n, a)| n == name && *a == arity)
        })
}

/// Unwrap a qualified `Kernel.def`/`defp`/`defmacro`/`defmacrop` call (as
/// emitted by `Phoenix.Component.Declarative`) into an unqualified declaration.
pub(crate) fn unwrap_kernel_def(form: &Term, e: &Env) -> Option<Term> {
    let (head, meta, args) = triple(form)?;
    let (dot, _, parts) = triple(head)?;
    if atom(dot) != Some(".") {
        return None;
    }
    let [receiver, Term::Atom(name)] = list(parts)? else {
        return None;
    };
    if !crate::kernel_macros::defines_function(name) {
        return None;
    }
    let is_kernel = match receiver {
        Term::Atom(m) => m == "Elixir.Kernel",
        _ => {
            let (h, m, a) = triple(receiver)?;
            atom(h) == Some("__aliases__")
                && matches!(
                    crate::dispatch::expand_or_concat(m, list(a)?, e).ok(),
                    Some(crate::dispatch::Alias::Module(ref target)) if target == "Elixir.Kernel"
                )
        }
    };
    is_kernel.then(|| Term::call(Term::atom(name), meta.clone(), args.clone()))
}

/// Allow `Macro.expand/2` on the current caller or a shallow update of its
/// `function`, `line`, or `context` fields (as used by `Phoenix.Socket`,
/// `Phoenix.Router`, `Phoenix.Controller`, and `Phoenix.LiveView`).
pub(super) fn caller_env(caller: &Value, expected: &Value, base: &Env) -> Option<Env> {
    if exactly_equal(caller, expected) {
        return Some(base.clone());
    }
    let (Value::Map(actual), Value::Map(base_map)) = (caller, expected) else {
        return None;
    };
    if actual.len() != base_map.len() {
        return None;
    }
    let mut env = base.clone();
    for (key, value) in actual {
        let expected_val = get(base_map, key)?;
        if exactly_equal(value, expected_val) {
            continue;
        }
        match key {
            Value::Atom(name) if name == "function" => match value {
                Value::Atom(atom) if atom == "nil" => env.function = None,
                Value::Tuple(parts) if parts.len() == 2 => {
                    let (Value::Atom(fun), Value::Int(arity)) = (&parts[0], &parts[1]) else {
                        return None;
                    };
                    env.function = Some((fun.clone(), usize::try_from(*arity).ok()?));
                }
                _ => return None,
            },
            Value::Atom(name) if name == "line" => match value {
                Value::Int(line) => env.line = *line,
                _ => return None,
            },
            Value::Atom(name) if name == "context" => match value {
                Value::Atom(atom) if atom == "nil" => env.context = Context::None,
                Value::Atom(atom) if atom == "match" => env.context = Context::Match,
                Value::Atom(atom) if atom == "guard" => env.context = Context::Guard,
                _ => return None,
            },
            _ => return None,
        }
    }
    Some(env)
}

pub(super) fn macro_env_call(
    function: &str,
    args: &[Value],
    expected_caller: &Value,
    base: &Env,
    visible_vars: &[(String, String)],
) -> Option<exnative_eval::Evaluated<Value>> {
    match (function, args) {
        ("in_guard?", [Value::Map(env)]) => {
            let context = get(env, &Value::atom("context"))?;
            Some(Ok(Value::boolean(
                matches!(context, Value::Atom(name) if name == "guard"),
            )))
        }
        ("in_match?", [Value::Map(env)]) => {
            let context = get(env, &Value::atom("context"))?;
            Some(Ok(Value::boolean(
                matches!(context, Value::Atom(name) if name == "match"),
            )))
        }
        ("has_var?", [caller, Value::Tuple(pair)]) if pair.len() == 2 => {
            let _ = caller_env(caller, expected_caller, base)?;
            let (Value::Atom(name), Value::Atom(ctx)) = (&pair[0], &pair[1]) else {
                return Some(Ok(Value::boolean(false)));
            };
            let found = visible_vars.iter().any(|(v, c)| v == name && c == ctx);
            Some(Ok(Value::boolean(found)))
        }
        ("vars", [caller]) => {
            let _ = caller_env(caller, expected_caller, base)?;
            let entries = visible_vars
                .iter()
                .map(|(v, c)| Value::tuple(vec![Value::atom(v), Value::atom(c)]))
                .collect();
            Some(Ok(Value::list(entries)))
        }
        ("required?", [caller, Value::Atom(module)]) => {
            let env = caller_env(caller, expected_caller, base)?;
            Some(Ok(Value::boolean(env.requires.iter().any(|r| r == module))))
        }
        ("lookup_import", [caller, Value::Tuple(pair)]) if pair.len() == 2 => {
            let env = caller_env(caller, expected_caller, base)?;
            let (Value::Atom(name), Value::Int(arity)) = (&pair[0], &pair[1]) else {
                return Some(Ok(Value::list(vec![])));
            };
            let Ok(arity) = usize::try_from(*arity) else {
                return Some(Ok(Value::list(vec![])));
            };
            let mut found = Vec::new();
            for (module, exports) in env.functions.iter() {
                if exports.iter().any(|(n, a)| n == name && *a == arity) {
                    found.push(Value::tuple(vec![
                        Value::atom("function"),
                        Value::atom(module),
                    ]));
                }
            }
            for (module, exports) in env.macros.iter() {
                if exports.iter().any(|(n, a)| n == name && *a == arity) {
                    found.push(Value::tuple(vec![
                        Value::atom("macro"),
                        Value::atom(module),
                    ]));
                }
            }
            Some(Ok(Value::list(found)))
        }
        ("stacktrace", [Value::Map(env)]) => {
            let file = match get(env, &Value::atom("file")) {
                Some(Value::Binary(b)) => std::str::from_utf8(b).unwrap_or("nofile"),
                _ => "nofile",
            };
            let line = match get(env, &Value::atom("line")) {
                Some(Value::Int(n)) => *n,
                _ => 0,
            };
            let file_chars = Value::list(
                file.chars()
                    .map(|ch| Value::Int(i64::from(ch as u32)))
                    .collect(),
            );
            let loc = Value::list(vec![
                Value::tuple(vec![Value::atom("file"), file_chars]),
                Value::tuple(vec![Value::atom("line"), Value::Int(line)]),
            ]);
            let entry = match (
                get(env, &Value::atom("module")),
                get(env, &Value::atom("function")),
            ) {
                (Some(Value::Atom(m)), Some(Value::Tuple(parts)))
                    if m != "nil" && parts.len() == 2 =>
                {
                    Value::tuple(vec![
                        Value::atom(m),
                        parts[0].clone(),
                        parts[1].clone(),
                        loc,
                    ])
                }
                (Some(Value::Atom(m)), _) if m != "nil" => Value::tuple(vec![
                    Value::atom(m),
                    Value::atom("__MODULE__"),
                    Value::Int(0),
                    loc,
                ]),
                _ => Value::tuple(vec![
                    Value::atom("elixir_compiler"),
                    Value::atom("__FILE__"),
                    Value::Int(1),
                    loc,
                ]),
            };
            Some(Ok(Value::list(vec![entry])))
        }
        _ => None,
    }
}

pub(super) fn counters_call(
    function: &str,
    args: &[Value],
    counters: &std::cell::RefCell<Vec<Vec<i64>>>,
) -> Option<exnative_eval::Evaluated<Value>> {
    const TAG: &str = "__exn_counter__";
    let resolve = |handle: &Value, index: i64| -> Option<(usize, usize)> {
        let Value::Tuple(parts) = handle else {
            return None;
        };
        let [Value::Atom(tag), Value::Int(id)] = parts.as_slice() else {
            return None;
        };
        if tag != TAG {
            return None;
        }
        let id = usize::try_from(*id).ok()?;
        let slot = usize::try_from(index.checked_sub(1)?).ok()?;
        Some((id, slot))
    };
    match (function, args) {
        ("new", [Value::Int(size), _opts]) if *size >= 1 => {
            let mut table = counters.borrow_mut();
            let id = table.len();
            table.push(vec![0; *size as usize]);
            Some(Ok(Value::tuple(vec![
                Value::atom(TAG),
                Value::Int(id as i64),
            ])))
        }
        ("get", [handle, Value::Int(idx)]) => {
            let (id, slot) = resolve(handle, *idx)?;
            let table = counters.borrow();
            let value = *table.get(id)?.get(slot)?;
            Some(Ok(Value::Int(value)))
        }
        ("add", [handle, Value::Int(idx), Value::Int(delta)]) => {
            let (id, slot) = resolve(handle, *idx)?;
            let mut table = counters.borrow_mut();
            let cell = table.get_mut(id)?.get_mut(slot)?;
            *cell = cell.wrapping_add(*delta);
            Some(Ok(Value::atom("ok")))
        }
        ("sub", [handle, Value::Int(idx), Value::Int(delta)]) => {
            let (id, slot) = resolve(handle, *idx)?;
            let mut table = counters.borrow_mut();
            let cell = table.get_mut(id)?.get_mut(slot)?;
            *cell = cell.wrapping_sub(*delta);
            Some(Ok(Value::atom("ok")))
        }
        ("put", [handle, Value::Int(idx), Value::Int(val)]) => {
            let (id, slot) = resolve(handle, *idx)?;
            let mut table = counters.borrow_mut();
            let cell = table.get_mut(id)?.get_mut(slot)?;
            *cell = *val;
            Some(Ok(Value::atom("ok")))
        }
        _ => None,
    }
}

pub(crate) fn code_string_to_quoted(
    source: &[u8],
    opts: Option<&Value>,
    bang: bool,
) -> exnative_eval::Evaluated<Value> {
    use exnative_syntax::parse::{Options, string_to_quoted};
    let Ok(text) = std::str::from_utf8(source) else {
        return exnative_eval::unsupported("Code.string_to_quoted on non-UTF-8 binary");
    };
    let mut file = "nofile".to_owned();
    let mut columns = false;
    if let Some(Value::List { items, tail: None }) = opts {
        for item in items {
            if let Value::Tuple(parts) = item
                && parts.len() == 2
                && let Value::Atom(k) = &parts[0]
            {
                if k == "file"
                    && let Value::Binary(b) = &parts[1]
                    && let Ok(s) = std::str::from_utf8(b)
                {
                    file = s.to_owned();
                } else if k == "columns"
                    && let Value::Atom(b) = &parts[1]
                {
                    columns = b == "true";
                }
            }
        }
    }
    let options = Options {
        columns,
        token_metadata: false,
    };
    match string_to_quoted(text, &file, options) {
        Ok(term) => {
            let Some(val) = Value::from_term(&term) else {
                return exnative_eval::unsupported("Code.string_to_quoted unrepresentable AST");
            };
            Ok(if bang {
                val
            } else {
                Value::tuple(vec![Value::atom("ok"), val])
            })
        }
        Err(err) => {
            if bang {
                exnative_eval::unsupported(format!("Code.string_to_quoted! failed: {err:?}"))
            } else {
                Ok(Value::tuple(vec![
                    Value::atom("error"),
                    Value::tuple(vec![
                        Value::list(vec![]),
                        Value::Binary(format!("{err:?}").into_bytes()),
                        Value::Binary(Vec::new()),
                    ]),
                ]))
            }
        }
    }
}
