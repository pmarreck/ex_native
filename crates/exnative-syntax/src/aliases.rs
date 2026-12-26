//! Which module each alias written in a file names, following the documented
//! rules of `defmodule` nesting and the `alias/2`, `require/2` directives
//! (the Kernel and Kernel.SpecialForms documentation), checked against the
//! compiler's own `alias_reference` traces (tests/parser/alias_oracle.exs and
//! alias_tracer.exs). Directives are lexically scoped: a function, an
//! anonymous function or a block of `if`, `case` and similar keeps its
//! directives to itself. Quote options and escapes are evaluated in the
//! surrounding scope. A macro can set up aliases this walk cannot see: a reference
//! after `use` that no directive explains is resolved as if the `use` set up
//! none, and marked as resting on that assumption. Each reference also
//! records how the alias is used (its `Role`): the facts of the alias fact
//! table in docs/plan_context/native-frontend.md. Templates (`~H`, `~L`,
//! `~E`) are read for the code they hold (`aliases/templates.rs`).

use crate::term::Term;
use std::collections::HashMap;

mod forms;
pub mod join;
pub mod rewrites;
pub mod table;
mod templates;
use forms::{config, defimpl, defmodule, defstruct, derives, directive, imported};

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
    /// Written in a template (`~H`, `~L`, `~E`), whose `{...}` code the
    /// compiler traces without columns.
    pub template: bool,
    pub role: Role,
    /// For a remote call, the position of the call; for a struct, of its `%`.
    pub site: Option<(usize, usize)>,
}

/// How an alias is used where it is written.
#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    /// `defmodule` or `defprotocol` defines the module; for `defimpl`, at the
    /// `defimpl`, the implementation's module.
    Definition,
    /// The module of a remote call.
    Call,
    /// The module of a struct, `%Alias{}`.
    Struct,
    /// `@behaviour Alias`, or the protocol `defimpl` implements.
    Behaviour,
    /// The target of `use`.
    Use,
    /// The target of `alias`, `require` or `import`.
    Directive,
    /// A registered name: a `name:` or `id:` value, `{:global, Alias}` or
    /// `{:via, module, {Alias, key}}`.
    Name,
    /// A value in configuration, with its key path (`config :app, Key, k: v`
    /// gives `app`, `Key`, `k`).
    Config(Vec<String>),
    /// Any other appearance, such as an argument or a compared value.
    Value,
}

