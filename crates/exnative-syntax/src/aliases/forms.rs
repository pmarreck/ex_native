//! The forms that define modules or set up names: `defmodule` and
//! `defprotocol`, `defimpl`, the `alias`, `require` and `import` directives,
//! and `config` in configuration files.

use super::{
    Binding, Reference, Role, Scope, aliased, atom_names, call, is_module_variable, keyword,
    position, reference, resolve, segments_of, walk, walk_list,
};
use crate::term::Term;

/// `defmodule Name do ... end` (and `defprotocol`): nested under the current
/// module when the name is an alias whose first segment is not itself an
/// alias, which then aliases that first segment in the enclosing scope.
pub(super) fn defmodule(name: &Term, body: &Term, scope: &mut Scope, out: &mut Vec<Reference>) {
    let module = match segments_of(name).and_then(atom_names) {
        Some(written) if written[0] == "Elixir" || scope.aliases.contains_key(written[0]) => {
            resolve(segments_of(name).unwrap(), scope)
                .ok()
                .map(|resolved| resolved.module)
        }
        Some(written) => match &scope.module.clone() {
            Some(outer) => {
                let module = format!("{outer}.{}", written[0]);
                let binding = Binding {
                    module,
                    assumed: false,
                };
                scope.aliases.insert(written[0].to_owned(), binding);
                Some(format!("{outer}.{}", written.join(".")))
            }
            None => Some(format!("Elixir.{}", written.join("."))),
        },
        None => {
            walk(name, scope, out);
            None
        }
    };
    if let (Some(module), Some(("__aliases__", meta, _))) = (&module, call(name))
        && let Some((line, column)) = position(meta)
    {
        out.push(Reference {
            line,
            column,
            module: Ok(module.clone()),
            assumed: false,
            typespec: false,
            role: Role::Definition,
            site: None,
        });
    }
    let mut inner = scope.clone();
    inner.module = module;
    walk(body, &mut inner, out);
}

/// `config :app, Key, key: value` in a configuration file: each alias in the
/// values is recorded with its key path, and a module key as the path's root.
pub(super) fn config(app: &str, rest: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    let mut path = vec![app.to_owned()];
    let mut rest = rest;
    if let Some((first, others)) = rest.split_first()
        && let Some(segments) = segments_of(first)
    {
        aliased(first, Role::Config(path.clone()), None, scope, out);
        match resolve(segments, scope) {
            Ok(resolved) => path.push(resolved.module),
            Err(_) => path.push("?".to_owned()),
        }
        rest = others;
    }
    let mut inner = scope.clone();
    inner.config = Some(path);
    walk_list(rest, &mut inner, out);
}

/// `defimpl Protocol, for: Type do ... end` defines `Protocol.Type` (with the
/// current module for a missing `for:`), not nested and setting up no alias.
/// Its options are read in the enclosing scope, its body in the new module.
pub(super) fn defimpl(protocol: &Term, rest: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    aliased(protocol, Role::Behaviour, None, scope, out);
    let named = |term: &Term| {
        let resolved = resolve(segments_of(term)?, scope).ok()?;
        Some(resolved.module)
    };
    let implementor = match rest.iter().find_map(|arg| keyword(arg, "for")) {
        Some(target) => named(target),
        None => scope.module.clone(),
    };
    let module = named(protocol)
        .zip(implementor)
        .map(|(protocol, implementor)| {
            let suffix = implementor.strip_prefix("Elixir.").unwrap_or(&implementor);
            format!("{protocol}.{suffix}")
        });
    let mut inner = scope.clone();
    inner.module = module;
    for arg in rest {
        let Term::List { items, .. } = arg else {
            walk(arg, scope, out);
            continue;
        };
        for item in items {
            match item {
                Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom("do") => {
                    walk(&pair[1], &mut inner.clone(), out)
                }
                other => walk(other, scope, out),
            }
        }
    }
}

/// `alias Target`, `alias Target, as: Name`, `alias Base.{A, B}`, and
/// `require Target, as: Name`. The compiler does not trace their targets as
/// references; they are recorded in the `Directive` role.
pub(super) fn directive(
    target: &Term,
    options: Option<&Term>,
    alias: bool,
    scope: &mut Scope,
    out: &mut Vec<Reference>,
) {
    // The options (`as:`, `warn:`) are names and flags, not references.
    let named = options.and_then(|options| keyword(options, "as"));
    // `Base.{A, B}`: one alias per item, each by its last segment.
    if let Some(("{}", _, items)) = target_call(target) {
        let base = dot_base(target);
        for item in items {
            if let (Some(base), Some(("__aliases__", meta, item))) = (base, call(item)) {
                let mut segments = base.to_vec();
                segments.extend_from_slice(item);
                reference(meta, &segments, Role::Directive, None, scope, out);
                bind(&segments, None, scope);
            }
        }
        return;
    }
    let segments = match segments_of(target) {
        Some(segments) => segments.to_vec(),
        None if matches!(call(target), Some(("__MODULE__", _, _)))
            || is_module_variable(target) =>
        {
            vec![target.clone()]
        }
        None => return,
    };
    aliased(target, Role::Directive, None, scope, out);
    if alias || named.is_some() {
        bind(&segments, named, scope);
    }
}

/// The target of `import`, one module or `Base.{A, B}`: recorded as
/// directive targets, and setting up no alias.
pub(super) fn imported(target: &Term, scope: &mut Scope, out: &mut Vec<Reference>) {
    let Some(("{}", _, items)) = target_call(target) else {
        return aliased(target, Role::Directive, None, scope, out);
    };
    let Some(base) = dot_base(target) else {
        return;
    };
    for item in items {
        if let Some(("__aliases__", meta, item)) = call(item) {
            let segments = [base, item].concat();
            reference(meta, &segments, Role::Directive, None, scope, out);
        }
    }
}

fn target_call(target: &Term) -> Option<(&str, &Term, &[Term])> {
    let Term::Tuple(parts) = target else {
        return None;
    };
    if parts.len() != 3 {
        return None;
    }
    let Some((".", _, dot_args)) = call(&parts[0]) else {
        return None;
    };
    let Term::List { items, .. } = &parts[2] else {
        return None;
    };
    match dot_args {
        [_, Term::Atom(name)] if name == "{}" => Some(("{}", &parts[1], items)),
        _ => None,
    }
}

fn dot_base(target: &Term) -> Option<&[Term]> {
    let Term::Tuple(parts) = target else {
        return None;
    };
    let (_, _, dot_args) = call(&parts[0])?;
    segments_of(dot_args.first()?)
}

fn bind(segments: &[Term], named: Option<&Term>, scope: &mut Scope) {
    let Ok(resolved) = resolve(segments, scope) else {
        return;
    };
    let name = match named.and_then(segments_of).and_then(atom_names) {
        Some(written) if written.len() == 1 => written[0].to_owned(),
        Some(_) => return,
        None => match resolved.module.rsplit_once('.') {
            Some((_, last)) => last.to_owned(),
            None => return,
        },
    };
    let binding = Binding {
        module: resolved.module,
        assumed: resolved.assumed,
    };
    scope.aliases.insert(name, binding);
}
