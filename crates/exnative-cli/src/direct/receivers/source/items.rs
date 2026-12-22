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
    Alternatives(Vec<Vec<ItemSite>>),
    Items(Vec<ItemSite>),
    Cons(Vec<ItemSite>),
    Tuple(Vec<ItemSite>),
}
#[derive(Clone)]
pub(super) enum ItemSite {
    Other(FieldKey),
    Number(String),
    Bits(Position),
    Float(u64),
    Binary(Vec<u8>),
    List(Vec<ItemSite>),
    Cons(Vec<ItemSite>, Box<ItemSite>),
    Result(Position, Vec<Position>),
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
            let mut lists = Vec::new();
            super::directory_roles::return_values(term, &mut |result| {
                if let Some(items) = list(result).and_then(ItemSite::read) {
                    lists.push(items);
                }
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
            if pairs.is_empty() && !lists.is_empty() {
                return Some(Self::Alternatives(lists));
            }
            return (!pairs.is_empty()).then_some(Self::Branches(pairs));
        }
        let items = list(term)?;
        if let Some((op, _, _)) = items.last().and_then(triple)
            && atom(op) == Some("|")
        {
            return ItemSite::read(std::slice::from_ref(term)).map(Self::Cons);
        }
        ItemSite::read(items).map(Self::Items)
    }