impl Role {
    /// Whether the compiler traces an alias in this role as a reference: it
    /// does not for a module's name where it is defined or a directive target.
    pub fn traced(&self) -> bool {
        !matches!(self, Role::Definition | Role::Directive)
    }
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
    template: bool,
    /// Inside a `config` call of a configuration file: the key path so far.
    config: Option<Vec<String>>,
    /// The protocols `@derive` names, which the next struct or exception implements.
    derives: Vec<Option<String>>,
    config_file: bool,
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

/// The aliases written in a configuration file (`config.exs`, `runtime.exs`),
/// whose `config` calls give the key paths of their values.
pub fn config_references(tree: &Term) -> Vec<Reference> {
    let mut scope = Scope {
        config_file: true,
        ..Scope::default()
    };
    let mut out = Vec::new();
    walk(tree, &mut scope, &mut out);
    out
}

/// Records an alias node in `role`, or walks any other node.
fn aliased(
    node: &Term,
    role: Role,
    site: Option<(usize, usize)>,
    scope: &mut Scope,
    out: &mut Vec<Reference>,
) {
    match call(node) {
        Some(("__aliases__", meta, segments)) => reference(meta, segments, role, site, scope, out),
        _ => walk(node, scope, out),
    }
}

fn reference(
    meta: &Term,
    segments: &[Term],
    role: Role,
    site: Option<(usize, usize)>,
    scope: &mut Scope,
    out: &mut Vec<Reference>,
) {
    if let Some((line, column)) = position(meta) {
        let resolved = resolve(segments, scope);
        out.push(Reference {
            line,
            column,
            assumed: resolved.as_ref().is_ok_and(|resolved| resolved.assumed),
            module: resolved.map(|resolved| resolved.module),
            typespec: scope.typespec,
            template: scope.template,
            role,
            site,
        });
    }
    // A leading expression (`expr.Alias`) may hold aliases itself.
    if let Some(first @ Term::Tuple(_)) = segments.first() {
        walk(first, scope, out);
    }
}

/// The atom names that make a 2-tuple's alias a registered name.
const NAME_KEYS: &[&str] = &["name", "id", "global"];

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
        // A keyword pair or a 2-tuple: `name: Alias` and `{:global, Alias}`
        // name a process; in configuration the key extends the path.
        Term::Tuple(parts) if parts.len() == 2 => match (&parts[0], &scope.config) {
            (Term::Atom(key), Some(path)) => {
                let mut inner = scope.clone();
                inner.config = Some(path.iter().cloned().chain([key.clone()]).collect());
                walk(&parts[1], &mut inner, out);
            }
            (Term::Atom(key), None) if NAME_KEYS.contains(&key.as_str()) => {
                aliased(&parts[1], Role::Name, None, scope, out)
            }
            _ => parts.iter().for_each(|part| walk(part, scope, out)),
        },
        Term::Tuple(parts) if parts.len() != 3 => {
            parts.iter().for_each(|part| walk(part, scope, out))
        }
        Term::Tuple(parts) => {
            if let Some((name, meta, args)) = call(term) {
                return form(name, meta, args, scope, out);
            }
            // `Alias.name(args)`: the alias is the module of a remote call.
            if let Some((".", _, [module, Term::Atom(_)])) = call(&parts[0]) {
                aliased(module, Role::Call, position(&parts[1]), scope, out);
                return walk(&parts[2], scope, out);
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
            let role = scope.config.clone().map_or(Role::Value, Role::Config);
            reference(meta, segments, role, None, scope, out)
        }
        ("%", [module, fields]) => {
            aliased(module, Role::Struct, position(meta), scope, out);
            walk(fields, scope, out);
        }
        ("@", [attribute]) if matches!(call(attribute), Some(("behaviour", _, [_]))) => {
            if let Some((_, _, [module])) = call(attribute) {
                aliased(module, Role::Behaviour, None, scope, out);
            }
        }
        // `{:via, module, {Alias, key}}` names a process through a registry.
        ("{}", [Term::Atom(via), module, Term::Tuple(pair)]) if via == "via" && pair.len() == 2 => {
            walk(module, scope, out);
            aliased(&pair[0], Role::Name, None, scope, out);
            walk(&pair[1], scope, out);
        }
        // A conditional selects a value at the current configuration
        // path. Its condition and branch labels are not configuration keys.
        ("if" | "unless", [condition, branches]) if scope.config.is_some() => {
            let mut test = scope.clone();
            test.config = None;
            walk(condition, &mut test, out);
            for label in ["do", "else"] {
                if let Some(value) = keyword(branches, label) {
                    walk(value, &mut scope.clone(), out);
                }
            }
        }
        ("config", [Term::Atom(app), rest @ ..]) if scope.config_file && scope.config.is_none() => {
            config(app, rest, scope, out)
        }
        ("defmodule" | "defprotocol", [module_name, body]) => {
            defmodule(meta, module_name, body, scope, out)
        }
        ("@", [attribute]) if matches!(call(attribute), Some(("derive", _, [_]))) => {
            if let Some((_, _, [value])) = call(attribute) {
                let protocols = derives(value, scope);
                scope.derives.extend(protocols);
                walk(value, scope, out);
            }
        }
        ("defstruct" | "defexception", args) => {
            defstruct(meta, scope, out);
            walk_list(args, scope, out);
        }
        ("defimpl", [protocol, rest @ ..]) => defimpl(meta, protocol, rest, scope, out),
        ("alias", [target, rest @ ..]) => directive(target, rest.first(), true, scope, out),
        ("require", [target, rest @ ..]) => directive(target, rest.first(), false, scope, out),
        ("import", [target, rest @ ..]) => {
            imported(target, scope, out);
            rest.iter().for_each(|item| walk(item, scope, out));
        }
        // The used module is a reference, unlike the target of a directive.
        ("use", [target, rest @ ..]) => {
            aliased(forms::use_target(target), Role::Use, None, scope, out);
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
        // A with clause can introduce a directive for subsequent clauses
        // and do. Each else clause starts in the enclosing scope.
        ("with", args) => {
            let mut inner = scope.clone();
            for arg in args {
                if let Term::List { items, .. } = arg
                    && (keyword(arg, "do").is_some() || keyword(arg, "else").is_some())
                {
                    for item in items {
                        let mut branch = match item {
                            Term::Tuple(pair) if pair.first() == Some(&Term::atom("else")) => {
                                scope.clone()
                            }
                            _ => inner.clone(),
                        };
                        walk(item, &mut branch, out);
                    }
                } else {
                    walk(arg, &mut inner, out);
                }
            }
        }
        (name, args) if templates::TEMPLATES.contains(&name) => {
            templates::template(name, meta, args, scope, out)
        }
        (_, args) => {
            for arg in args {
                if let Term::List { items, .. } = arg
                    && keyword(arg, "do").is_some()
                {
                    // Sibling blocks such as if's do and else each
                    // inherit the same directives from outside the call.
                    for item in items {
                        walk(item, &mut scope.clone(), out);
                    }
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

/// Quote options are expanded in the surrounding context. Inside the
/// body only escapes are evaluated, with bind_quoted disabling them by
/// default unless the caller explicitly requests unquoting.
fn quote(args: &[Term], scope: &mut Scope, out: &mut Vec<Reference>) {
    let enabled = match args.iter().find_map(|arg| keyword(arg, "unquote")) {
        Some(flag) => flag == &Term::atom("true"),
        None => !args.iter().any(|arg| keyword(arg, "bind_quoted").is_some()),
    };
    for arg in args {
        let Term::List { items, .. } = arg else {
            walk(arg, scope, out);
            continue;
        };
        for item in items {
            match item {
                Term::Tuple(pair) if pair.len() == 2 && pair[0] == Term::atom("do") => {
                    if enabled {
                        unquoted(&pair[1], scope, out);
                    }
                }
                Term::Tuple(pair) if pair.len() == 2 => walk(&pair[1], scope, out),
                other => walk(other, scope, out),
            }
        }
    }
}

fn unquoted(term: &Term, scope: &mut Scope, out: &mut Vec<Reference>) {
    match call(term) {
        Some(("unquote" | "unquote_splicing", _, args)) => walk_list(args, scope, out),
        // A nested quote owns its body. Only escapes in its separate
        // options list belong to this outer quote.
        Some(("quote", _, [opts, _])) => unquoted(opts, scope, out),
        Some(("quote", _, [_])) => {}
        _ => match term {
            Term::List { items, .. } => items.iter().for_each(|item| unquoted(item, scope, out)),
            Term::Tuple(parts) => {
                // In Left.unquote(expr)(args), expr is evaluated now.
                // Left and args remain quoted except for their own escapes.
                if let [head, _, Term::List { items, tail: None }] = parts.as_slice()
                    && let Some((".", _, [left, Term::Atom(name)])) = call(head)
                    && name == "unquote"
                    && let [expr] = items.as_slice()
                {
                    unquoted(left, scope, out);
                    walk(expr, scope, out);
                } else {
                    parts.iter().for_each(|part| unquoted(part, scope, out));
                }
            }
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

#[cfg(test)]
#[path = "aliases/tests.rs"]
mod tests;

#[cfg(test)]
mod join_tests;
