//! Identify function parameters used as module receivers. Follow forwarded
//! arguments back to the caller, preserving argument positions even when
//! the same atom is passed to two parameters with different uses.
mod children;
mod directory_roles;
mod registrations;
use super::{References, number, tuple, variable};
use crate::analysis::{Adapter, FunctionId};
use crate::wire::Function;
use children::child_modules;
use exnative_expander::meta::{atom, get, is_true, list, triple};
use exnative_syntax::term::Term;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Parameter {
    module: String,
    name: String,
    arity: usize,
    index: usize,
}

type Position = (usize, usize);
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Argument {
    site: Position,
    name: String,
    arity: usize,
    index: usize,
}

pub(super) fn position(meta: &Term) -> Option<Position> {
    Some((
        number(get(meta, "line")?)? as usize,
        number(get(meta, "column")?)? as usize,
    ))
}

fn walk<'a>(term: &'a Term, visit: &mut impl FnMut(&'a Term, &'a Term, &'a [Term])) {
    if let Some((head, meta, args)) = triple(term)
        && list(meta).is_some()
    {
        if let Some(args) = list(args) {
            visit(head, meta, args);
            walk(head, visit);
            for arg in args {
                walk(arg, visit);
            }
        }
        return;
    }
    match term {
        Term::Tuple(items) => {
            for t in items {
                walk(t, visit);
            }
        }
        Term::List { items, tail } => {
            for t in items {
                walk(t, visit);
            }
            if let Some(t) = tail {
                walk(t, visit);
            }
        }
        _ => (),
    }
}

fn remote(head: &Term) -> Option<(&Term, &str)> {
    let (op, _, parts) = triple(head)?;
    let [receiver, method] = list(parts)? else {
        return None;
    };
    if atom(op) != Some(".") {
        return None;
    }
    Some((receiver, atom(method)?))
}

// A :via directory receives whereis_name/1. Its key is ordinary data.
// Registry dispatch and scanner requests end in a module, function and
// arguments. A get_until request can also specify its encoding.
fn callback_tuple<'a>(
    target: &str,
    function: &str,
    args: &'a [Term],
) -> Option<(&'a Term, &'a [Term])> {
    let (request, scanner) = match (target, function, args) {
        ("Elixir.Registry", "dispatch", [_, _, callback] | [_, _, callback, _]) => {
            (callback, false)
        }
        ("io", "request", [request] | [_, request]) => (request, true),
        _ => return None,
    };
    let (op, meta, fields) = triple(request)?;
    if atom(op) != Some("{}") {
        return None;
    }
    let fields = list(fields)?;
    match (scanner, fields.len()) {
        (true, 5 | 6) if atom(&fields[0]) == Some("get_until") => Some((meta, fields)),
        (false, 3) => Some((meta, fields)),
        _ => None,
    }
}

fn roots(pattern: &Term, bind: &mut impl FnMut(u32)) {
    if let Some(version) = variable(pattern) {
        bind(version);
    } else if let Some((op, _, args)) = triple(pattern)
        && atom(op) == Some("=")
        && let Some([a, b]) = list(args)
    {
        roots(a, bind);
        roots(b, bind);
    }
}

#[derive(Default)]
pub(super) struct Flow {
    receivers: BTreeSet<Parameter>,
    registrations: registrations::Registrations,
    directory_roles: directory_roles::Roles,
    reads: BTreeSet<Parameter>,
    providers: BTreeMap<Parameter, BTreeSet<(usize, super::helpers::Helper)>>,
    // The backend also specializes function names and map keys.
    // Keep those positions out of the source module report.
    specialized: BTreeSet<Parameter>,
    forwarded: BTreeMap<Parameter, BTreeSet<Parameter>>,
    arguments: Vec<(Parameter, usize, Position, String)>,
    dispatch_sites: Vec<(usize, Position, String)>,
    file: usize,
    source: BTreeMap<Argument, Position>,
    spec_aliases: BTreeMap<Position, Position>,
    children: BTreeMap<(Position, usize), Position>,
    start_tuples: Vec<(usize, Position, Position)>,
}

