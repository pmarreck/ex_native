// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_expand.erl and lib/elixir/src/elixir_aliases.erl.

//! The lexical directives `alias`, `require` and `import`, and their
//! multi-alias form `alias Base.{A, B}`: each changes the environment of
//! what comes after it, and expands to the module it names. In a module body or at a
//! file's top level Elixir writes a call that records the directive for
//! its unused warning instead, which no definition holds.

use exnative_syntax::term::Term;

use crate::dispatch;
use crate::expand::{Out, expand, expand_aliases};
use crate::imports::{self, Info};
use crate::kernel;
use crate::lexical::{self, Mode};
use crate::macros;
use crate::meta::{atom, get, is_true, list, triple};
use crate::quoted;
use crate::scope::assert_no_match_or_guard_scope;
use crate::state::{self, Env, ExState};
use crate::{Expanded, file_error, raise, unsupported, worded};

/// `expand/3` of `alias`, `require` and `import` with one or two
/// arguments, or with a multi-alias first.
pub fn expand_directive(
    kind: &str,
    meta: &Term,
    args: &[Term],
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    if let Some((base, refs)) = args.first().and_then(multi_alias) {
        let opts = match &args[1..] {
            [] => Term::list(vec![]),
            [opts] => {
                // `lists:keymember/3` raises on options that are no list.
                let Some(items) = list(opts) else {
                    return raise("Elixir.ArgumentError");
                };
                if items.iter().any(|item| key_of(item) == Some("as")) {
                    let message = ":as option is not supported by multi-alias call";
                    return file_error(meta, worded("as_in_multi_alias_call", message.to_owned()));
                }
                opts.clone()
            }
            // Elixir's `case Rest` has no clause for more options.
            _ => return raise("Elixir.CaseClauseError"),
        };
        return expand_multi_alias_call(kind, meta, base, refs, &opts, s, e);
    }
    let (reference, opts) = match args {
        [reference] => (reference, Term::list(vec![])),
        [reference, opts] => (reference, opts.clone()),
        _ => return unsupported(format!("{kind} with {} arguments", args.len())),
    };
    match kind {
        "alias" => expand_alias(meta, reference, &opts, s, e),
        "require" => expand_require(meta, reference, &opts, s, e),
        _ => expand_import(meta, reference, &opts, s, e),
    }
}

/// `{{:., _, [base, :{}]}, _, refs}`: the base and the references.
fn multi_alias(first: &Term) -> Option<(&Term, &[Term])> {
    let (dot, _, refs) = triple(first)?;
    let (dot_name, _, dot_args) = triple(dot)?;
    match (atom(dot_name), list(dot_args)) {
        (Some("."), Some([base, brace])) if atom(brace) == Some("{}") => Some((base, list(refs)?)),
        _ => None,
    }
}

/// `expand_multi_alias_call/7`: each reference under the base, as a
/// directive of its own, and the list of what they expand to.
fn expand_multi_alias_call(
    kind: &str,
    meta: &Term,
    base: &Term,
    refs: &[Term],
    opts: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let (base_ref, mut s, mut e) = expand_without_aliases_report(base, s, e)?;
    let Some(base_ref) = atom(&base_ref).map(str::to_owned) else {
        let message = quoted::to_string(base).map(|base| {
            format!(
                "invalid alias: \"{base}\". If you wanted to define an alias, an alias must expand to an atom at compile time but it did not, you may use Module.concat/2 to build it at runtime. If instead you wanted to invoke a function or access a field, wrap the function or field name in double quotes"
            )
        });
        return file_error(meta, worded("invalid_alias", message));
    };
    let mut expanded = Vec::with_capacity(refs.len());
    for reference in refs {
        let module = match triple(reference) {
            Some((Term::Atom(name), _, parts)) if name == "__aliases__" => {
                let mut all = vec![Term::atom(&base_ref)];
                all.extend(list(parts).unwrap_or_default().iter().cloned());
                dispatch::concat(&all)?
            }
            _ => match reference {
                Term::Atom(name) => dispatch::concat(&[Term::atom(&base_ref), Term::atom(name)])?,
                _ => {
                    let message = compile_time_module(kind, reference);
                    return file_error(meta, worded("expected_compile_time_module", message));
                }
            },
        };
        let args = [Term::atom(&module), opts.clone()];
        let (one, next_s, next_e) = expand_directive(kind, meta, &args, s, e)?;
        expanded.push(one);
        (s, e) = (next_s, next_e);
    }
    Ok((Term::list(expanded), s, e))
}

