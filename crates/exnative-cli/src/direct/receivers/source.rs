//! Match the original argument with the expanded call. A conditional
//! may return several aliases at the same argument position. Keep these
//! distinct from a bare alias used in a tuple or a direct call.
mod items;
mod remote;
use super::{
    Argument, BTreeMap, Flow, Position, References, Term, atom, child_modules, directory_roles,
    is_true, list, position, remote, returns, triple,
};
use items::ListSites;
use remote::RemoteAliases;

#[derive(Default)]
pub(super) struct Arguments {
    literals: BTreeMap<Argument, Position>,
    lists: BTreeMap<Argument, ListSites>,
    returned_lists: BTreeMap<Position, ListSites>,
    pub(super) fields: BTreeMap<(Position, String), Position>,
    branches: BTreeMap<Argument, Vec<Position>>,
}

impl Arguments {
    pub(super) fn literal(&self, key: &Argument) -> Option<&Position> {
        self.literals.get(key)
    }

    pub(super) fn results(
        &self,
        meta: &Term,
        name: &str,
        arity: usize,
        index: usize,
    ) -> &[Position] {
        let Some(site) = position(meta).filter(|_| !is_true(meta, "generated")) else {
            return &[];
        };
        let key = Argument {
            site,
            name: name.into(),
            arity,
            index,
        };
        if let Some(alias) = self.literal(&key) {
            return std::slice::from_ref(alias);
        }
        self.branches
            .get(&key)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

impl Flow {
    /// The edges are shared by all files. The syntax index covers only
    /// the current file so equal positions never share an alias.
    pub(in crate::direct) fn enter(&mut self, file: usize, forms: &Term) {
        self.file = file;
        self.source.literals.clear();
        self.source.lists.clear();
        self.source.returned_lists.clear();
        self.source.fields.clear();
        self.source.branches.clear();
        self.literal_returns.clear();
        self.children.clear();
        self.spec_aliases.clear();
        self.directory_roles.reset();
        walk(forms, &mut |head, meta, args| {
            let Some(name) = atom(head).or_else(|| remote(head).map(|(_, name)| name)) else {
                return;
            };
            let Some(site) = position(meta) else { return };
            self.directory_roles.index(site, name, args);
            if name == "%{}" && !is_true(meta, "generated") {
                self.source.index_fields(site, args);
            }
            if matches!(name, "def" | "defp")
                && let Some((clause, body)) = returns::definition_result(site.0, args)
            {
                let aliases = directory_roles::result_aliases(body);
                if !aliases.is_empty() {
                    self.literal_returns.insert(clause, aliases);
                }
                if list(body).is_some()
                    && let Some(sites) = ListSites::read(body)
                {
                    self.source.returned_lists.insert(clause, sites);
                }
            }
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
                if let Some(fields) = ListSites::read(arg) {
                    self.source.lists.insert(
                        Argument {
                            site,
                            name: name.into(),
                            arity: args.len(),
                            index,
                        },
                        fields,
                    );
                }
                if let Some((op, meta, _)) = triple(arg)
                    && atom(op) == Some("__aliases__")
                    && let Some(alias) = position(meta)
                {
                    if name == "{}" && args.len() == 3 && index == 0 {
                        self.start_tuples.push((file, site, alias));
                    }
                    self.source.literals.insert(
                        Argument {
                            site,
                            name: name.into(),
                            arity: args.len(),
                            index,
                        },
                        alias,
                    );
                } else {
                    let aliases = directory_roles::result_aliases(arg);
                    if !aliases.is_empty() {
                        self.source.branches.insert(
                            Argument {
                                site,
                                name: name.into(),
                                arity: args.len(),
                                index,
                            },
                            aliases,
                        );
                    }
                }
            }
        });
    }
}

impl Flow {
    pub(in crate::direct) fn argument_sites(&self) -> ArgumentSites {
        ArgumentSites {
            remote: RemoteAliases::default(),
            returns: self.literal_returns.clone(),
            atoms: self.source.literals.clone(),
            branches: self.source.branches.clone(),
            lists: self.source.lists.clone(),
            returned_lists: self.source.returned_lists.clone(),
        }
    }
}

// Expansion turns alias arguments into bare atoms. Match the exact
// call and parameter position before carrying a location into analysis.
#[derive(Default)]
pub(in crate::direct) struct ArgumentSites {
    remote: RemoteAliases,
    returns: BTreeMap<Position, Vec<Position>>,
    atoms: BTreeMap<Argument, Position>,
    branches: BTreeMap<Argument, Vec<Position>>,
    lists: BTreeMap<Argument, ListSites>,
    returned_lists: BTreeMap<Position, ListSites>,
}

impl ArgumentSites {
    // After expansion a returned literal can inherit the anonymous
    // clause's arrow position. Use the source results of that exact
    // clause, excluding guards, conditions and other call arguments.
    pub(in crate::direct) fn locate_return(
        &self,
        meta: &Term,
        body: &crate::wire::Expr,
        refs: &mut References,
    ) {
        let Some(site) = position(meta).filter(|_| !is_true(meta, "generated")) else {
            return;
        };
        let key = Argument {
            site,
            name: "->".into(),
            arity: 2,
            index: 1,
        };
        let aliases = if let Some(alias) = self.atoms.get(&key) {
            std::slice::from_ref(alias)
        } else if let Some(sites) = self.branches.get(&key) {
            sites.as_slice()
        } else {
            return;
        };
        Self::locate_result(aliases, body, refs);
    }