impl Flow {
    /// The edges are shared by all files. The syntax index covers only
    /// the current file so equal positions never share an alias.
    pub(super) fn enter(&mut self, file: usize, forms: &Term) {
        self.file = file;
        self.source.clear();
        self.children.clear();
        self.spec_aliases.clear();
        self.directory_roles.reset();
        walk(forms, &mut |head, meta, args| {
            let Some(name) = atom(head).or_else(|| remote(head).map(|(_, name)| name)) else {
                return;
            };
            let Some(site) = position(meta) else { return };
            self.directory_roles.index(site, name, args);
            match (name, args) {
                ("child_spec", [child, _]) | ("=", [_, child]) => self.child_alias(meta, child),
                _ => {}
            }
            if let [left, right] = args
                && matches!(name, "start_link" | "init" | "=")
            {
                let children = if name == "=" { right } else { left };
                for (index, module, _) in child_modules(children) {
                    if let Some((op, meta, _)) = triple(module)
                        && atom(op) == Some("__aliases__")
                        && let Some(alias) = position(meta)
                    {
                        self.children.insert((site, index), alias);
                    }
                }
            }
            for (index, arg) in args.iter().enumerate() {
                if let Some((op, meta, _)) = triple(arg)
                    && atom(op) == Some("__aliases__")
                    && let Some(alias) = position(meta)
                {
                    if name == "{}" && args.len() == 3 && index == 0 {
                        self.start_tuples.push((file, site, alias));
                    }
                    self.source.insert(
                        Argument {
                            site,
                            name: name.into(),
                            arity: args.len(),
                            index,
                        },
                        alias,
                    );
                }
            }
        });
    }

