use super::{
    FieldKey, PairSites, Position, References, RemoteAliases, Term, alias_at, atom, list,
    locate_atom, position, triple,
};
// An ordinary list can pass a handler to a writer through List.first
// or a list pattern. Require the entire expanded list to match before
// relocating any element. A literal atom has no alias site.
#[derive(Clone)]
pub(super) enum ListSites {
    Pairs(PairSites),
    Pair(FieldKey, PairSites),
    Branches(super::BTreeMap<Position, (FieldKey, PairSites)>),
    Items(Vec<ItemSite>),
    Tuple(Vec<ItemSite>),
}
#[derive(Clone)]
pub(super) enum ItemSite {
    Other(FieldKey),
    Tuple(Vec<ItemSite>),
    Map(Position, Option<PairSites>),
    Alias(Position),
}
impl ListSites {
    pub(super) fn read(term: &Term) -> Option<Self> {
        // An alias expands to an atom, not a call to __aliases__/1.
        // Match that occurrence with the tuple's other fields below.
        if let [key, value] = super::super::tuple(term)
            && !matches!(triple(key), Some((op, _, _)) if atom(op) == Some("__aliases__"))
            && let Some(fields) = PairSites::read(value)
            && fields.map
            && let Some(key) = FieldKey::read(key)
        {
            return Some(Self::Pair(key, fields));
        }
        if let Some(items) = ItemSite::tuple(term) {
            return ItemSite::read(items).map(Self::Tuple);
        }
        if let Some(fields) = PairSites::read(term) {
            return Some(Self::Pairs(fields));
        }
        // Expansion can reverse branches. Use the location of the map
        // that the branch returns, never the condition or a pattern.
        if let Some((op, _, _)) = triple(term)
            && matches!(
                atom(op),
                Some("if" | "unless" | "cond" | "case" | "with" | "__block__")
            )
        {
            let mut pairs = super::BTreeMap::new();
            super::directory_roles::return_values(term, &mut |result| {
                if let [key, value] = super::super::tuple(result)
                    && let Some((head, meta, _)) = triple(value)
                    && atom(head) == Some("%{}")
                    && !super::is_true(meta, "generated")
                    && let Some(site) = position(meta)
                    && let Some(key) = FieldKey::read(key)
                    && let Some(fields) = PairSites::read(value)
                {
                    pairs.insert(site, (key, fields));
                }
            });
            return (!pairs.is_empty()).then_some(Self::Branches(pairs));
        }
        ItemSite::read(list(term)?).map(Self::Items)
    }

    pub(super) fn locate(
        &self,
        arg: &mut crate::wire::Expr,
        refs: &mut References,
        remote: &RemoteAliases,
    ) {
        use crate::wire::Node;
        let sites = match self {
            Self::Pairs(fields) => return fields.locate(arg, refs, remote),
            Self::Pair(expected, fields) => {
                if let Node::Tuple { items } = &mut arg.node
                    && let [key, value] = items.as_mut_slice()
                    && expected.matches(key, refs, remote)
                {
                    fields.locate(value, refs, remote);
                }
                return;
            }
            Self::Branches(pairs) => {
                let mut pending = vec![arg];
                while let Some(result) = pending.pop() {
                    match &mut result.node {
                        Node::Case { clauses, .. } => {
                            pending.extend(clauses.iter_mut().map(|clause| &mut clause.body))
                        }
                        Node::Block { items } => pending.extend(items.last_mut()),
                        Node::Cond { entries } => {
                            pending.extend(entries.iter_mut().map(|(_, body)| body))
                        }
                        Node::Tuple { items } => {
                            if let [key, value] = items.as_mut_slice()
                                && let Some((expected, fields)) = pairs
                                    .get(&(value.span.line as usize, value.span.column as usize))
                                && expected.matches(key, refs, remote)
                            {
                                fields.locate(value, refs, remote);
                            }
                        }
                        _ => (),
                    }
                }
                return;
            }
            Self::Tuple(sites) => {
                if let Node::Tuple { items } = &mut arg.node {
                    ItemSite::locate(sites, items, refs, remote);
                }
                return;
            }
            Self::Items(sites) => sites,
        };
        if let Node::List { items, tail: None } = &mut arg.node
            && ItemSite::matches(sites, items, refs, remote)
        {
            let nested = sites.iter().any(|site| matches!(site, ItemSite::Tuple(_)));
            ItemSite::apply(sites, items, refs, remote, nested);
        }
    }
}

