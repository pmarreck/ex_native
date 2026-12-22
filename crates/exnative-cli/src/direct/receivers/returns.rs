//! Resolve callback modules and registration addresses returned by source functions. A helper
//! may also be called by code that only prints its result. Summarize how
//! its result depends on parameters, then follow only the arguments at
//! call sites whose result actually flows to an OTP operation.
use super::super::{
    exports::Exports,
    helpers::{self, Helper},
};
use super::{
    BTreeMap, BTreeSet, FunctionId, Parameter, Position, References, Term, atom,
    directory_roles::{self, return_values},
    list, position, remote,
    source::Arguments,
    triple, variable,
};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Role {
    Registry,
    Request,
    Batch,
    Selector,
    Address,
    Module,
}

type Nodes = Vec<usize>;

// Expansion turns literal results into atoms. Index only the final
// expression of each branch, excluding conditions and pattern operands.
// The expanded clause retains the definition line and head column.
// Use both so adjacent clauses can return the same atom in distinct roles.
pub(super) fn literal_return(line: usize, args: &[Term]) -> Option<(Position, Vec<Position>)> {
    let [head, options] = args else { return None };
    let (op, meta, args) = triple(head)?;
    let head_meta = if atom(op) == Some("when") {
        triple(list(args)?.first()?)?.1
    } else {
        meta
    };
    let sites = directory_roles::result_aliases(super::get(options, "do")?);
    if sites.is_empty() {
        return None;
    }
    Some(((line, position(head_meta)?.1), sites))
}

enum Origin {
    Callback(Role, Nodes, Nodes),
    Batch(Nodes),
    Envelope(Nodes),
    Input(Parameter),
    Atoms(usize, Vec<Position>, BTreeSet<String>),
    Via(usize, Nodes),
    Call(FunctionId, Vec<Nodes>),
}

#[derive(Default)]
pub(super) struct Returns {
    nodes: Vec<Origin>,
    bodies: BTreeMap<FunctionId, Nodes>,
    uses: Vec<(Option<Parameter>, usize)>,
    callbacks: Nodes,
    requests: Vec<(Role, usize)>,
    // These inputs have a module role only if a reached callback needs
    // the corresponding parameter. Calls to ordinary helpers stay data.
    arguments: BTreeMap<Parameter, Nodes>,
}

pub(super) struct Clause<'a> {
    pub id: FunctionId,
    pub file: usize,
    pub exports: &'a Exports,
    pub source: &'a Arguments,
    pub directory_roles: &'a directory_roles::Roles,
    pub output_aliases: &'a [Position],
    pub params: &'a BTreeMap<u32, Parameter>,
    pub specs: &'a BTreeMap<u32, (&'a Term, &'a Term)>,
}

struct Target<'m, 't> {
    module: &'m str,
    name: &'t str,
    meta: &'t Term,
    args: &'t [Term],
}

fn target<'m, 'a: 'm>(
    term: &'a Term,
    module: &'m str,
    exports: &Exports,
) -> Option<Target<'m, 'a>> {
    let (head, meta, args) = triple(term)?;
    let (owner, name) = if let Some((receiver, function)) = remote(head) {
        (atom(receiver)?, function)
    } else {
        (module, atom(head)?)
    };
    let args = list(args)?;
    if !source_call(owner, name, exports) {
        return None;
    }
    Some(Target {
        module: owner,
        name,
        meta,
        args,
    })
}

pub(super) fn source_call(owner: &str, name: &str, exports: &Exports) -> bool {
    exports.defines_module(owner)
        && !matches!(
            name,
            "{}" | "%{}"
                | "="
                | "fn"
                | "->"
                | "."
                | "__block__"
                | "case"
                | "try"
                | "receive"
                | "cond"
                | "with"
                | "<<"
                | "<<>>"
        )
}

pub(super) fn candidate(term: &Term, module: &str, exports: &Exports) -> bool {
    variable(term).is_some()
        || target(term, module, exports).is_some()
        || super::super::remote::via_fields(std::slice::from_ref(term))
            .is_some_and(|(_, fields)| atom(&fields[1]).is_none())
}

impl Returns {
    pub(super) fn clause(
        &mut self,
        context: Clause<'_>,
        body: &Term,
        uses: Vec<(Option<Parameter>, &Term)>,
        callbacks: Vec<(Option<Parameter>, &Term, Vec<Position>)>,
        requests: Vec<(Role, &Term)>,
    ) {
        let mut builder = Builder {
            context,
            nodes: &mut self.nodes,
            saved: BTreeMap::new(),
        };
        let output = builder.values(body, builder.context.output_aliases);
        for (role, request) in requests {
            self.requests.extend(
                builder
                    .values(request, &[])
                    .into_iter()
                    .map(|id| (role, id)),
            );
        }
        for (callee, term) in uses {
            for node in builder.values(term, &[]) {
                self.uses.push((callee.clone(), node));
            }
        }
        for (parameter, callback, sites) in callbacks {
            let nodes = builder.values(callback, &sites);
            if nodes.is_empty() {
                continue;
            }
            if let Some(key) = parameter {
                self.arguments.entry(key).or_default().extend(nodes);
            } else {
                self.callbacks.extend(nodes);
            }
        }
        self.bodies
            .entry(builder.context.id)
            .or_default()
            .extend(output);
    }
}

