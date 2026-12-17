//! Identify function parameters used as module receivers. Follow forwarded
//! arguments back to the caller, preserving argument positions even when
//! the same atom is passed to two parameters with different uses.
use super::{References, number, tuple, variable};
use crate::analysis::{Adapter, FunctionId};
use crate::wire::Function;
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

fn walk(term: &Term, visit: &mut impl FnMut(&Term, &Term, &[Term])) {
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
    // Callback modules can be Erlang atoms without alias syntax. Keep
    // linking separate from occurrence-level Elixir source reporting.
    callbacks: BTreeSet<Parameter>,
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
}

impl Flow {
    /// The edges are shared by all files. The syntax index covers only
    /// the current file so equal positions never share an alias.
    pub(super) fn enter(&mut self, file: usize, forms: &Term) {
        self.file = file;
        self.source.clear();
        walk(forms, &mut |head, meta, args| {
            let Some(name) = atom(head).or_else(|| remote(head).map(|(_, name)| name)) else {
                return;
            };
            let Some(site) = position(meta) else { return };
            for (index, arg) in args.iter().enumerate() {
                if let Some((op, meta, _)) = triple(arg)
                    && atom(op) == Some("__aliases__")
                    && let Some(alias) = position(meta)
                {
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

    pub(super) fn definition(&mut self, module: &str, name: &str, clauses: &[Term]) {
        for clause in clauses {
            let [_, patterns, _, body] = tuple(clause) else {
                continue;
            };
            let Some(patterns) = list(patterns) else {
                continue;
            };
            let mut params = BTreeMap::new();
            for (index, pattern) in patterns.iter().enumerate() {
                roots(pattern, &mut |version| {
                    params.insert(
                        version,
                        Parameter {
                            module: module.into(),
                            name: name.into(),
                            arity: patterns.len(),
                            index,
                        },
                    );
                });
            }
            let param = |term: &Term| variable(term).and_then(|v| params.get(&v)).cloned();
            walk(body, &mut |head, meta, args| {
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
                // Only the first two elements of a Registry dispatcher select
                // the callback. Additional arguments may contain equal atoms.
                if target == "Elixir.Registry"
                    && function == "dispatch"
                    && matches!(args.len(), 3 | 4)
                    && let Some((op, tuple_meta, fields)) = triple(&args[2])
                    && atom(op) == Some("{}")
                    && let Some([module, name, _]) = list(fields)
                {
                    if let Some(receiver) = param(module) {
                        self.receivers.insert(receiver);
                    } else if let Some(value) = atom(module)
                        && !is_true(meta, "generated")
                        && let Some(site) = position(tuple_meta)
                        && let Some(&alias) = self.source.get(&Argument {
                            site,
                            name: "{}".into(),
                            arity: 3,
                            index: 0,
                        })
                    {
                        self.dispatch_sites.push((self.file, alias, value.into()));
                    }
                    if let Some(selector) = param(name) {
                        self.specialized.insert(selector);
                    }
                }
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
                            self.callbacks.insert(callee.clone());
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

    pub(super) fn apply(self, functions: &mut [Function], refs: &mut [References]) {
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
        let mut receivers = propagate(self.receivers);
        for callback in propagate(self.callbacks) {
            if let Some(providers) = self.providers.get(&callback) {
                for &(file, provider) in providers {
                    refs[file].helpers.insert(provider);
                }
            }
            receivers.insert(callback);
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
                if reads.contains(&key) {
                    f.read_params.push(index);
                }
                if receivers.contains(&key) || specialized.contains(&key) {
                    f.module_params.push(index);
                }
            }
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

#[test]
fn constant_map_keys_do_not_create_receiver_roles() {
    let compiled = super::lower(
        "roles.ex",
        r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(key, target, data), do: forward(target, key, data)
          defp forward(target, key, data) do
            {Kernel.struct!(target, []), :maps.remove(key, %{}), data}
          end
        end"#,
        Some(Default::default()),
    )
    .unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(pass.module_params, [0, 1]);
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 39, "Elixir.Example".into())])
    );
}

#[test]
fn spawn_specializes_the_function_but_only_the_receiver_is_a_module() {
    let text = r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(owner, operation, data), do: spawn_monitor(owner, operation, [data])
        end"#;
    let compiled = super::lower("roles.ex", text, Some(Default::default())).unwrap();
    let pass = compiled
        .functions
        .iter()
        .find(|f| f.name == "pass")
        .unwrap();
    assert_eq!(pass.module_params, [0, 1]);
    assert_eq!(
        compiled.references[0].receivers,
        BTreeSet::from([(2, 30, "Elixir.Example".into())])
    );
}

#[test]
fn timer_module_roles_survive_forwarding_without_changing_atoms() {
    for api in ["apply_after", "apply_interval", "apply_repeatedly"] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(owner, operation, data), do: :timer.{api}(1, owner, operation, [data])
        end"#
        );
        let compiled = super::lower("roles.ex", &text, Some(Default::default())).unwrap();
        let pass = compiled
            .functions
            .iter()
            .find(|f| f.name == "pass")
            .unwrap();
        assert_eq!(pass.module_params, [0, 1], "{api}");
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(2, 30, "Elixir.Example".into())]),
            "{api}"
        );
    }
}

#[test]
fn export_query_separates_module_function_and_data() {
    for api in ["function_exported?", ":erlang.function_exported"] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass(Example, Example, Example)
          def pass(owner, operation, data), do: {{query(operation, owner), data}}
          defp query(operation, owner), do: {api}(owner, operation, 0)
        end"#
        );
        let compiled = super::lower("roles.ex", &text, Some(Default::default())).unwrap();
        for name in ["pass", "query"] {
            let f = compiled.functions.iter().find(|f| f.name == name).unwrap();
            assert_eq!(f.module_params, [0, 1], "{api} via {name}");
        }
        assert_eq!(
            compiled.references[0].receivers,
            BTreeSet::from([(2, 30, "Elixir.Example".into())]),
            "{api}"
        );
    }
}

#[test]
fn logger_handler_module_is_independent_of_id_and_options() {
    for (args, linked) in [
        ("Example, Example, Example", false),
        (":logger_std_h, Example, :logger_std_h", false),
        ("Example, :logger_std_h, Example", true),
    ] {
        let text = format!(
            r#"defmodule Roles do
          def main, do: pass({args})
          def pass(id, owner, data), do: forward(owner, id, data)
          defp forward(owner, id, data), do: :logger.add_handler(id, owner, data)
        end"#
        );
        let compiled = super::lower("roles.ex", &text, Some(Default::default())).unwrap();
        for (name, index) in [("pass", 1), ("forward", 0)] {
            let f = compiled.functions.iter().find(|f| f.name == name).unwrap();
            assert_eq!(f.module_params, [index], "{args}");
        }
        let refs = &compiled.references[0];
        assert_eq!(
            refs.helpers
                .contains(&super::helpers::Helper::LoggerStandard),
            linked,
            "{args}"
        );
        let aliases = match args {
            "Example, Example, Example" => BTreeSet::from([(2, 39, "Elixir.Example".into())]),
            ":logger_std_h, Example, :logger_std_h" => {
                BTreeSet::from([(2, 45, "Elixir.Example".into())])
            }
            _ => BTreeSet::new(),
        };
        assert_eq!(refs.receivers, aliases, "{args}");
    }
}
