//! Keep parameter keys symbolic until the caller supplies an argument.
//! A shared lookup helper may read both a label and a module from the
//! same options. Only the keys at the dispatching call are receivers.
#[cfg(feature = "independent")]
mod batches;
#[cfg(feature = "independent")]
mod copies;
#[cfg(feature = "independent")]
mod iteration;
use super::paths::{Path, Paths};
use crate::shapes::TypeKey;
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Literal(String),
    Parameter(usize),
    Any,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Copy)]
pub(super) enum Position {
    Row(usize),
    Collected,
    #[cfg(feature = "independent")]
    Every,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Side {
    Both,
    #[cfg(feature = "independent")]
    First,
    #[cfg(feature = "independent")]
    Last,
    // All occurrences, including rows hidden from both endpoints.
    #[cfg(feature = "independent")]
    Each,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Parameter(usize, Vec<Selection>),
    #[cfg(feature = "independent")]
    EveryParameter(usize, Vec<Selection>, Selection),
    // A list of already selected values, not raw keyword pairs.
    #[cfg(feature = "independent")]
    Values(Box<Source>),
    // The caller supplies the ordered pairs. Defer map insertion
    // until then so a helper can select the last duplicate key.
    Collected(usize, Vec<Selection>, TypeKey, Vec<Selection>),
    // Only an iteration of a known keyword list fixes the position.
    Cell(
        usize,
        Option<Position>,
        Vec<Selection>,
        Option<*const super::TypedExpr>,
    ),
    // A get_all_env entry needs one extra selection before the
    // receiver path begins. Its key can be supplied by a caller.
    Entry(usize, String, Vec<Selection>),
    // A fetch result only exposes its setting through the value field
    // of {:ok, value}. Keep this projection symbolic through helpers.
    Fetched(usize),
    // A directory is a receiver only when the address reaches an OTP
    // operation. The registration key never supplies that receiver.
    Via(Box<Source>),
    FieldParameter(usize, usize, Vec<Selection>),
    Pair(usize, Box<Source>),
    Member(Key, TypeKey, Box<Source>, Side),
    Guarded(BTreeSet<Test>, Box<Source>),
    Without(Box<Source>, BTreeSet<Key>),
    Literal(String),
    #[cfg(feature = "independent")]
    Stored(TypeKey, Option<Box<crate::analysis::app_env::WrittenAtom>>),
    #[cfg(feature = "independent")]
    Batch(TypeKey, Box<Source>),
    #[cfg(feature = "independent")]
    Flattened(usize),
    Unknown,
}

pub(super) type Sources = BTreeSet<Source>;
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Selection {
    key: Key,
    removed: BTreeSet<Key>,
}

impl Selection {
    pub(super) fn literal(&self) -> Option<String> {
        match &self.key {
            Key::Literal(name) if self.removed.is_empty() => Some(name.clone()),
            _ => None,
        }
    }
}

fn resolve_removed(keys: &BTreeSet<Key>, args: &[Sources]) -> BTreeSet<Key> {
    keys.iter()
        .filter_map(|key| match key {
            Key::Parameter(index) => single_key(&args[*index]),
            literal => Some(literal.clone()),
        })
        .collect()
}

fn single_key(keys: &Sources) -> Option<Key> {
    let key = keys.first().filter(|_| keys.len() == 1)?.key();
    (key != Key::Any).then_some(key)
}

impl Source {
    fn key(&self) -> Key {
        match self {
            Self::Literal(name) => Key::Literal(name.clone()),
            #[cfg(feature = "independent")]
            Self::Stored(_, Some(site)) => Key::Literal(site.name.clone()),
            Self::Parameter(index, path) if path.is_empty() => Key::Parameter(*index),
            _ => Key::Any,
        }
    }

    fn project(&self, key: Key, paths: &Paths) -> Self {
        self.project_without(key, BTreeSet::new(), paths)
    }

