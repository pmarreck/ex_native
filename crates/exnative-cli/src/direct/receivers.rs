//! Identify function parameters used as module receivers. Follow forwarded
//! arguments back to the caller, preserving argument positions even when
//! the same atom is passed to two parameters with different uses.
mod apply;
mod children;
mod directory_roles;
mod fields;
mod registrations;
mod registry;
mod requests;
mod returns;
mod source;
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

// Only a call to the captured function gives roles to its arguments.
// Capturing a function as data or rebinding its variable does not.
fn invoked_capture<'a>(
    head: &'a Term,
    arity: usize,
    specs: &BTreeMap<u32, (&'a Term, &'a Term)>,
) -> Option<(&'a str, &'a str)> {
    let (dot, _, parts) = triple(head)?;
    let [value] = list(parts)? else { return None };
    if atom(dot) != Some(".") {
        return None;
    }
    let bound = variable(value)
        .and_then(|v| specs.get(&v))
        .map_or(value, |(_, term)| *term);
    let (op, _, args) = triple(bound)?;
    if atom(op) != Some("&") {
        return None;
    }
    let capture = super::closures::capture_target(list(args)?).ok()?;
    let owner = capture.module?;
    let resolved = variable(owner)
        .and_then(|v| specs.get(&v))
        .map_or(owner, |(_, value)| *value);
    (capture.arity == arity).then_some((atom(resolved)?, capture.name))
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
    returns: returns::Returns,
    directory_roles: directory_roles::Roles,
    reads: BTreeSet<Parameter>,
    // A forwarded module may be implemented by standard library source
    // independently of whether it has a native helper.
    owners: BTreeMap<Parameter, BTreeSet<(usize, String)>>,
    providers: BTreeMap<Parameter, BTreeSet<(usize, super::helpers::Helper)>>,
    // The backend also specializes function names and map keys.
    // Keep those positions out of the source module report.
    specialized: BTreeSet<Parameter>,
    apply_args: BTreeSet<Parameter>,
    forwarded: BTreeMap<Parameter, BTreeSet<Parameter>>,
    arguments: Vec<(Parameter, usize, Position, String)>,
    dispatch_sites: Vec<(usize, Position, String)>,
    file: usize,
    source: source::Arguments,
    literal_returns: BTreeMap<Position, Vec<Position>>,
    spec_aliases: BTreeMap<Position, Position>,
    children: BTreeMap<(Position, usize), Position>,
    start_tuples: Vec<(usize, Position, Position)>,
}

impl Flow {
    pub(super) fn definition(
        &mut self,
        module: &str,
        name: &str,
        clauses: &[Term],
        exports: &super::exports::Exports,
    ) {
        for clause in clauses {
            let [clause_meta, patterns, _, body] = tuple(clause) else {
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
            let mut returned = Vec::new();
            let mut requests = Vec::new();
            let mut callbacks = Vec::new();
            let mut specs = BTreeMap::new();
            let mut child_lists = BTreeMap::new();
            walk(body, &mut |head, meta, args| {
                if let Some(name @ ("with" | "=")) = atom(head) {
                    directory_roles::record_bindings(name, args, &mut specs);
                }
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
                // Captures have no call arguments and may have no_parens, but
                // their owner is always a module, never a field projection.
                if atom(head) == Some("&")
                    && let Ok(capture) = super::closures::capture_target(args)
                    && let Some(owner) = capture.module.and_then(param)
                {
                    self.receivers.insert(owner);
                }
                let (target, function) = if let Some((receiver, function)) = remote(head) {
                    if let Some(owner) = atom(receiver) {
                        (owner, function)
                    } else {
                        // The no-parentheses form is a field read.
                        if !(args.is_empty() && is_true(meta, "no_parens")) {
                            let field = fields::project(receiver, &specs);
                            if let Some(p) = param(field.map_or(receiver, |f| f.value)) {
                                self.receivers.insert(p);
                            } else if let Some(field) = field
                                && let Some((alias, value)) = self.source.field_alias(field)
                            {
                                self.dispatch_sites.push((self.file, alias, value.into()));
                            }
                        }
                        return;
                    }
                } else if let Some(local) = atom(head) {
                    (module, local)
                } else if let Some(remote) = invoked_capture(head, args.len(), &specs) {
                    remote
                } else {
                    return;
                };
                if let Some(usage) = requests::usage(target, function, args, &specs, exports) {
                    requests.push(usage);
                }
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
                            if returns::candidate(result, module, exports) {
                                returned.push((None, result));
                            }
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
                let source_call = returns::source_call(target, function, exports);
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
                        ("Elixir.Registry", "select", 1)
                            if args.len() == 2 && !exports.defines_module(target) =>
                        {
                            registry::selectors(
                                &mut self.specialized,
                                &callee,
                                origin(arg).unwrap_or(arg),
                                param,
                            );
                        }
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
                        ("Elixir.Keyword", "get", 1) if matches!(args.len(), 2 | 3) => {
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
                        ("Elixir.Kernel.Utils", "raise", 0) if args.len() == 1 => {
                            self.receivers.insert(callee.clone());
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
                    let callback =
                        server_callback == Some(index) && !exports.defines_module(target);
                    if callback {
                        self.receivers.insert(callee.clone());
                    }
                    if callback || (source_call && atom(arg).is_none()) {
                        callbacks.push((
                            (!callback).then(|| callee.clone()),
                            arg,
                            self.source
                                .results(meta, function, args.len(), index)
                                .to_vec(),
                        ));
                    }
                    if indirect {
                        if index == 2 && function == "apply" {
                            self.apply_args.insert(callee.clone());
                        }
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
                        if returns::candidate(result, module, exports) {
                            returned.push((Some(callee.clone()), result));
                        }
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
                    let field = fields::project(arg, &specs);
                    let arg = field.map_or(arg, |f| f.value);
                    if let Some(owner) = atom(arg) {
                        self.owners
                            .entry(callee.clone())
                            .or_default()
                            .insert((self.file, owner.to_owned()));
                    }
                    if let Some(provider) = atom(arg).and_then(super::helpers::provider) {
                        self.providers
                            .entry(callee.clone())
                            .or_default()
                            .insert((self.file, provider));
                    }
                    if let Some(p) = param(arg) {
                        self.forwarded.entry(callee).or_default().insert(p);
                    } else if let Some(field) = field {
                        if let Some((alias, value)) = self.source.field_alias(field) {
                            self.arguments
                                .push((callee, self.file, alias, value.into()));
                        }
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
                        if let Some(&alias) = self.source.literal(&argument) {
                            self.arguments
                                .push((callee, self.file, alias, value.into()));
                        }
                    }
                }
            });
            self.returns.clause(
                returns::Clause {
                    id: FunctionId::new(module, name, patterns.len()),
                    file: self.file,
                    exports,
                    source: &self.source,
                    directory_roles: &self.directory_roles,
                    output_aliases: position(clause_meta)
                        .filter(|_| !is_true(clause_meta, "generated"))
                        .and_then(|p| self.literal_returns.get(&p))
                        .map(Vec::as_slice)
                        .unwrap_or_default(),
                    params: &params,
                    specs: &specs,
                },
                body,
                returned,
                callbacks,
                requests,
            );
        }
    }
}
#[cfg(test)]
mod tests;
