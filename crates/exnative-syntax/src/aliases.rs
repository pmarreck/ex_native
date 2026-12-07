//! Which module each alias written in a file names, following the documented
//! rules of `defmodule` nesting and the `alias/2`, `require/2` directives
//! (the Kernel and Kernel.SpecialForms documentation), checked against the
//! compiler's own `alias_reference` traces (tests/parser/alias_oracle.exs and
//! alias_tracer.exs). Directives are lexically scoped: a function, an
//! anonymous function or a block of `if`, `case` and similar keeps its
//! directives to itself. Inside `quote` only `unquote` arguments are
//! references. A macro can set up aliases this walk cannot see: a reference
//! after `use` that no directive explains is resolved as if the `use` set up
//! none, and marked as resting on that assumption.

use crate::term::Term;
use std::collections::HashMap;

/// An alias written in the source, by the position of its `__aliases__` node.
#[derive(Clone, Debug, PartialEq)]
pub struct Reference {
    pub line: usize,
    pub column: usize,
    /// The module it names (`Elixir.Foo.Bar`), or why that is not known.
    pub module: Result<String, &'static str>,
    /// The resolution assumes that a `use` before it in scope set up no alias
    /// for its first segment.
    pub assumed: bool,
    /// Written in a typespec (`@type`, `@spec`, `@callback` and similar),
    /// whose aliases the compiler resolves the same way but does not trace.
    pub typespec: bool,
}

#[derive(Clone)]
struct Binding {
    module: String,
    assumed: bool,
}

#[derive(Clone, Default)]
struct Scope {
    /// The first segment of an alias to the module it stands for.
    aliases: HashMap<String, Binding>,
    module: Option<String>,
    /// A `use` here may have set up aliases this walk cannot see.
    after_use: bool,
    typespec: bool,
}

struct Resolved {
    module: String,
    assumed: bool,
}

/// The module attributes that hold typespecs.
const TYPESPECS: &[&str] = &[
    "type",
    "typep",
    "opaque",
    "spec",
    "callback",
    "macrocallback",
];

/// The aliases written in `tree`, a file parsed with columns, in source order.
pub fn references(tree: &Term) -> Vec<Reference> {
    let mut out = Vec::new();
    walk(tree, &mut Scope::default(), &mut out);
    out
}

fn call(term: &Term) -> Option<(&str, &Term, &[Term])> {
    match term {
        Term::Tuple(parts) if parts.len() == 3 => match (&parts[0], &parts[2]) {
            (Term::Atom(name), Term::List { items, tail: None }) => Some((name, &parts[1], items)),
            _ => None,
        },
        _ => None,
    }
}

fn keyword<'a>(list: &'a Term, key: &str) -> Option<&'a Term> {
    let Term::List { items, .. } = list else {
        return None;
    };
    items.iter().find_map(|item| match item {
        Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom(key) => Some(&pair[1]),
        _ => None,
    })
}

fn position(meta: &Term) -> Option<(usize, usize)> {
    let number = |key| match keyword(meta, key) {
        Some(Term::Integer(crate::term::Integer::Small(value))) => usize::try_from(*value).ok(),
        _ => None,
    };
    Some((number("line")?, number("column")?))
}

fn walk(term: &Term, scope: &mut Scope, out: &mut Vec<Reference>) {
    match term {
        Term::List { items, .. } => items.iter().for_each(|item| walk(item, scope, out)),
        Term::Tuple(parts) if parts.len() != 3 => {
            parts.iter().for_each(|part| walk(part, scope, out))
        }
        Term::Tuple(parts) => {
            if let Some((name, meta, args)) = call(term) {
                return form(name, meta, args, scope, out);
            }
            // A call through `.` or another tuple: every part may hold aliases.
            parts.iter().for_each(|part| walk(part, scope, out));
        }
        _ => {}
    }
}

fn form(name: &str, meta: &Term, args: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    match (name, args) {
        ("__aliases__", segments) => {
            if let Some((line, column)) = position(meta) {
                let resolved = resolve(segments, scope);
                out.push(Reference {
                    line,
                    column,
                    assumed: resolved.as_ref().is_ok_and(|resolved| resolved.assumed),
                    module: resolved.map(|resolved| resolved.module),
                    typespec: scope.typespec,
                });
            }
            // A leading expression (`expr.Alias`) may hold aliases itself.
            if let Some(first @ Term::Tuple(_)) = segments.first() {
                walk(first, scope, out);
            }
        }
        ("defmodule" | "defprotocol", [module_name, body]) => {
            defmodule(module_name, body, scope, out)
        }
        ("defimpl", [protocol, rest @ ..]) => defimpl(protocol, rest, scope, out),
        ("alias", [target, rest @ ..]) => directive(target, rest.first(), true, scope),
        ("require", [target, rest @ ..]) => directive(target, rest.first(), false, scope),
        ("import", [_target, rest @ ..]) => rest.iter().for_each(|item| walk(item, scope, out)),
        // The used module is a reference, unlike the target of a directive.
        ("use", [target, rest @ ..]) => {
            walk(target, scope, out);
            rest.iter().for_each(|item| walk(item, scope, out));
            scope.after_use = true;
        }
        ("@", [attribute]) if matches!(call(attribute), Some((name, _, _)) if TYPESPECS.contains(&name)) =>
        {
            let mut inner = scope.clone();
            inner.typespec = true;
            walk(attribute, &mut inner, out);
        }
        ("quote", args) => quote(args, scope, out),
        // The head and body of a function, a clause and the blocks of
        // conditionals and other calls keep their directives to themselves.
        ("def" | "defp" | "defmacro" | "defmacrop" | "fn", args) => args
            .iter()
            .for_each(|arg| walk(arg, &mut scope.clone(), out)),
        ("->", args) => walk_list(args, &mut scope.clone(), out),
        ("__block__", args) => walk_list(args, scope, out),
        (_, args) => {
            for arg in args {
                if keyword(arg, "do").is_some() {
                    walk(arg, &mut scope.clone(), out);
                } else {
                    walk(arg, scope, out);
                }
            }
        }
    }
}

