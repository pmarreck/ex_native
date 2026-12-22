//! Match the original argument with the expanded call. A conditional
//! may return several aliases at the same argument position. Keep these
//! distinct from a bare alias used in a tuple or a direct call.
use super::{
    Argument, BTreeMap, Flow, Position, Term, atom, child_modules, directory_roles, is_true,
    position, remote, returns, triple, walk,
};

#[derive(Default)]
pub(super) struct Arguments {
    literals: BTreeMap<Argument, Position>,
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
                && let Some((clause, alias)) = returns::literal_return(site.0, args)
            {
                self.literal_returns.insert(clause, alias);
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