    fn project_without(&self, key: Key, removed: BTreeSet<Key>, paths: &Paths) -> Self {
        if removed.contains(&key) {
            return Self::Unknown;
        }
        let mut result = self.clone();
        match &mut result {
            #[cfg(feature = "independent")]
            Self::Member(_, _, _, Side::Last | Side::Each) => Self::Unknown,
            Self::Member(name, _, value, _) => {
                value
                    .as_ref()
                    .clone()
                    .guarded([Test(name.clone(), key, true)])
            }
            Self::Guarded(tests, value) => value
                .project_without(key, removed, paths)
                .guarded(tests.iter().cloned()),
            Self::Without(root, removed) => root.project_without(key, removed.clone(), paths),
            Self::Parameter(_, keys)
            | Self::Collected(_, _, _, keys)
            | Self::FieldParameter(_, _, keys)
            | Self::Cell(_, _, keys, _)
            | Self::Entry(_, _, keys) => {
                // One extra step distinguishes the leaf itself from a
                // lookup inside it. Deeper steps cannot reach a new leaf,
                // even when a recursive call keeps projecting its input.
                let envelope = matches!(
                    self,
                    Self::Parameter(..) | Self::Collected(..) | Self::Entry(..)
                );
                if keys.len() <= paths.depth() + usize::from(envelope) {
                    keys.push(Selection { key, removed });
                }
                result
            }
            _ => Self::Unknown,
        }
    }

    pub(super) fn resolve_with(
        &self,
        args: &[Sources],
        paths: &Paths,
        collect: &impl Fn(Option<usize>, TypeKey, Sources) -> Sources,
    ) -> Sources {
        if let Self::Via(directory) = self {
            return via(directory.resolve_with(args, paths, collect));
        }
        let (mut roots, keys) = match self {
            Self::Cell(index, position, keys, site) => (
                Sources::from([Self::Cell(*index, *position, Vec::new(), *site)]),
                keys,
            ),
            Self::Entry(index, name, keys) => (
                Sources::from([Self::Entry(*index, name.clone(), Vec::new())]),
                keys,
            ),
            Self::Parameter(index, keys) => (args[*index].clone(), keys),
            #[cfg(feature = "independent")]
            Self::Values(items) => return Self::values(items.resolve_with(args, paths, collect)),
            #[cfg(feature = "independent")]
            Self::EveryParameter(index, prefix, selector) => {
                let input = Self::Parameter(*index, prefix.clone());
                let selector = selector.in_caller(args);
                let mut values = Sources::new();
                for root in input.resolve_with(args, paths, collect) {
                    root.matching_rows(&selector, paths, &mut values);
                }
                return values;
            }
            #[cfg(feature = "independent")]
            Self::Batch(layout, item) => {
                return Self::batch(*layout, item.resolve_with(args, paths, collect));
            }
            #[cfg(feature = "independent")]
            Self::Flattened(index) => return Self::flatten(args[*index].clone()),
            Self::Collected(index, prefix, layout, keys) => {
                // Project the container before folding its entries. Only
                // a bare argument can use the caller's literal list.
                let source = Self::Parameter(*index, prefix.clone());
                let values = source.resolve_with(args, paths, collect);
                (
                    collect(prefix.is_empty().then_some(*index), *layout, values),
                    keys,
                )
            }
            Self::FieldParameter(index, position, keys) => (field(*position, &args[*index]), keys),
            Self::Without(root, removed) => {
                return exclude(
                    root.resolve_with(args, paths, collect),
                    resolve_removed(removed, args),
                );
            }
            Self::Guarded(tests, value) => {
                return value
                    .resolve_with(args, paths, collect)
                    .into_iter()
                    .map(|item| {
                        item.guarded(
                            tests.iter().map(|Test(a, b, eq)| {
                                Test(a.in_caller(args), b.in_caller(args), *eq)
                            }),
                        )
                    })
                    .collect();
            }
            Self::Member(key, layout, value, side) => {
                let keys = match key {
                    Key::Parameter(i) => args[*i].clone(),
                    Key::Literal(name) => Sources::from([Self::Literal(name.clone())]),
                    Key::Any => Sources::from([Self::Unknown]),
                };
                return insert(
                    Sources::new(),
                    &keys,
                    value.resolve_with(args, paths, collect),
                    *layout,
                )
                .into_iter()
                .map(|v| v.on_side(*side))
                .collect();
            }
            Self::Pair(position, source) => {
                return pair(*position, source.resolve_with(args, paths, collect));
            }
            _ => return Sources::from([self.clone()]),
        };
        for key in keys {
            roots = exclude(roots, resolve_removed(&key.removed, args));
            roots = match &key.key {
                Key::Parameter(index) => lookup(&roots, &args[*index], paths),
                key => roots
                    .iter()
                    .map(|root| root.project(key.clone(), paths))
                    .collect(),
            };
        }
        roots
    }