/// `expand/3` of `{alias, Meta, [Ref, Opts]}`.
fn expand_alias(meta: &Term, reference: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "alias", &s, &e)?;
    let (expanded, s, e) = expand_without_aliases_report(reference, s, e)?;
    let (opts, s, e) = expand_opts(meta, "alias", &["as", "warn"], &no_alias_opts(opts)?, s, e)?;
    let Some(module) = atom(&expanded).map(str::to_owned) else {
        let message = compile_time_module("alias", reference);
        return file_error(meta, worded("expected_compile_time_module", message));
    };
    let opts = list(&opts).unwrap_or_default();
    let (new, e) = alias(meta, &module, true, opts, e)?;
    if let Some(new) = new
        && lexical::should_warn(meta, opts)
    {
        e.tracker.borrow_mut().warn_alias(meta, &new);
    }
    Ok((Term::atom(&module), s, e))
}

/// `expand/3` of `{require, Meta, [Ref, Opts]}`.
fn expand_require(meta: &Term, reference: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "require", &s, &e)?;
    let (expanded, s, e) = expand_without_aliases_report(reference, s, e)?;
    let (opts, s, mut e) = expand_opts(
        meta,
        "require",
        &["as", "warn"],
        &no_alias_opts(opts)?,
        s,
        e,
    )?;
    if get(meta, "defined").is_some() {
        return unsupported("a require that defmodule wrote for a nested module");
    }
    let Some(module) = atom(&expanded).map(str::to_owned) else {
        let message = compile_time_module("require", reference);
        return file_error(meta, worded("expected_compile_time_module", message));
    };
    ensure_loaded(meta, &module, &e)?;
    // `elixir_aliases:require/5`: an ordered set, and the require traced,
    // a reference at compile time when a macro wrote it.
    if let Err(at) = e.requires.binary_search(&module) {
        std::rc::Rc::make_mut(&mut e.requires).insert(at, module.clone());
    }
    if is_true(meta, "from_macro") {
        e.tracker
            .borrow_mut()
            .remote_dispatch(&module, Mode::Compile);
    }
    let opts = list(&opts).unwrap_or_default();
    let (alias, e) = alias(meta, &module, false, opts, e)?;
    if lexical::should_warn(meta, opts) {
        e.tracker.borrow_mut().warn_require(meta, &module, alias);
    }
    Ok((Term::atom(&module), s, e))
}