fn walk_list(items: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    items.iter().for_each(|item| walk(item, scope, out));
}

/// `quote`: its `bind_quoted:` values are evaluated where it is written, its
/// other options are flags, and in its body only `unquote` arguments are,
/// unless `unquote: false` leaves them literal (as `bind_quoted:` implies).
fn quote(args: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    let literal = args.iter().any(|arg| {
        keyword(arg, "unquote") == Some(&Term::atom("false"))
            || keyword(arg, "bind_quoted").is_some()
    });
    for arg in args {
        let Term::List { items, .. } = arg else {
            unquoted(arg, scope, out);
            continue;
        };
        for item in items {
            match item {
                Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom("bind_quoted") => {
                    walk(&pair[1], scope, out)
                }
                Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom("do") => {
                    if !literal {
                        unquoted(&pair[1], scope, out)
                    }
                }
                Term::Tuple(pair) if pair.len() == 2 && matches!(pair[0], Term::Atom(_)) => {}
                other => unquoted(other, scope, out),
            }
        }
    }
}

/// Inside `quote`, only the arguments of `unquote` are evaluated where the
/// quote is written.
fn unquoted(term: &Term, scope: &mut Scope, out: &mut Vec<Reference>) {
    match call(term) {
        Some(("unquote" | "unquote_splicing", _, args)) => walk_list(args, scope, out),
        _ => match term {
            Term::List { items, .. } => items.iter().for_each(|item| unquoted(item, scope, out)),
            Term::Tuple(parts) => parts.iter().for_each(|part| unquoted(part, scope, out)),
            _ => {}
        },
    }
}

fn segments_of(term: &Term) -> Option<&[Term]> {
    match call(term) {
        Some(("__aliases__", _, segments)) => Some(segments),
        _ => None,
    }
}

fn atom_names(segments: &[Term]) -> Option<Vec<&str>> {
    segments
        .iter()
        .map(|segment| match segment {
            Term::Atom(name) => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

/// The module an alias's segments name in `scope`.
fn resolve(segments: &[Term], scope: &Scope) -> Result<Resolved, &'static str> {
    let (first, rest) = segments.split_first().ok_or("an empty alias")?;
    let rest = atom_names(rest).ok_or("a computed alias segment")?;
    let (base, assumed) = match first {
        Term::Atom(name) if name == "Elixir" => ("Elixir".to_owned(), false),
        Term::Atom(name) => match scope.aliases.get(name) {
            Some(binding) => (binding.module.clone(), binding.assumed),
            None => (format!("Elixir.{name}"), scope.after_use),
        },
        _ if matches!(call(first), Some(("__MODULE__", _, _))) || is_module_variable(first) => {
            let module = scope.module.clone().ok_or("__MODULE__ outside a module")?;
            (module, false)
        }
        _ => return Err("an alias led by an expression"),
    };
    let module = rest
        .iter()
        .fold(base, |module, segment| format!("{module}.{segment}"));
    Ok(Resolved { module, assumed })
}

fn is_module_variable(term: &Term) -> bool {
    matches!(term, Term::Tuple(parts) if parts.len() == 3 && parts[0] == Term::atom("__MODULE__") && matches!(parts[2], Term::Atom(_)))
}

/// `defmodule Name do ... end` (and `defprotocol`): nested under the current
/// module when the name is an alias whose first segment is not itself an
/// alias, which then aliases that first segment in the enclosing scope.
fn defmodule(name: &Term, body: &Term, scope: &mut Scope, out: &mut Vec<Reference>) {
    let module = match segments_of(name).and_then(atom_names) {
        Some(written) if written[0] == "Elixir" || scope.aliases.contains_key(written[0]) => {
            resolve(segments_of(name).unwrap(), scope)
                .ok()
                .map(|resolved| resolved.module)
        }
        Some(written) => match &scope.module {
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
    let mut inner = scope.clone();
    inner.module = module;
    walk(body, &mut inner, out);
}

/// `defimpl Protocol, for: Type do ... end` defines `Protocol.Type` (with the
/// current module for a missing `for:`), not nested and setting up no alias.
/// Its options are read in the enclosing scope, its body in the new module.
fn defimpl(protocol: &Term, rest: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    walk(protocol, scope, out);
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
/// `require Target, as: Name`. The targets are not references.
fn directive(target: &Term, options: Option<&Term>, alias: bool, scope: &mut Scope) {
    // The options (`as:`, `warn:`) are names and flags, not references.
    let named = options.and_then(|options| keyword(options, "as"));
    // `Base.{A, B}`: one alias per item, each by its last segment.
    if let Some(("{}", _, items)) = target_call(target) {
        let base = dot_base(target);
        for item in items {
            if let (Some(base), Some(item)) = (base, segments_of(item)) {
                let mut segments = base.to_vec();
                segments.extend_from_slice(item);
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
    if alias || named.is_some() {
        bind(&segments, named, scope);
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

#[cfg(test)]
#[path = "aliases/tests.rs"]
mod tests;