struct Builder<'a, 'b> {
    context: Clause<'a>,
    nodes: &'b mut Vec<Origin>,
    saved: BTreeMap<u32, Nodes>,
}

impl Builder<'_, '_> {
    fn values(&mut self, term: &Term, sites: &[Position]) -> Nodes {
        let mut atoms = BTreeSet::new();
        let mut result = Vec::new();
        return_values(term, &mut |value| {
            if let Some(name) = atom(value) {
                atoms.insert(name.to_owned());
                return;
            }
            if let Some(v) = variable(value) {
                if let Some(existing) = self.saved.get(&v) {
                    result.extend_from_slice(existing);
                    return;
                }
                if let Some(&(meta, rhs)) = self.context.specs.get(&v) {
                    self.saved.insert(v, vec![]);
                    let nodes = self.values(rhs, self.context.directory_roles.sites(meta));
                    result.extend_from_slice(&nodes);
                    self.saved.insert(v, nodes);
                    return;
                }
            }
            if let Some((op, _, args)) = triple(value)
                && atom(op) == Some("=")
                && let Some([_, rhs]) = list(args)
            {
                result.extend(self.values(rhs, sites));
                return;
            }
            if let Some(origin) = self.origin(value) {
                result.push(self.nodes.len());
                self.nodes.push(origin);
            }
        });
        if !atoms.is_empty() {
            result.push(self.nodes.len());
            self.nodes
                .push(Origin::Atoms(self.context.file, sites.to_vec(), atoms));
        }
        result
    }

    fn origin(&mut self, term: &Term) -> Option<Origin> {
        if let Some(v) = variable(term) {
            return Some(Origin::Input(self.context.params.get(&v)?.clone()));
        }

        if let Some((meta, fields)) = super::super::remote::via_fields(std::slice::from_ref(term)) {
            return Some(Origin::Via(
                self.context.file,
                self.values(&fields[1], self.context.directory_roles.sites(meta)),
            ));
        }
        if let [tag, messages] = super::tuple(term)
            && atom(tag) == Some("requests")
        {
            return Some(Origin::Envelope(self.values(messages, &[])));
        }
        if let Some(items) = list(term) {
            let mut batch = vec![];
            for item in items {
                if atom(item).is_none() && (triple(item).is_some() || super::tuple(item).len() == 2)
                {
                    batch.extend(self.values(item, &[]));
                }
            }
            return (!batch.is_empty()).then_some(Origin::Batch(batch));
        }
        if let Some((role, meta, fields)) = super::requests::fields(term) {
            let index = fields.len() - 3;
            let sites = self.context.source.results(meta, "{}", fields.len(), index);
            let modules = self.values(&fields[index], sites);
            let selectors = self.values(&fields[index + 1], &[]);
            return Some(Origin::Callback(role, modules, selectors));
        }
        let Target {
            module,
            name,
            meta,
            args,
        } = target(term, &self.context.id.module, self.context.exports)?;
        let target = FunctionId::new(module, name, args.len());
        let inputs = args
            .iter()
            .enumerate()
            .map(|(index, input)| {
                let aliases = self
                    .context
                    .source
                    .results(meta, &target.name, args.len(), index);
                self.values(input, aliases)
            })
            .collect();
        Some(Origin::Call(target, inputs))
    }
}

#[derive(Default)]
pub(super) struct Specializations {
    pub addresses: BTreeSet<Parameter>,
    pub modules: BTreeSet<Parameter>,
    pub selectors: BTreeSet<Parameter>,
    pub callers: BTreeSet<Parameter>,
}

type Scope = (FunctionId, Role);
#[derive(Default)]
struct Summary {
    callers: BTreeSet<(Option<Scope>, usize)>,
    inputs: BTreeSet<(usize, Role)>,
}