    fn direct_receivers(&self, paths: &Paths) -> BTreeSet<(usize, Path)> {
        let (index, keys) = match self {
            Self::Via(directory) => return directory.direct_receivers(paths),
            Self::Cell(index, _, keys, _) => (index, keys.as_slice()),
            Self::Entry(index, name, keys) => match keys.split_first() {
                Some((
                    Selection {
                        key: Key::Literal(key),
                        ..
                    },
                    rest,
                )) if key == name => (index, rest),
                Some((
                    Selection {
                        key: Key::Any,
                        removed,
                    },
                    rest,
                )) if !removed.contains(&Key::Literal(name.clone())) => (index, rest),
                _ => return BTreeSet::new(),
            },
            _ => return BTreeSet::new(),
        };
        let mut start = Path::default();
        if let Self::Cell(_, position, _, _) = self {
            match position {
                Some(Position::Row(i)) => start.position = Some(*i),
                Some(Position::Collected) => start.collected = true,
                #[cfg(feature = "independent")]
                Some(Position::Every) => (),
                None => (),
            }
        }
        let mut current = BTreeSet::from([start]);
        for key in keys {
            let mut next = BTreeSet::new();
            for prefix in current {
                match &key.key {
                    Key::Literal(name) => {
                        next.extend(paths.append(prefix, std::slice::from_ref(name)))
                    }
                    Key::Any => paths.children(*index, prefix, &mut next),
                    // The callee has no concrete receiver until the
                    // caller resolves this parameter.
                    Key::Parameter(_) => return BTreeSet::new(),
                }
            }
            if !key.removed.is_empty() {
                next.retain(|path| {
                    paths
                        .keys(*path)
                        .last()
                        .is_none_or(|name| !key.removed.contains(&Key::Literal(name.clone())))
                });
            }
            current = next;
        }
        current.into_iter().map(|path| (*index, path)).collect()
    }
}

impl Source {
    // Keep pending tests outside tuple and directory wrappers so a
    // recursive call cannot use a test to hide an existing wrapper.
    fn transform(self, apply: impl FnOnce(Self) -> Self) -> Self {
        match self {
            Self::Guarded(tests, inner) => apply(*inner).guarded(tests),
            value => apply(value),
        }
    }
}

pub(super) fn field(index: usize, values: &Sources) -> Sources {
    values
        .iter()
        .filter_map(|value| match value {
            Source::Guarded(tests, inner) => field(index, &Sources::from([*inner.clone()]))
                .into_iter()
                .next()
                .map(|value| value.guarded(tests.iter().cloned())),
            Source::Via(directory) if index == 1 => Some(*directory.clone()),
            Source::Fetched(cell) if index == 1 => {
                Some(Source::Cell(*cell, None, Vec::new(), None))
            }
            Source::Pair(position, source) => (*position == index).then(|| *source.clone()),
            Source::Parameter(arg, keys) if keys.is_empty() => {
                Some(Source::FieldParameter(*arg, index, Vec::new()))
            }
            _ => Some(Source::Unknown),
        })
        .collect()
}

// Keep the selected field distinct from the residual map in a take
// result. One envelope suffices for a pair forwarded through a helper.
// Avoid building infinitely many wrappers across recursive summaries.
pub(super) fn pair(index: usize, values: Sources) -> Sources {
    values
        .into_iter()
        .map(|source| {
            source.transform(|source| match source {
                Source::Pair(..) | Source::Via(_) => Source::Unknown,
                other => Source::Pair(index, Box::new(other)),
            })
        })
        .collect()
}

pub(super) fn lookup(roots: &Sources, keys: &Sources, paths: &Paths) -> Sources {
    roots
        .iter()
        .flat_map(|root| keys.iter().map(move |key| root.project(key.key(), paths)))
        .collect()
}

// Nesting an address as the provider cannot produce a module. In
// particular recursive summaries must not grow an unbounded wrapper.
pub(super) fn via(values: Sources) -> Sources {
    values
        .into_iter()
        .map(|value| {
            value.transform(|value| match value {
                Source::Via(_) | Source::Unknown => Source::Unknown,
                other => Source::Via(Box::new(other)),
            })
        })
        .collect()
}

// Map.pop! returns the original value and a map without that key.
// Looking up the removed key can only select a default. Keep the
// exclusion symbolic when a helper receives the key as an argument.
pub(super) fn without(roots: Sources, keys: &Sources) -> Sources {
    let Some(key) = single_key(keys) else {
        return roots;
    };
    exclude(roots, BTreeSet::from([key]))
}

fn exclude(roots: Sources, removed: BTreeSet<Key>) -> Sources {
    if removed.is_empty() {
        return roots;
    }
    roots
        .into_iter()
        .map(|root| {
            root.transform(|root| match root {
                Source::Member(name, layout, value, side) => {
                    let tests = removed.iter().map(|k| Test(name.clone(), k.clone(), false));
                    Source::Member(name.clone(), layout, value, side).guarded(tests)
                }
                Source::Cell(..)
                | Source::Parameter(..)
                | Source::Collected(..)
                | Source::FieldParameter(..)
                | Source::Entry(..) => Source::Without(Box::new(root), removed.clone()),
                Source::Without(inner, mut old) => {
                    old.extend(removed.iter().cloned());
                    Source::Without(inner, old)
                }
                other => other,
            })
        })
        .collect()
}

// Track origin across a local map write. Only a matching lookup
// exposes the inserted value. A call can supply either key later.
pub(super) fn insert(roots: Sources, keys: &Sources, values: Sources, layout: TypeKey) -> Sources {
    let mut result = without(roots, keys);
    let names: BTreeSet<_> = keys.iter().map(Source::key).collect();
    for name in names {
        for value in &values {
            // A recursive function can rebuild the same container. Each
            // distinct enclosing layout occurs only once on a finite path.
            if !matches!(value, Source::Literal(_) | Source::Unknown)
                && !value.contains_layout(layout)
            {
                result.insert(Source::Member(
                    name.clone(),
                    layout,
                    Box::new(value.clone()),
                    Side::Both,
                ));
            }
        }
    }
    result
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Test(Key, Key, bool);

impl Key {
    fn in_caller(&self, args: &[Sources]) -> Key {
        match self {
            Self::Parameter(i) => single_key(&args[*i]).unwrap_or(Key::Any),
            key => key.clone(),
        }
    }
}

impl Source {
    pub(super) fn on_side(mut self, side: Side) -> Self {
        if let Self::Member(_, _, _, current) = &mut self {
            *current = side;
        }
        self
    }
    fn contains_layout(&self, layout: TypeKey) -> bool {
        match self {
            #[cfg(feature = "independent")]
            Self::Values(item) => item.contains_layout(layout),
            #[cfg(feature = "independent")]
            Self::Batch(shape, item) => layout == *shape || item.contains_layout(layout),
            Self::Member(_, shape, item, _) => layout == *shape || item.contains_layout(layout),
            Self::Via(item)
            | Self::Pair(_, item)
            | Self::Without(item, _)
            | Self::Guarded(_, item) => item.contains_layout(layout),
            _ => false,
        }
    }

    // Keep a finite set of unresolved comparisons. A parameter means a
    // caller can decide the comparison. Any means either result is possible.
    fn guarded(self, tests: impl IntoIterator<Item = Test>) -> Self {
        let (mut pending, value) = match self {
            Self::Guarded(tests, value) => (tests, *value),
            other => (BTreeSet::new(), other),
        };
        for Test(a, b, equal) in tests {
            if matches!(a, Key::Any) || matches!(b, Key::Any) {
                continue;
            }
            if a == b || matches!((&a, &b), (Key::Literal(_), Key::Literal(_))) {
                if (a == b) != equal {
                    return Self::Unknown;
                }
            } else {
                pending.insert(Test(a, b, equal));
            }
        }
        if pending.is_empty() || matches!(value, Self::Unknown) {
            value
        } else {
            Self::Guarded(pending, Box::new(value))
        }
    }
}

impl Source {
    pub(super) fn receivers(&self, paths: &Paths) -> BTreeSet<(usize, Path)> {
        #[cfg(feature = "independent")]
        if !paths.copies.is_empty() {
            return self.copied_receivers(paths);
        }
        self.direct_receivers(paths)
    }
}

// Keep a helper's comparison symbolic until the caller supplies the key.
pub(super) fn compare_keys(
    left: &Source,
    right: &Source,
    equal: &Sources,
    different: &Sources,
) -> Sources {
    let (a, b) = (left.key(), right.key());
    if matches!((&a, &b), (Key::Literal(_), Key::Literal(_))) {
        return if a == b {
            equal.clone()
        } else {
            different.clone()
        };
    }
    let test = |same| Test(a.clone(), b.clone(), same);
    // Keep shared fields unconditional. Branching every unrelated field
    // at every step would double its number of guards on each row.
    equal
        .intersection(different)
        .cloned()
        .chain(
            equal
                .difference(different)
                .cloned()
                .map(|v| v.guarded([test(true)])),
        )
        .chain(
            different
                .difference(equal)
                .cloned()
                .map(|v| v.guarded([test(false)])),
        )
        .collect()
}