/// `expand/3` of `{import, Meta, [Ref, Opts]}`.
fn expand_import(meta: &Term, reference: &Term, opts: &Term, s: ExState, e: Env) -> Expanded<Out> {
    assert_no_match_or_guard_scope(meta, "import", &s, &e)?;
    let (expanded, s, e) = expand_without_aliases_report(reference, s, e)?;
    let (opts, s, e) = expand_opts(meta, "import", &["only", "except", "warn"], opts, s, e)?;
    let Some(module) = atom(&expanded).map(str::to_owned) else {
        let message = compile_time_module("import", reference);
        return file_error(meta, worded("expected_compile_time_module", message));
    };
    ensure_loaded(meta, &module, &e)?;
    let info = match (kernel::exports(&module), e.loaded.get(&module)) {
        (Some((functions, macros)), _) => Info {
            functions: functions
                .iter()
                .map(|&(name, arity)| (name.to_owned(), arity))
                .collect(),
            macros: macros
                .iter()
                .map(|&(name, arity)| (name.to_owned(), arity))
                .collect(),
        },
        // A module the file defined before: its functions, and the macros
        // its payload holds.
        (None, Some(Some(exports))) => Info {
            functions: exports.to_vec(),
            macros: e
                .compiled
                .get(&module)
                .map(|payload| macros::public_macros(payload.as_ref()))
                .unwrap_or_default(),
        },
        _ => {
            return unsupported(format!(
                "an import of {module}, whose functions and macros the expander does not know"
            ));
        }
    };
    let opts = list(&opts).unwrap_or_default();
    let function = e.function.clone();
    let e = imports::import(meta, &module, opts, &info, e)?;
    // Whether anything was imported, which only then is warned of: outside
    // a function, once the code runs, which comes to the same here.
    let imported = |imports: &state::Imports| imports.iter().any(|(m, _)| *m == module);
    if (imported(&e.functions) || imported(&e.macros)) && lexical::should_warn(meta, opts) {
        let only = match opts.iter().find(|item| key_of(item) == Some("only")) {
            Some(Term::Tuple(pair)) => imports::keyword_list(&pair[1]).unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut tracker = e.tracker.borrow_mut();
        tracker.add_import(&module, &only, meta, function.is_some());
        if function.is_none() {
            tracker.warn_import(&module);
        }
    }
    Ok((Term::atom(&module), s, e))
}

/// `expand_without_aliases_report/3`.
fn expand_without_aliases_report(reference: &Term, s: ExState, e: Env) -> Expanded<Out> {
    match triple(reference) {
        Some((Term::Atom(name), meta, parts)) if name == "__aliases__" => {
            expand_aliases(meta, list(parts).unwrap_or_default(), false, s, e)
        }
        _ => expand(reference, s, e),
    }
}

/// `no_alias_opts/1`: an `as:` alias of atoms joined, not expanded.
fn no_alias_opts(opts: &Term) -> Expanded<Term> {
    let Some(items) = list(opts) else {
        return Ok(opts.clone());
    };
    let Some(at) = items.iter().position(|item| key_of(item) == Some("as")) else {
        return Ok(opts.clone());
    };
    let Term::Tuple(pair) = &items[at] else {
        return Ok(opts.clone());
    };
    let joined = match triple(&pair[1]) {
        Some((Term::Atom(name), _, parts)) if name == "__aliases__" => match list(parts) {
            Some(parts @ [Term::Atom(_), ..]) => Term::atom(&dispatch::concat(parts)?),
            _ => pair[1].clone(),
        },
        _ => pair[1].clone(),
    };
    let mut items = items.to_vec();
    items[at] = Term::Tuple(vec![Term::atom("as"), joined]);
    Ok(Term::list(items))
}

/// `expand_opts/6`: the options expanded, then checked.
pub(crate) fn expand_opts(
    meta: &Term,
    kind: &str,
    allowed: &[&str],
    opts: &Term,
    s: ExState,
    e: Env,
) -> Expanded<Out> {
    let (opts, s, e) = expand(opts, s, e)?;
    let Some(items) = list(&opts) else {
        let message = quoted::to_string(&opts).map(|opts| {
            format!("invalid options for {kind}, expected a keyword list, got: {opts}")
        });
        return file_error(meta, worded("options_are_not_keyword", message));
    };
    for item in items {
        if let Term::Tuple(pair) = item
            && pair.len() == 2
            && !atom(&pair[0]).is_some_and(|key| allowed.contains(&key))
        {
            let message = quoted::to_string(&pair[0])
                .map(|key| format!("unsupported option {key} given to {kind}"));
            return file_error(meta, worded("unsupported_option", message));
        }
    }
    Ok((opts, s, e))
}

/// The message of `{expected_compile_time_module, Kind, GivenTerm}`.
fn compile_time_module(kind: &str, given: &Term) -> Option<String> {
    quoted::to_string(given).map(|given| {
        format!("invalid argument for {kind}, expected a compile time atom or alias, got: {given}")
    })
}

/// The key of a `{key, value}` pair whose key is an atom.
fn key_of(item: &Term) -> Option<&str> {
    match item {
        Term::Tuple(pair) if pair.len() == 2 => atom(&pair[0]),
        _ => None,
    }
}

/// `elixir_aliases:alias/6`: the environment with the alias `as:` names,
/// or the one Elixir infers when `include_by_default`.
fn alias(
    meta: &Term,
    module: &str,
    include_by_default: bool,
    opts: &[Term],
    mut e: Env,
) -> Expanded<(Option<String>, Env)> {
    let as_value = opts.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && atom(&pair[0]) == Some("as") => Some(&pair[1]),
        _ => None,
    });
    let not_alias = |value: &Term| {
        quoted::to_string(value)
            .map(|value| format!("invalid value for option :as, expected an alias, got: {value}"))
    };
    let new = match as_value {
        Some(value @ Term::Atom(name)) if name != "true" && name != "false" => {
            match name.strip_prefix("Elixir.") {
                Some(rest) if rest.starts_with(|c: char| c.is_ascii_uppercase()) => {
                    if rest.split('.').filter(|part| !part.is_empty()).count() != 1 {
                        let message = quoted::to_string(value).map(|value| {
                            format!("invalid value for option :as, expected a simple alias, got nested alias: {value}")
                        });
                        return file_error(meta, worded("invalid_alias_for_as", message));
                    }
                    name.clone()
                }
                _ => return file_error(meta, worded("invalid_alias_for_as", not_alias(value))),
            }
        }
        Some(value) => return file_error(meta, worded("invalid_alias_for_as", not_alias(value))),
        None if include_by_default => match module.strip_prefix("Elixir.") {
            Some(rest) if rest.starts_with(|c: char| c.is_ascii_uppercase()) => {
                format!("Elixir.{}", rest.rsplit('.').next().unwrap_or(rest))
            }
            _ => {
                let message = quoted::to_string(&Term::atom(module)).map(|module| {
                    format!(
                        "alias cannot be inferred automatically for module: {module}, please use the :as option. Implicit aliasing is only supported with Elixir modules"
                    )
                });
                return file_error(meta, worded("invalid_alias_module", message));
            }
        },
        None => return Ok((None, e)),
    };
    if let Some(counter) = get(meta, "counter") {
        let aliases = std::rc::Rc::make_mut(&mut e.macro_aliases);
        aliases.retain(|(key, _, _)| key != &new);
        if new != module {
            aliases.push((new.clone(), counter.clone(), module.to_owned()));
        }
    }
    let aliases = std::rc::Rc::make_mut(&mut e.aliases);
    if new == module {
        aliases.retain(|(key, _)| *key != new);
        return Ok((None, e));
    }
    if let Some(entry) = aliases.iter_mut().find(|(key, _)| *key == new) {
        entry.1 = module.to_owned();
    } else {
        aliases.push((new.clone(), module.to_owned()));
    }
    Ok((Some(new), e))
}

