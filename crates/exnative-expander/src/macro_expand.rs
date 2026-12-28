//! Macro.expand/2 for a running macro, from the public contract and
//! pinned expansion examples. Expand the outermost expression repeatedly,
//! leaving the arguments of an ordinary call in their original form.

mod helpers;

use std::rc::Rc;

use exnative_eval::{Evaluated, Host, Value};
use exnative_syntax::term::Term;

use crate::at_macro::{self, At};
use crate::dispatch::{self, Alias, Import};
use crate::meta::{atom, line, list, triple};
use crate::state::{Env, ExState};
use crate::{Expanded, lexical, macros, sha256, unsupported};
use exnative_syntax::nfc;

pub(crate) use helpers::{code_string_to_quoted, is_body_macro, unwrap_kernel_def};

#[derive(Debug)]
struct Expansion {
    env: Env,
    caller: Value,
    visible_vars: Vec<(String, String)>,
    counters: std::cell::RefCell<Vec<Vec<i64>>>,
}

pub(crate) fn host(env: &Env, caller: &Value, state: Option<&ExState>) -> Rc<dyn Host> {
    let mut env = env.clone();
    env.macro_expand_depth += 1;
    let visible_vars = state
        .map(|s| {
            s.read
                .keys()
                .filter_map(|(name, context)| {
                    Some((name.clone(), context.strip_prefix(':')?.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default();
    Rc::new(Expansion {
        env,
        caller: caller.clone(),
        visible_vars,
        counters: std::cell::RefCell::new(Vec::new()),
    })
}

impl Host for Expansion {
    fn call(&self, module: &str, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        if (matches!(
            module,
            "Elixir.Module"
                | "Elixir.Application"
                | "Elixir.File"
                | "Elixir.Path"
                | "Elixir.Mix"
                | "Elixir.Mix.Project"
                | "Elixir.IO"
        ) || (module == "Elixir.Code"
            && matches!(
                function,
                "ensure_compiled"
                    | "ensure_loaded"
                    | "ensure_loaded?"
                    | "ensure_compiled?"
                    | "loaded?"
                    | "ensure_compiled!"
            ))
            || (module == "Elixir.Kernel" && function == "function_exported?")
            || (module == "erlang" && matches!(function, "function_exported" | "whereis")))
            && let Some(name) = self.env.module.as_deref()
            && let Some(result) =
                crate::attributes::host(name, &self.env).call(module, function, args)
        {
            return Some(result);
        }
        if module == "Elixir.Record"
            && let Some(result) =
                crate::attributes::record::call(function, args, self.env.loader.as_ref())
        {
            return Some(result);
        }
        if module == "Elixir.EEx"
            && let Some(result) =
                crate::attributes::eex::call(function, args, self.env.loader.as_ref())
        {
            return Some(result);
        }
        // These operations take only byte slices. The SDK macros compose
        // them with Base.encode16, which runs from our library sources.
        if !self.env.compiled.contains_key(module) {
            match (module, function, args) {
                ("crypto", "hash", [Value::Atom(algorithm), Value::Binary(input)])
                    if algorithm == "sha256" =>
                {
                    return Some(Ok(Value::Binary(sha256::digest(input).to_vec())));
                }
                ("unicode", "characters_to_nfc_binary", [Value::Binary(input)]) => {
                    let text = std::str::from_utf8(input).ok()?;
                    return Some(Ok(Value::Binary(nfc(text).into_bytes())));
                }
                ("Elixir.String", "upcase", [Value::Binary(input)]) => {
                    let text = std::str::from_utf8(input).ok()?;
                    return Some(Ok(Value::Binary(text.to_uppercase().into_bytes())));
                }
                _ => {}
            }
        }
        if module == "counters"
            && let Some(result) = helpers::counters_call(function, args, &self.counters)
        {
            return Some(result);
        }
        if module == "Elixir.Macro.Env"
            && let Some(result) =
                helpers::macro_env_call(function, args, &self.caller, &self.env, &self.visible_vars)
        {
            return Some(result);
        }
        if (module, function) == ("Elixir.Code", "eval_string")
            && let [Value::Binary(source)] = args
        {
            return Some(eval_string(source, &self.env));
        }
        if (module, function) == ("Elixir.Code", "can_await_module_compilation?") && args.is_empty()
        {
            return Some(Ok(Value::boolean(false)));
        }
        if module == "Elixir.Code" && matches!(function, "string_to_quoted" | "string_to_quoted!") {
            let bang = function.ends_with('!');
            match args {
                [Value::Binary(src)] => {
                    return Some(helpers::code_string_to_quoted(src, None, bang));
                }
                [Value::Binary(src), opts] => {
                    return Some(helpers::code_string_to_quoted(src, Some(opts), bang));
                }
                _ => {}
            }
        }
        if (module, function) == ("Elixir.Macro", "escape") {
            return Some(escape_in_module(
                args,
                &self.env.loaded,
                self.env.module.as_deref(),
                Some(&self.env.defined),
            ));
        }
        if (module, function) == ("Elixir.Macro", "to_string")
            && let [ast] = args
        {
            let Some(term) = ast.to_term() else {
                return Some(exnative_eval::unsupported(
                    "Macro.to_string/1 on a function",
                ));
            };
            let text = crate::quoted::to_string(&term).unwrap_or_else(|| format!("{term:?}"));
            return Some(Ok(Value::Binary(text.into_bytes())));
        }
        if (module, function) == ("Elixir.Macro", "unique_var")
            && let [Value::Atom(var_name), Value::Atom(context)] = args
        {
            let counter = self.env.counter.get();
            self.env.counter.set(counter + 1);
            return Some(Ok(Value::tuple(vec![
                Value::atom(var_name),
                Value::list(vec![Value::tuple(vec![
                    Value::atom("counter"),
                    Value::Int(counter),
                ])]),
                Value::atom(context),
            ])));
        }
        if module != "Elixir.Macro"
            || !matches!(
                function,
                "expand" | "expand_once" | "expand_literal" | "expand_literals"
            )
        {
            return None;
        }
        let [expr, caller] = args else {
            return None;
        };
        if self.env.macro_expand_depth > 64 {
            return Some(exnative_eval::unsupported(
                "Macro.expand nested more than 64 calls deep",
            ));
        }
        let Some(env) = helpers::caller_env(caller, &self.caller, &self.env) else {
            return Some(exnative_eval::unsupported(
                "Macro.expand with a different environment",
            ));
        };
        let Some(ast) = expr.to_term() else {
            return Some(exnative_eval::unsupported("Macro.expand on a function"));
        };
        let expanded = match function {
            "expand_once" => once(&ast, &env).map(|opt| opt.unwrap_or(ast)),
            "expand_literal" | "expand_literals" => helpers::expand_literals(ast, &env),
            _ => root(ast, &env),
        };
        Some(match expanded {
            Ok(quoted) => match Value::from_term(&quoted) {
                Some(value) => Ok(value),
                None => exnative_eval::unsupported(
                    "Macro.expand returned code the evaluator cannot hold",
                ),
            },
            Err(stop) => exnative_eval::unsupported(format!("Macro.expand stopped: {stop:?}")),
        })
    }
}

/// Code.eval_string/1 reached while interpreting a macro. The expression
/// has no access to the caller's variables, aliases or source loader.
/// No host process runs the supplied string.
fn eval_string(source: &[u8], caller: &Env) -> Evaluated<Value> {
    use exnative_eval::{evaluate_with_bindings, unsupported};
    use exnative_syntax::parse::{Options, string_to_quoted};

    let Ok(text) = std::str::from_utf8(source) else {
        return unsupported("non-UTF-8 source for Code.eval_string");
    };
    let options = Options {
        columns: false,
        token_metadata: false,
    };
    let Ok(quoted) = string_to_quoted(text, "nofile", options) else {
        return unsupported("Code.eval_string source did not parse");
    };
    let mut env = Env::new("nofile");
    env.library = caller.library.clone();
    env.macro_expand_depth = caller.macro_expand_depth;
    let (expr, state, env) = crate::expand::expand(&quoted, crate::state::ExState::new(), env)
        .map_err(|stop| {
            exnative_eval::Stop::Unsupported(format!("expanding Code.eval_string: {stop:?}"))
        })?;
    if !env.warnings.borrow().list.is_empty() {
        return unsupported("warnings in Code.eval_string");
    }
    let program = env.library.program();
    let (result, mut bindings) = evaluate_with_bindings(&program, "nil", &expr)?;
    // The pinned frontend emits small bindings in reverse key order.
    // A larger map has hash order, which we cannot reproduce.
    let mut visible = Vec::new();
    for ((name, context), version) in state.read.into_iter().rev() {
        if context != ":nil" {
            continue;
        }
        let key = Value::atom(&name);
        let Some(value) = bindings.remove(&(name, version)) else {
            return unsupported("an unavailable binding in Code.eval_string");
        };
        visible.push(Value::tuple(vec![key, value]));
    }
    if visible.len() > 32 {
        return unsupported("a Code.eval_string binding with more than 32 keys");
    }
    Ok(Value::tuple(vec![result, Value::list(visible)]))
}

fn root(mut form: Term, e: &Env) -> Expanded<Term> {
    // A macro can return another call to itself indefinitely.
    for _ in 0..256 {
        match once(&form, e)? {
            Some(expanded) => form = expanded,
            None => return Ok(form),
        }
    }
    unsupported("Macro.expand exceeded 256 successive root expansions")
}

pub(crate) fn once(form: &Term, e: &Env) -> Expanded<Option<Term>> {
    let Some((head, meta, rest)) = triple(form) else {
        return Ok(None);
    };
    if atom(head) == Some("__MODULE__") && atom(rest).is_some() {
        return Ok(Some(Term::atom(e.module.as_deref().unwrap_or("nil"))));
    }
    let Some(args) = list(rest) else {
        return Ok(None);
    };
    match atom(head) {
        Some("__aliases__") => {
            let module = match dispatch::expand_or_concat(meta, args, e)? {
                Alias::Module(module) => module,
                Alias::Concat(head, mut tail) => {
                    let first = root(head, e)?;
                    if atom(&first).is_none() {
                        return Ok(None);
                    }
                    tail.insert(0, first);
                    dispatch::concat(&tail)?
                }
            };
            lexical::source_alias(meta, &module, e);
            Ok(Some(Term::atom(&module)))
        }
        Some(name) => local(name, meta, args, e),
        None => {
            let Some((Term::Atom(dot), _, parts)) = triple(head) else {
                return Ok(None);
            };
            let Some([receiver, Term::Atom(name)]) = list(parts) else {
                return Ok(None);
            };
            if dot != "." {
                return Ok(None);
            }
            let Term::Atom(receiver) = root(receiver.clone(), e)? else {
                return Ok(None);
            };
            let Some(payload) = macros::required_macro(meta, &receiver, name, args.len(), e) else {
                return Ok(None);
            };
            macros::run_quoted(meta, &receiver, &payload, name, args, false, e, None).map(Some)
        }
    }
}

fn local(name: &str, meta: &Term, args: &[Term], e: &Env) -> Expanded<Option<Term>> {
    let arity = args.len();
    let own = macros::is_local_macro(name, arity, e);
    let import = match dispatch::dispatch_quoted(meta, name, arity, e) {
        Some(import) => import?,
        None => {
            // Looking at a function call must not mark its import used.
            let key = (name.to_owned(), arity);
            if !own && !e.macros.iter().any(|(_, set)| set.contains(&key)) {
                return Ok(None);
            }
            let import = dispatch::dispatch_import(meta, name, arity, e)?;
            if own && import != Import::Local {
                return unsupported("a local macro conflicts with an import in Macro.expand");
            }
            import
        }
    };
    match import {
        Import::Macro { .. } => {
            let At::Read { name } = at_macro::at(args, e)? else {
                return unsupported("Macro.expand on an attribute assignment");
            };
            if e.function.is_none() {
                return at_macro::expand_call(meta, args, crate::state::ExState::new(), e.clone())
                    .map(|(expanded, _, _)| Some(expanded));
            }
            at_macro::read_quoted(name, line(meta), e).map(Some)
        }
        Import::Defined { receiver, payload } => {
            macros::run_quoted(meta, &receiver, &payload, name, args, true, e, None).map(Some)
        }
        Import::Local if own => macros::local_quoted(meta, name, args, e, None).map(Some),
        Import::Local | Import::Function { .. } => Ok(None),
    }
}

/// Escape a value in a macro body or an unquoted definition fragment.
pub(crate) fn escape_in_module(
    args: &[Value],
    loaded: &Rc<std::collections::BTreeMap<String, Option<crate::state::Exports>>>,
    module: Option<&str>,
    defined: Option<&crate::functions::SharedDefinitions>,
) -> Evaluated<Value> {
    let (value, unquote) = match args {
        [value] => (value, false),
        [value, Value::List { items, tail: None }] => match items.as_slice() {
            [] => (value, false),
            [Value::Tuple(pair)] => match pair.as_slice() {
                [Value::Atom(key), Value::Atom(flag)]
                    if key == "unquote" && matches!(flag.as_str(), "true" | "false") =>
                {
                    (value, flag == "true")
                }
                _ => return exnative_eval::unsupported("Macro.escape/2 with those options"),
            },
            _ => return exnative_eval::unsupported("Macro.escape/2 with those options"),
        },
        _ => return exnative_eval::unsupported("invalid Macro.escape arguments"),
    };
    let mut env = Env::new("nofile");
    env.loaded = Rc::clone(loaded);
    env.module = module.map(str::to_owned);
    if let Some(defined) = defined {
        env.defined = Rc::clone(defined);
    }
    match crate::attributes::attr_value::value_to_term(value)
        .and_then(|term| crate::attributes::quoted::quote_term(&term, Some(&env), unquote).ok())
        .and_then(|ast| Value::from_term(&ast))
    {
        Some(quoted) => Ok(quoted),
        None => exnative_eval::unsupported("a value Macro.escape cannot quote"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use exnative_eval::Stop;

    #[test]
    fn only_answers_for_the_current_caller_and_limits_reentry() {
        let mut env = Env::new("nofile");
        let args = [Value::Int(1), Value::nil()];
        let call = |env: &Env, caller| {
            host(env, &caller, None)
                .call("Elixir.Macro", "expand", &args)
                .unwrap()
        };
        assert!(matches!(call(&env, Value::nil()), Ok(Value::Int(1))));
        assert!(matches!(
            call(&env, Value::atom("other")),
            Err(Stop::Unsupported(_))
        ));
        env.macro_expand_depth = 64;
        assert!(matches!(
            call(&env, Value::nil()),
            Err(Stop::Unsupported(_))
        ));
    }

    #[test]
    fn accepts_caller_with_updated_function_or_line() {
        let env = Env::new("nofile");
        let base_caller = Value::map(vec![
            (Value::atom("__struct__"), Value::atom("Elixir.Macro.Env")),
            (Value::atom("function"), Value::nil()),
            (Value::atom("line"), Value::Int(1)),
            (Value::atom("module"), Value::atom("Elixir.Demo")),
        ]);
        let updated = Value::map(vec![
            (Value::atom("__struct__"), Value::atom("Elixir.Macro.Env")),
            (
                Value::atom("function"),
                Value::tuple(vec![Value::atom("channel"), Value::Int(3)]),
            ),
            (Value::atom("line"), Value::Int(42)),
            (Value::atom("module"), Value::atom("Elixir.Demo")),
        ]);
        let different_module = Value::map(vec![
            (Value::atom("__struct__"), Value::atom("Elixir.Macro.Env")),
            (Value::atom("function"), Value::nil()),
            (Value::atom("line"), Value::Int(1)),
            (Value::atom("module"), Value::atom("Elixir.Other")),
        ]);
        let h = host(&env, &base_caller, None);
        assert!(matches!(
            h.call("Elixir.Macro", "expand", &[Value::Int(1), updated]),
            Some(Ok(Value::Int(1)))
        ));
        assert!(matches!(
            h.call("Elixir.Macro", "expand", &[Value::Int(1), different_module]),
            Some(Err(Stop::Unsupported(_)))
        ));
    }
}