    pub(super) fn locate(
        &self,
        arg: &mut crate::wire::Expr,
        refs: &mut References,
        remote: &RemoteAliases,
    ) {
        use crate::wire::Node;
        let sites = match self {
            Self::Alternatives(lists) => {
                let mut pending = vec![arg];
                while let Some(result) = pending.pop() {
                    let site = (result.span.line as usize, result.span.column as usize);
                    match &mut result.node {
                        Node::Case { clauses, .. } => {
                            pending.extend(clauses.iter_mut().map(|c| &mut c.body))
                        }
                        Node::Block { items } => pending.extend(items.last_mut()),
                        Node::Cond { entries } => {
                            pending.extend(entries.iter_mut().map(|(_, body)| body))
                        }
                        Node::List { items, tail: None } => {
                            // Several source branches can have the same
                            // expanded list. Share a token only within one
                            // position of this particular result, even when
                            // adjacent entries have the same module name.
                            let mut locations = super::BTreeMap::new();
                            for sites in lists {
                                if !ItemSite::matches(sites, items, refs, remote, Some(site)) {
                                    continue;
                                }
                                for (index, (source, item)) in
                                    sites.iter().zip(items.iter_mut()).enumerate()
                                {
                                    if let ItemSite::Alias(alias) = source {
                                        if let Some(&first) = locations.get(&index) {
                                            refs.result_sites.insert(*alias, first);
                                        } else {
                                            locations.insert(index, *alias);
                                            refs.tuple_sites.record(item, *alias);
                                        }
                                    } else {
                                        ItemSite::apply(
                                            std::slice::from_ref(source),
                                            std::slice::from_mut(item),
                                            refs,
                                            remote,
                                            true,
                                        );
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                return;
            }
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
            Self::Cons(sites) => {
                ItemSite::locate(sites, std::slice::from_mut(arg), refs, remote);
                return;
            }
            Self::Items(sites) => sites,
        };
        let parent = (arg.span.line as usize, arg.span.column as usize);
        if let Node::List { items, tail: None } = &mut arg.node
            && ItemSite::matches(sites, items, refs, remote, Some(parent))
        {
            let nested = sites.iter().any(|site| matches!(site, ItemSite::Tuple(_)));
            ItemSite::apply(sites, items, refs, remote, nested);
        }
    }
}

impl ItemSite {
    fn negative(term: &Term) -> Option<Self> {
        use exnative_syntax::term::Integer;
        match term {
            Term::Integer(Integer::Small(n)) => Some(Self::Number((-i128::from(*n)).to_string())),
            Term::Integer(Integer::Big {
                negative,
                magnitude,
            }) => Some(Self::Number(
                exnative_eval::bigint::Big::from_le_bytes(!*negative, magnitude).to_decimal(),
            )),
            Term::Float(n) => Some(Self::Float((-n).to_bits())),
            _ => None,
        }
    }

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
            Self::Tuple(items) | Self::List(items) => items.iter().any(Self::has_alias),
            Self::Cons(items, tail) => items.iter().any(Self::has_alias) || tail.has_alias(),
            Self::Result(_, aliases) => !aliases.is_empty(),
            Self::Alias(_) | Self::Map(_, Some(_)) => true,
            Self::Bits(_)
            | Self::Number(_)
            | Self::Float(_)
            | Self::Binary(_)
            | Self::Other(_)
            | Self::Map(_, None) => false,
        }
    }

    // Keep even a nested tuple with no aliases so that its shape
    // participates in matching without hiding a sibling's alias.
    fn shape<'a>(items: impl IntoIterator<Item = &'a Term>) -> Option<Vec<Self>> {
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
            } else if let Some((head, meta, _)) = triple(item)
                && atom(head) == Some("<<>>")
            {
                sites.push(Self::Bits(position(meta)?));
            } else if let Some((head, _, args)) = triple(item)
                && atom(head) == Some("-")
                && let Some([number]) = list(args)
                && let Some(site) = Self::negative(number)
            {
                sites.push(site);
            } else if let Some(fields) = Self::tuple(item) {
                sites.push(Self::Tuple(Self::shape(fields)?));
            } else if let Some(fields) = list(item) {
                // Lowering splits the quoted | node into heads and a
                // tail. Check both shapes before assigning any tokens.
                let (heads, tail) = crate::direct::expressions::list_parts(fields, None);
                let heads = Self::shape(heads)?;
                sites.push(if let Some(rest) = tail {
                    Self::Cons(heads, Box::new(Self::shape([rest])?.pop()?))
                } else {
                    Self::List(heads)
                });
            } else if let Some((head, meta, _)) = triple(item)
                && matches!(
                    atom(head),
                    Some("if" | "unless" | "cond" | "case" | "__block__")
                )
                && !super::is_true(meta, "generated")
            {
                sites.push(Self::Result(
                    position(meta)?,
                    super::directory_roles::result_aliases(item),
                ));
            } else {
                use exnative_syntax::term::Integer;
                sites.push(match item {
                    Term::Integer(Integer::Small(n)) => Self::Number(n.to_string()),
                    Term::Integer(Integer::Big {
                        negative,
                        magnitude,
                    }) => Self::Number(
                        exnative_eval::bigint::Big::from_le_bytes(*negative, magnitude)
                            .to_decimal(),
                    ),
                    Term::Float(n) => Self::Float(n.to_bits()),
                    Term::Binary(bytes) => Self::Binary(bytes.clone()),
                    _ => Self::Other(FieldKey::read(item)?),
                });
            }
        }
        Some(sites)
    }

    fn matches(
        sites: &[Self],
        items: &[crate::wire::Expr],
        refs: &References,
        remote: &RemoteAliases,
        parent: Option<Position>,
    ) -> bool {
        use crate::wire::Node;
        sites.len() == items.len() && sites.iter().zip(items).all(|(site, item)| match site {
            Self::Other(key) => key.matches(item, refs, remote),
            Self::Bits(site) => matches!(item.node, Node::BitBuild { .. }) && *site == (item.span.line as usize, item.span.column as usize),
            Self::Number(n) => matches!(&item.node, Node::Integer { decimal } if decimal == n),
            Self::Float(n) => matches!(&item.node, Node::Float { bits } if u64::from_str_radix(bits, 16) == Ok(*n)),
            Self::Binary(bytes) => matches!(&item.node, Node::Binary { hex } if *hex == crate::direct::bits::hex(bytes)),
            Self::Cons(heads, rest) => {
                let parent = Some((item.span.line as usize, item.span.column as usize));
                matches!(&item.node, Node::List { items, tail: Some(tail) }
                    if Self::matches(heads, items, refs, remote, parent)
                    && Self::matches(std::slice::from_ref(rest.as_ref()), std::slice::from_ref(tail.as_ref()), refs, remote, parent))
            }
            Self::List(children) => {
                matches!(&item.node, Node::List { items, tail: None } if Self::matches(children, items, refs, remote, Some((item.span.line as usize, item.span.column as usize))))
            }
            Self::Result(site, _) => {
                // Expansion can give a conditional its enclosing list's
                // span. The whole list must still match, item for item.
                let actual = (item.span.line as usize, item.span.column as usize);
                matches!(item.node, Node::Case { .. } | Node::Cond { .. } | Node::Block { .. })
                    && (*site == actual || parent == Some(actual))
            }
            Self::Map(location, _) => {
                matches!(item.node, Node::Map { .. })
                    && *location == (item.span.line as usize, item.span.column as usize)
            }
            Self::Alias(pos) => {
                matches!(&item.node,Node::Atom{value,..} if alias_at(*pos,value,refs))
            }
            Self::Tuple(children) => {
                matches!(&item.node,Node::Tuple{items} if Self::matches(children, items, refs, remote, Some((item.span.line as usize, item.span.column as usize))))
            }
        })
    }

    pub(super) fn locate(
        sites: &[Self],
        items: &mut [crate::wire::Expr],
        refs: &mut References,
        remote: &RemoteAliases,
    ) {
        if Self::matches(sites, items, refs, remote, None) {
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
                Self::Cons(heads, rest) => {
                    if let crate::wire::Node::List {
                        items,
                        tail: Some(tail),
                    } = &mut item.node
                    {
                        Self::apply(heads, items, refs, remote, true);
                        Self::apply(
                            std::slice::from_ref(rest.as_ref()),
                            std::slice::from_mut(tail.as_mut()),
                            refs,
                            remote,
                            true,
                        );
                    }
                }
                Self::List(children) => {
                    if let crate::wire::Node::List { items, .. } = &mut item.node {
                        Self::apply(children, items, refs, remote, tuple);
                    }
                }
                Self::Result(_, aliases) => {
                    super::ArgumentSites::result_atoms(item, |result, value| {
                        // Expansion can give the same span to every result.
                        // Keep a single token for each expression identity.
                        // All matching aliases in this item denote that same
                        // result, never a namesake in a different position.
                        let mut tokens = aliases
                            .iter()
                            .copied()
                            .filter(|&site| alias_at(site, value, refs))
                            .collect::<Vec<_>>()
                            .into_iter();
                        if let Some(first) = tokens.next() {
                            refs.tuple_sites.record(result, first);
                            for alias in tokens {
                                refs.result_sites.insert(alias, first);
                            }
                        }
                    });
                }
                Self::Tuple(children) => {
                    if let crate::wire::Node::Tuple { items } = &mut item.node {
                        Self::apply(children, items, refs, remote, true);
                    }
                }
                Self::Map(_, Some(fields)) => fields.locate(item, refs, remote),
                Self::Bits(_)
                | Self::Number(_)
                | Self::Float(_)
                | Self::Binary(_)
                | Self::Other(_)
                | Self::Map(_, None) => (),
            }
        }
    }
}