    // Named helpers can return an atom whose expanded position is the
    // do block. Join the definition clause to its original result sites.
    pub(in crate::direct) fn locate_definition(
        &self,
        meta: &Term,
        body: &mut crate::wire::Expr,
        refs: &mut References,
    ) {
        let Some(site) = position(meta).filter(|_| !is_true(meta, "generated")) else {
            return;
        };
        if let Some(aliases) = self.returns.get(&site) {
            Self::locate_result(aliases, body, refs);
        }
        // A helper can return a list of pairs directly to an environment
        // write. Match the entire expanded value before assigning any
        // token, just as for a list passed directly to the writer.
        if let Some(sites) = self.returned_lists.get(&site) {
            sites.locate(body, refs, &self.remote);
        }
    }

    fn locate_result(aliases: &[Position], body: &crate::wire::Expr, refs: &mut References) {
        Self::result_atoms(body, |result, value| {
            for &alias in aliases {
                if alias_at(alias, value, refs) {
                    let span = &result.span;
                    refs.result_sites
                        .insert(alias, (span.line as usize, span.column as usize));
                }
            }
        });
    }

    fn result_atoms(body: &crate::wire::Expr, mut visit: impl FnMut(&crate::wire::Expr, &str)) {
        use crate::wire::Node;
        let mut pending = vec![body];
        while let Some(result) = pending.pop() {
            match &result.node {
                Node::Case { clauses, .. } => {
                    pending.extend(clauses.iter().map(|clause| &clause.body))
                }
                Node::Block { items } => pending.extend(items.last()),
                Node::Cond { entries } => pending.extend(entries.iter().map(|(_, body)| body)),
                Node::Atom { value, .. } => visit(result, value),
                _ => {}
            }
        }
    }

    // A match has a pattern on its left. Only the expression on the
    // right can supply a list to a subsequent configuration write.
    pub(in crate::direct) fn locate_assignment(
        &self,
        meta: &Term,
        value: &mut crate::wire::Expr,
        refs: &mut References,
    ) {
        if let Some(site) = position(meta).filter(|_| !is_true(meta, "generated")) {
            self.locate_value(
                &Argument {
                    site,
                    name: "=".into(),
                    arity: 2,
                    index: 1,
                },
                value,
                refs,
            );
        }
    }