impl ItemSite {
    // Two-element tuples have no enclosing metadata in quoted syntax.
    // Larger literals carry their items as the arguments of {}.
    pub(super) fn tuple(term: &Term) -> Option<&[Term]> {
        if let [_, _] = super::super::tuple(term) {
            return Some(super::super::tuple(term));
        }
        let (head, meta, args) = triple(term)?;
        if atom(head) == Some("{}") && !super::is_true(meta, "generated") {
            list(args)
        } else {
            None
        }
    }

    pub(super) fn read(items: &[Term]) -> Option<Vec<Self>> {
        let sites = Self::shape(items)?;
        sites.iter().any(Self::has_alias).then_some(sites)
    }

    fn has_alias(&self) -> bool {
        match self {
            Self::Tuple(items) => items.iter().any(Self::has_alias),
            Self::Alias(_) | Self::Map(_, Some(_)) => true,
            Self::Other(_) | Self::Map(_, None) => false,
        }
    }

    // Keep even a nested tuple with no aliases so that its shape
    // participates in matching without hiding a sibling's alias.
    fn shape(items: &[Term]) -> Option<Vec<Self>> {
        let mut sites = Vec::new();
        for item in items {
            if let Some((head, meta, _)) = triple(item)
                && atom(head) == Some("__aliases__")
            {
                sites.push(ItemSite::Alias(position(meta)?));
            } else if let Some((head, meta, _)) = triple(item)
                && atom(head) == Some("%{}")
            {
                sites.push(ItemSite::Map(position(meta)?, PairSites::read(item)));
            } else if let Some(fields) = Self::tuple(item) {
                sites.push(Self::Tuple(Self::shape(fields)?));
            } else {
                sites.push(Self::Other(FieldKey::read(item)?));
            }
        }
        Some(sites)
    }

    fn matches(
        sites: &[Self],
        items: &[crate::wire::Expr],
        refs: &References,
        remote: &RemoteAliases,
    ) -> bool {
        use crate::wire::Node;
        sites.len() == items.len() && sites.iter().zip(items).all(|(site, item)| match site {
            Self::Other(key) => key.matches(item, refs, remote),
            Self::Map(location, _) => {
                matches!(item.node, Node::Map { .. })
                    && *location == (item.span.line as usize, item.span.column as usize)
            }
            Self::Alias(pos) => {
                matches!(&item.node,Node::Atom{value,..} if alias_at(*pos,value,refs))
            }
            Self::Tuple(children) => {
                matches!(&item.node,Node::Tuple{items} if Self::matches(children,items,refs,remote))
            }
        })
    }

    pub(super) fn locate(
        sites: &[Self],
        items: &mut [crate::wire::Expr],
        refs: &mut References,
        remote: &RemoteAliases,
    ) {
        if Self::matches(sites, items, refs, remote) {
            Self::apply(sites, items, refs, remote, true);
        }
    }

    fn apply(
        sites: &[Self],
        items: &mut [crate::wire::Expr],
        refs: &mut References,
        remote: &RemoteAliases,
        tuple: bool,
    ) {
        for (site, item) in sites.iter().zip(items) {
            match site {
                Self::Alias(pos) if tuple => refs.tuple_sites.record(item, *pos),
                Self::Alias(pos) => locate_atom(*pos, item, refs),
                Self::Tuple(children) => {
                    if let crate::wire::Node::Tuple { items } = &mut item.node {
                        Self::apply(children, items, refs, remote, true);
                    }
                }
                Self::Map(_, Some(fields)) => fields.locate(item, refs, remote),
                Self::Other(_) | Self::Map(_, None) => (),
            }
        }
    }
}