impl Returns {
    pub(super) fn apply(
        self,
        registrations: &mut BTreeSet<Parameter>,
        forwarded: &BTreeMap<Parameter, BTreeSet<Parameter>>,
        refs: &mut [References],
    ) -> Specializations {
        let mut result = Specializations::default();
        let mut summaries = BTreeMap::<Scope, Summary>::new();
        let mut seen = BTreeSet::new();
        let mut reached_inputs = BTreeSet::new();
        let mut pending: Vec<_> = self
            .callbacks
            .into_iter()
            .map(|id| (None, Role::Module, id))
            .collect();
        pending.extend(self.requests.into_iter().map(|(role, id)| (None, role, id)));
        let mut waiting = BTreeMap::<Parameter, Nodes>::new();
        for (callee, node) in self.uses {
            if let Some(slot) = callee {
                waiting.entry(slot).or_default().push(node);
            } else {
                pending.push((None, Role::Address, node));
            }
        }
        // A returned address may reveal another parameter consumed by an
        // OTP operation. Activate its callers, including other returned
        // addresses, without treating every call to an identity helper as
        // an address use.
        let mut inputs = std::mem::take(registrations);
        // Each role at a return or input is discovered once. Newly
        // discovered input dependencies also reach earlier recursive calls.
        loop {
            while let Some(slot) = inputs.pop_first() {
                if !registrations.insert(slot.clone()) {
                    continue;
                }
                if let Some(callers) = forwarded.get(&slot) {
                    inputs.extend(callers.difference(registrations).cloned());
                }
                if let Some(nodes) = waiting.remove(&slot) {
                    pending.extend(nodes.into_iter().map(|id| (None, Role::Address, id)));
                }
            }
            let Some((scope, role, node)) = pending.pop() else {
                break;
            };
            if !seen.insert((scope.clone(), role, node)) {
                continue;
            }
            match &self.nodes[node] {
                Origin::Input(slot) => {
                    match role {
                        Role::Address => result.addresses.insert(slot.clone()),
                        Role::Module => result.modules.insert(slot.clone()),
                        Role::Selector => result.selectors.insert(slot.clone()),
                        Role::Request | Role::Registry | Role::Batch => false,
                    };
                    let Some(scope) = scope else {
                        match role {
                            Role::Address => {
                                inputs.insert(slot.clone());
                            }
                            Role::Request | Role::Registry | Role::Batch | Role::Selector => {
                                if reached_inputs.insert((role, slot))
                                    && let Some(nodes) = self.arguments.get(slot)
                                {
                                    pending.extend(nodes.iter().map(|&id| (None, role, id)));
                                }
                            }
                            Role::Module => {
                                if result.callers.insert(slot.clone())
                                    && let Some(nodes) = self.arguments.get(slot)
                                {
                                    pending
                                        .extend(nodes.iter().map(|&id| (None, Role::Module, id)));
                                }
                            }
                        };
                        continue;
                    };
                    let summary = summaries.get_mut(&scope).expect("registered call");
                    if summary.inputs.insert((slot.index, role)) {
                        for (caller, call) in &summary.callers {
                            let Origin::Call(_, inputs) = &self.nodes[*call] else {
                                unreachable!()
                            };
                            pending.extend(
                                inputs[slot.index]
                                    .iter()
                                    .map(|&id| (caller.clone(), role, id)),
                            );
                        }
                    }
                }
                Origin::Atoms(file, sites, names) => {
                    if role != Role::Module {
                        continue;
                    }
                    for name in names {
                        directory_roles::record(&mut refs[*file], sites, name);
                        if let Some(helper) = helpers::provider(name) {
                            refs[*file].helpers.insert(helper);
                        }
                    }
                }
                Origin::Batch(messages) => {
                    if role == Role::Batch {
                        pending.extend(
                            messages
                                .iter()
                                .map(|&id| (scope.clone(), Role::Request, id)),
                        );
                    }
                }
                Origin::Envelope(messages) => {
                    if role == Role::Request {
                        pending.extend(messages.iter().map(|&id| (scope.clone(), Role::Batch, id)));
                    }
                }
                Origin::Callback(protocol, modules, selectors) => {
                    if role == *protocol {
                        pending.extend(modules.iter().map(|&id| (scope.clone(), Role::Module, id)));
                        pending.extend(
                            selectors
                                .iter()
                                .map(|&id| (scope.clone(), Role::Selector, id)),
                        );
                    }
                }
                Origin::Via(file, providers) => {
                    // In Registry.dispatch the same three fields are an MFA
                    // for the Erlang module :via. The second field is a
                    // function selector in that context.
                    if role == Role::Registry {
                        pending.extend(
                            providers
                                .iter()
                                .map(|&id| (scope.clone(), Role::Selector, id)),
                        );
                    }
                    if role == Role::Address {
                        refs[*file].helpers.insert(Helper::ServerReport);
                        pending.extend(
                            providers
                                .iter()
                                .map(|&id| (scope.clone(), Role::Module, id)),
                        );
                    }
                }
                Origin::Call(target, inputs) => {
                    let key = (target.clone(), role);
                    let summary = summaries.entry(key.clone()).or_default();
                    if summary.callers.is_empty()
                        && let Some(outputs) = self.bodies.get(target)
                    {
                        pending.extend(outputs.iter().map(|&id| (Some(key.clone()), role, id)));
                    }
                    for &(position, required) in &summary.inputs {
                        pending.extend(
                            inputs[position]
                                .iter()
                                .map(|&id| (scope.clone(), required, id)),
                        );
                    }
                    summary.callers.insert((scope, node));
                }
            }
        }
        result
    }
}