    pub(in crate::direct) fn locate(
        &self,
        meta: &Term,
        name: &str,
        args: &mut [crate::wire::Expr],
        refs: &mut References,
    ) {
        let Some(site) = position(meta).filter(|_| !is_true(meta, "generated")) else {
            return;
        };
        let arity = args.len();
        for (index, arg) in args.iter_mut().enumerate() {
            let key = Argument {
                site,
                name: name.into(),
                arity,
                index,
            };
            self.locate_value(&key, arg, refs);
        }
    }

    fn locate_value(&self, key: &Argument, arg: &mut crate::wire::Expr, refs: &mut References) {
        use crate::wire::Node;
        if let Some(&alias) = self.atoms.get(key) {
            if key.name == "=" {
                if let Node::Atom { value, .. } = &arg.node
                    && alias_at(alias, value, refs)
                {
                    refs.result_sites
                        .insert(alias, (arg.span.line as usize, arg.span.column as usize));
                }
            } else {
                locate_atom(alias, arg, refs);
            }
        } else if let Some(fields) = self.lists.get(key) {
            // Assignment can bind a whole list, a single pair or its
            // map value. Each shape verifies the expanded keys first.
            fields.locate(arg, refs, &self.remote);
            // An alternative result can itself be an alias. Only visit
            // returned values, never tuple fields, keys, or conditions.
            if let ListSites::Branches(_) | ListSites::Alternatives(_) = fields
                && let Some(aliases) = self.branches.get(key)
            {
                Self::locate_result(aliases, arg, refs);
            }
        } else if let Some(aliases) = self.branches.get(key) {
            // A branch can return a module alongside a raw atom, a number
            // or a container. Follow just the results, including nested
            // branches and the last expression in a block.
            Self::locate_result(aliases, arg, refs);
        }
    }
}

fn alias_at((line, column): Position, value: &str, refs: &References) -> bool {
    refs.source.modules.get(value).is_some_and(|facts| {
        facts.iter().any(|fact| {
            !fact.assumed && !fact.typespec && (fact.line, fact.column) == (line, column)
        })
    })
}

fn locate_atom((line, column): Position, arg: &mut crate::wire::Expr, refs: &References) {
    if let crate::wire::Node::Atom { value, .. } = &arg.node
        && alias_at((line, column), value, refs)
    {
        arg.span.line = line as u32;
        arg.span.column = column as u32;
        arg.span.end_line = None;
        arg.span.end_column = None;
    }
}

// Validate the whole key sequence at each level. A macro can change
// the arity or reorder fields. Duplicate keys keep their own positions.
#[derive(Clone)]
struct PairSites {
    map: bool,
    fields: Vec<(FieldKey, Option<FieldSite>)>,
}
#[derive(Clone, PartialEq, Eq)]
enum FieldKey {
    Atom(String),
    Variable(Position),
    Call(Position, String, usize),
    Remote(Position, Position, String, usize),
}
#[derive(Clone)]
enum FieldSite {
    Alias(Position),
    Nested(PairSites),
    Tuple(Vec<items::ItemSite>),
}
impl PairSites {
    fn read(term: &Term) -> Option<Self> {
        let mut fields = Vec::new();
        let (map, items) = if let Some((head, _, args)) = triple(term)
            && atom(head) == Some("%{}")
        {
            (true, list(args)?)
        } else {
            (false, list(term)?)
        };
        for item in items {
            let [key, value] = super::tuple(item) else {
                return None;
            };
            let key = FieldKey::read(key)?;
            let field = if let Some((head, meta, _)) = triple(value)
                && atom(head) == Some("__aliases__")
            {
                position(meta).map(FieldSite::Alias)
            } else {
                Self::read(value).map(FieldSite::Nested).or_else(|| {
                    items::ItemSite::read(items::ItemSite::tuple(value)?).map(FieldSite::Tuple)
                })
            };
            fields.push((key, field));
        }
        fields
            .iter()
            .any(|(_, site)| site.is_some())
            .then_some(Self { map, fields })
    }
    fn locate(&self, arg: &mut crate::wire::Expr, refs: &mut References, remote: &RemoteAliases) {
        use crate::wire::Node;
        let locate = |site: &Option<FieldSite>,
                      value: &mut crate::wire::Expr,
                      refs: &mut References| match site {
            Some(FieldSite::Alias(alias)) => locate_atom(*alias, value, refs),
            Some(FieldSite::Nested(fields)) => fields.locate(value, refs, remote),
            Some(FieldSite::Tuple(sites)) => {
                if let Node::Tuple { items } = &mut value.node {
                    items::ItemSite::locate(sites, items, refs, remote);
                }
            }
            None => (),
        };
        if self.map {
            let Node::Map { entries } = &mut arg.node else {
                return;
            };
            if self.fields.len() == entries.len()
                && self
                    .fields
                    .iter()
                    .zip(entries.iter())
                    .all(|((expected, _), (key, _))| expected.matches(key, refs, remote))
            {
                for ((_, site), (_, value)) in self.fields.iter().zip(entries) {
                    locate(site, value, refs);
                }
            }
            return;
        }
        let Node::List { items, tail: None } = &mut arg.node else {
            return;
        };
        if items.len() != self.fields.len() || !self.fields.iter().zip(items.iter()).all(|((expected, _), item)| {
            matches!(&item.node, Node::Tuple { items } if matches!(items.as_slice(), [key, _] if expected.matches(key, refs, remote)))
        }) {
            return;
        }
        for ((_, site), item) in self.fields.iter().zip(items) {
            if let Node::Tuple { items } = &mut item.node
                && let [_, value] = items.as_mut_slice()
            {
                locate(site, value, refs);
            }
        }
    }
}
pub(super) fn walk<'a>(term: &'a Term, visit: &mut impl FnMut(&'a Term, &'a Term, &'a [Term])) {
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
impl FieldKey {
    fn read(key: &Term) -> Option<Self> {
        Some(match key {
            Term::Atom(name) => FieldKey::Atom(name.clone()),
            _ => {
                // A variable key keeps its own position through expansion.
                // Require that exact occurrence before relocating any value.
                let (head, meta, context) = triple(key)?;
                if let Some((receiver, name)) = remote(head) {
                    let (op, module_meta, _) = triple(receiver)?;
                    if atom(op) != Some("__aliases__") || is_true(module_meta, "generated") {
                        return None;
                    }
                    return Some(FieldKey::Remote(
                        position(meta)?,
                        position(module_meta)?,
                        name.into(),
                        list(context)?.len(),
                    ));
                }
                let name = atom(head)?;
                if let Some(args) = list(context) {
                    FieldKey::Call(position(meta)?, name.into(), args.len())
                } else {
                    atom(context)?;
                    FieldKey::Variable(position(meta)?)
                }
            }
        })
    }
    fn matches(&self, key: &crate::wire::Expr, refs: &References, remote: &RemoteAliases) -> bool {
        use crate::wire::Node;
        let site = (key.span.line as usize, key.span.column as usize);
        match (self, &key.node) {
            (FieldKey::Atom(name), Node::Atom { value, .. }) => name == value,
            (FieldKey::Call(original, called, arity), Node::Call { name, args, .. }) => {
                *original == site && called == name && *arity == args.len()
            }
            (
                FieldKey::Remote(original, receiver, called, arity),
                Node::Call {
                    module: Some(module),
                    name,
                    args,
                },
            ) if *original == site && *arity == args.len() => {
                // Match the original module at this exact occurrence, including
                // calls rewritten by the expander to an Erlang built-in.
                remote.at(*receiver, refs).iter().any(|source| {
                    (source.strip_prefix("Elixir.") == Some(module.as_str()) && called == name)
                        || exnative_expander::rewrite::inline(source, called, *arity)
                            == Some((module.as_str(), name.as_str()))
                })
            }
            (FieldKey::Variable(original), Node::Variable { .. }) => *original == site,
            _ => false,
        }
    }
}