    pub(super) fn definition(
        &mut self,
        module: &str,
        name: &str,
        clauses: &[Term],
        exports: &super::exports::Exports,
    ) {
        for clause in clauses {
            let [_, patterns, _, body] = tuple(clause) else {
                continue;
            };
            let Some(patterns) = list(patterns) else {
                continue;
            };
            let mut params = BTreeMap::new();
            for (index, pattern) in patterns.iter().enumerate() {
                // A scanner's final chunk can select a different clause even
                // when its accumulator has no list representation.
                let parameter = Parameter {
                    module: module.into(),
                    name: name.into(),
                    arity: patterns.len(),
                    index,
                };
                if atom(pattern) == Some("eof") {
                    self.specialized.insert(parameter.clone());
                }
                roots(pattern, &mut |version| {
                    params.insert(version, parameter.clone());
                });
            }
            let mut specs = BTreeMap::new();
            let mut child_lists = BTreeMap::new();
            walk(body, &mut |head, meta, args| {
                if atom(head) == Some("=")
                    && let [left, right] = args
                    && let Some(version) = variable(left)
                {
                    let saved = variable(right)
                        .and_then(|v| specs.get(&v))
                        .copied()
                        .unwrap_or((meta, right));
                    specs.insert(version, saved);
                    if list(right).is_some() {
                        child_lists.insert(version, (meta, right));
                    }
                }
                // Follow simple variable copies through their versioned source.
                // A destructuring pattern is not an alias of the whole value.
                let param = |term: &Term| {
                    let version = variable(term)?;
                    let origin = match specs.get(&version) {
                        Some((_, value)) => variable(value)?,
                        None => version,
                    };
                    params.get(&origin).cloned()
                };
                let (target, function) = if let Some((receiver, function)) = remote(head) {
                    if let Some(owner) = atom(receiver) {
                        (owner, function)
                    } else {
                        // The no-parentheses form is a field read.
                        if !(args.is_empty() && is_true(meta, "no_parens"))
                            && let Some(p) = param(receiver)
                        {
                            self.receivers.insert(p);
                        }
                        return;
                    }
                } else if let Some(local) = atom(head) {
                    (module, local)
                } else {
                    return;
                };
                let registration = super::remote::registration(target, function, args);
                let address = registration.or_else(|| {
                    super::remote::directory_operation(target, function, args.len())?;
                    args.first()
                });
                if !exports.defines_module(target)
                    && let Some(slot) = address.and_then(param)
                {
                    self.registrations.inputs.insert(slot);
                }
                let origin = |value: &'_ Term| {
                    variable(value)
                        .and_then(|v| specs.get(&v))
                        .map(|(_, rhs)| *rhs)
                };
                if let Some(address) = address
                    && !exports.defines_module(target)
                {
                    directory_roles::return_values(
                        origin(address).unwrap_or(address),
                        &mut |result| {
                            if let Some((meta, fields)) =
                                super::remote::via_fields(std::slice::from_ref(result))
                            {
                                self.directory_roles
                                    .observe(self.file, None, meta, &fields[1], &specs);
                                if let Some(receiver) = param(&fields[1]) {
                                    self.receivers.insert(receiver);
                                }
                            }
                        },
                    );
                }
                let callback = if address.is_some() {
                    None
                } else {
                    callback_tuple(target, function, args)
                };
                if !exports.defines_module(target)
                    && let Some((tuple_meta, fields)) = callback
                {
                    let index = fields.len() - 3;
                    if let Some(receiver) = param(&fields[index]) {
                        self.receivers.insert(receiver);
                    } else if let Some(value) = atom(&fields[index])
                        && !is_true(meta, "generated")
                        && let Some(site) = position(tuple_meta)
                        && let Some(&alias) = self.source.get(&Argument {
                            site,
                            name: "{}".into(),
                            arity: fields.len(),
                            index,
                        })
                    {
                        self.dispatch_sites.push((self.file, alias, value.into()));
                    }
                    if let Some(selector) = param(&fields[index + 1]) {
                        self.specialized.insert(selector);
                    }
                }
                if target == "Elixir.Supervisor"
                    && function == "child_spec"
                    && !exports.defines_module(target)
                    && let [child, _] = args
                {
                    let (site, value) = variable(child)
                        .and_then(|v| specs.get(&v))
                        .copied()
                        .unwrap_or((meta, child));
                    self.child_receiver(site, value, &param);
                }
                if target == "Elixir.Supervisor"
                    && matches!(function, "start_link" | "init")
                    && !exports.defines_module(target)
                    && let [input, _] = args
                {
                    let (site_meta, children) = variable(input)
                        .and_then(|v| child_lists.get(&v).copied())
                        .unwrap_or((meta, input));
                    for (index, module, selector) in child_modules(children) {
                        if let Some(selector) = selector.and_then(param) {
                            self.specialized.insert(selector);
                        }
                        if let Some(receiver) = param(module) {
                            self.receivers.insert(receiver);
                        } else if let Some(value) = atom(module)
                            && !is_true(meta, "generated")
                            && let Some(site) = position(site_meta)
                            && let Some(&alias) = self.children.get(&(site, index))
                        {
                            self.dispatch_sites.push((self.file, alias, value.into()));
                        }
                    }
                }
                let server_callback = match target {
                    "Elixir.Supervisor" | "supervisor"
                        if function == "start_link"
                            && matches!(args.len(), 2 | 3)
                            && !exports.defines_module(target) =>
                    {
                        Some(usize::from(target == "supervisor" && args.len() == 3))
                    }
                    "Elixir.GenServer" | "gen_server" => {
                        let module = target.strip_prefix("Elixir.").unwrap_or(target);
                        match FunctionId::new(module, function, args.len()).adapter() {
                            Some(Adapter::GenServer(operation)) => {
                                operation.callback_index(args.len())
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                let indirect = matches!(
                    (target, function, args.len()),
                    (
                        "Elixir.Kernel" | "erlang",
                        "apply" | "spawn" | "spawn_monitor" | "spawn_link",
                        3
                    ) | ("erlang", "make_fun" | "function_exported", 3)
                        | ("Elixir.Kernel", "function_exported?", 3)
                        | ("erlang", "spawn_opt", 4)
                        | ("erlang" | "Elixir.Process", "hibernate", 3)
                        | ("Elixir.Process", "spawn", 4)
                );
                for (index, arg) in args.iter().enumerate() {
                    let callee = Parameter {
                        module: target.into(),
                        name: function.into(),
                        arity: args.len(),
                        index,
                    };
                    // Helpers are compiled separately. Mark their dispatch
                    // arguments here so the role reaches callers across
                    // the compilation boundary. The backend also needs
                    // constant keys for map specialized, without treating
                    // those keys as module references.
                    match (target, function, index) {
                        ("Elixir.Application" | "application", "get_env", 0 | 1)
                            if matches!(args.len(), 2 | 3) =>
                        {
                            self.reads.insert(callee.clone());
                        }
                        ("Elixir.Application", "fetch_env" | "fetch_env!", 0 | 1)
                            if args.len() == 2 =>
                        {
                            self.reads.insert(callee.clone());
                        }
                        ("Elixir.Application" | "application", "get_all_env", 0)
                            if args.len() == 1 =>
                        {
                            self.reads.insert(callee.clone());
                        }
                        ("logger", "add_handler", 1) if args.len() == 3 => {
                            self.receivers.insert(callee.clone());
                        }
                        ("timer", "apply_after" | "apply_interval" | "apply_repeatedly", 1)
                            if args.len() == 4 =>
                        {
                            self.receivers.insert(callee.clone());
                        }
                        ("timer", "apply_after" | "apply_interval" | "apply_repeatedly", 2)
                            if args.len() == 4 =>
                        {
                            self.specialized.insert(callee.clone());
                        }
                        ("Elixir.Kernel", "struct!", 0) => {
                            self.receivers.insert(callee.clone());
                        }
                        ("exnative_bif", name, 0)
                            if matches!(
                                FunctionId::new(target, name, args.len()).adapter(),
                                Some(Adapter::CalendarCallback(_))
                            ) =>
                        {
                            self.receivers.insert(callee.clone());
                        }
                        ("maps", "remove" | "update", 0) | ("Elixir.Map", "replace!", 1) => {
                            self.specialized.insert(callee.clone());
                        }
                        _ => {}
                    }
                    if server_callback == Some(index) {
                        self.receivers.insert(callee.clone());
                    }
                    if indirect {
                        match index {
                            0 => {
                                self.receivers.insert(callee.clone());
                            }
                            1 => {
                                self.specialized.insert(callee.clone());
                            }
                            _ => (),
                        }
                    }
                    if index == 0
                        && address.is_some()
                        && registration.is_none()
                        && !exports.defines_module(target)
                    {
                        self.registrations.inputs.insert(callee.clone());
                    }
                    directory_roles::return_values(origin(arg).unwrap_or(arg), &mut |result| {
                        self.record_directory(&callee, result, &param);
                        if let Some((meta, fields)) =
                            super::remote::via_fields(std::slice::from_ref(result))
                        {
                            self.directory_roles.observe(
                                self.file,
                                Some(&callee),
                                meta,
                                &fields[1],
                                &specs,
                            );
                        }
                    });
                    if let Some(provider) = atom(arg).and_then(super::helpers::provider) {
                        self.providers
                            .entry(callee.clone())
                            .or_default()
                            .insert((self.file, provider));
                    }
                    if let Some(p) = param(arg) {
                        self.forwarded.entry(callee).or_default().insert(p);
                    } else if let Some(value) = atom(arg)
                        && !is_true(meta, "generated")
                        && let Some(site) = position(meta)
                    {
                        let argument = Argument {
                            site,
                            name: function.into(),
                            arity: args.len(),
                            index,
                        };
                        if let Some(&alias) = self.source.get(&argument) {
                            self.arguments
                                .push((callee, self.file, alias, value.into()));
                        }
                    }
                }
            });
        }
    }

    pub(super) fn apply(mut self, functions: &mut [Function], refs: &mut [References]) {
        let propagate = |mut pending: BTreeSet<Parameter>| {
            let mut reached = BTreeSet::new();
            while let Some(p) = pending.pop_first() {
                if let Some(callers) = self.forwarded.get(&p) {
                    pending.extend(callers.difference(&reached).cloned());
                }
                reached.insert(p);
            }
            reached
        };
        let registrations = propagate(self.registrations.inputs);
        self.directory_roles.apply(&registrations, refs);
        for (callee, directory) in self.registrations.parameters {
            if registrations.contains(&callee) {
                self.receivers.insert(directory);
            }
        }
        for (callee, file, alias, value) in self.registrations.sites {
            if registrations.contains(&callee) {
                self.dispatch_sites.push((file, alias, value));
            }
        }
        let receivers = propagate(self.receivers);
        // Module receivers may be bare Erlang atoms. Link the provider
        // even when the source contains no Elixir alias to report.
        for receiver in receivers.iter().chain(&registrations) {
            if let Some(providers) = self.providers.get(receiver) {
                for &(file, provider) in providers {
                    refs[file].helpers.insert(provider);
                }
            }
        }
        let specialized = propagate(self.specialized);
        let reads = propagate(self.reads);
        for f in functions {
            if f.lifted {
                continue;
            }
            let Some(module) = &f.module_atom else {
                continue;
            };
            for index in 0..f.arity {
                let key = Parameter {
                    module: module.clone(),
                    name: f.name.clone(),
                    arity: f.arity,
                    index,
                };
                if registrations.contains(&key) {
                    f.registration_params.push(index);
                }
                if reads.contains(&key) {
                    f.read_params.push(index);
                }
                if receivers.contains(&key) || specialized.contains(&key) {
                    f.module_params.push(index);
                }
            }
        }
        for (file, site, alias) in self.start_tuples {
            refs[file].start_tuples.insert(alias, site);
        }
        for (file, (line, column), value) in self.dispatch_sites {
            refs[file].receivers.insert((line, column, value));
        }
        for (callee, file, (line, column), value) in self.arguments {
            if receivers.contains(&callee) {
                refs[file].receivers.insert((line, column, value));
            }
        }
    }
}

#[cfg(test)]
mod tests;