/// `elixir_aliases:ensure_loaded/3`, for the modules the expander can tell
/// are loaded or not: Kernel and the others of Elixir's it has tables of,
/// the modules the file compiled before this one, and those the top level
/// defines, which are not loaded while it expands.
fn ensure_loaded(meta: &Term, module: &str, e: &Env) -> Expanded<()> {
    if module == "Elixir.Kernel" {
        return Ok(());
    }
    if e.module.as_deref() == Some(module) {
        let message = quoted::to_string(&Term::atom(module)).map(|module| {
            format!(
                "you are trying to use/import/require the module {module} which is currently being defined.\n\nThis may happen if you accidentally override the module you want to use. For example:\n\n    defmodule MyApp do\n      defmodule Supervisor do\n        use Supervisor\n      end\n    end\n\nIn the example above, the new Supervisor conflicts with Elixir's Supervisor. This may be fixed by using the fully qualified name in the definition:\n\n    defmodule MyApp.Supervisor do\n      use Supervisor\n    end\n"
            )
        });
        return file_error(meta, worded("circular_module", message));
    }
    if e.loaded.contains_key(module) || kernel::exports(module).is_some() {
        return Ok(());
    }
    if e.context_modules.iter().any(|defined| defined == module) {
        let message = quoted::to_string(&Term::atom(module)).map(|module| {
            format!(
                "module {module} is not loaded but was defined. This happens when you depend on a module in the same context in which it is defined. For example:\n\n    defmodule MyApp do\n      defmodule Mod do\n      end\n\n      use Mod\n    end\n\nTry defining the module outside the context that uses it:\n\n    defmodule MyApp.Mod do\n    end\n\n    defmodule MyApp do\n      use MyApp.Mod\n    end\n\nIf the module is defined at the top-level and you are trying to use it at the top-level, this is not supported by Elixir"
            )
        });
        return file_error(meta, worded("scheduled_module", message));
    }
    unsupported(format!(
        "a require of {module}, which the expander cannot tell is loaded"
    ))
}
