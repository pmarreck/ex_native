use super::{
    FieldKey, PairSites, Position, References, Term, alias_at, atom, list, locate_atom, position,
    triple,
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
}
#[derive(Clone)]
pub(super) enum ItemSite {
    Other(FieldKey),
    Map(Position, Option<PairSites>),
    Alias(Position),
}
impl ListSites {
    pub(super) fn read(term: &Term) -> Option<Self> {
        if let [key, value] = super::super::tuple(term)
            && let Some(fields) = PairSites::read(value)
            && fields.map
        {
            return Some(Self::Pair(FieldKey::read(key)?, fields));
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
        let mut sites = Vec::new();
        for item in list(term)? {
            if let Some((head, meta, _)) = triple(item)
                && atom(head) == Some("__aliases__")
            {
                sites.push(ItemSite::Alias(position(meta)?));
            } else if let Some((head, meta, _)) = triple(item)
                && atom(head) == Some("%{}")
            {
                sites.push(ItemSite::Map(position(meta)?, PairSites::read(item)));
            } else {
                sites.push(ItemSite::Other(FieldKey::read(item)?));
            }
        }
        sites
            .iter()
            .any(|item| matches!(item, ItemSite::Alias(_) | ItemSite::Map(_, Some(_))))
            .then_some(Self::Items(sites))
    }

    pub(super) fn locate(&self, arg: &mut crate::wire::Expr, refs: &References) {
        use crate::wire::Node;
        let sites = match self {
            Self::Pairs(fields) => return fields.locate(arg, refs),
            Self::Pair(expected, fields) => {
                if let Node::Tuple { items } = &mut arg.node
                    && let [key, value] = items.as_mut_slice()
                    && expected.matches(key, refs)
                {
                    fields.locate(value, refs);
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
                                && expected.matches(key, refs)
                            {
                                fields.locate(value, refs);
                            }
                        }
                        _ => (),
                    }
                }
                return;
            }
            Self::Items(sites) => sites,
        };
        let Node::List { items, tail: None } = &mut arg.node else {
            return;
        };
        if items.len() != sites.len()
            || !sites
                .iter()
                .zip(items.iter())
                .all(|(site, item)| match site {
                    ItemSite::Other(key) => key.matches(item, refs),
                    ItemSite::Map(location, _) => {
                        matches!(item.node, Node::Map { .. })
                            && *location == (item.span.line as usize, item.span.column as usize)
                    }
                    ItemSite::Alias(pos) => {
                        matches!(&item.node,Node::Atom{value,..} if alias_at(*pos,value,refs))
                    }
                })
        {
            return;
        }
        for (site, item) in sites.iter().zip(items) {
            match site {
                ItemSite::Alias(pos) => locate_atom(*pos, item, refs),
                ItemSite::Map(_, Some(fields)) => fields.locate(item, refs),
                ItemSite::Other(_) | ItemSite::Map(_, None) => (),
            }
        }
    }
}
