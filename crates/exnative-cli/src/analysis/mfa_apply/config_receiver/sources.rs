//! Keep parameter keys symbolic until the caller supplies an argument.
//! A shared lookup helper may read both a label and a module from the
//! same options. Only the keys at the dispatching call are receivers.
#[cfg(feature = "independent")]
mod batches;
#[cfg(feature = "independent")]
mod copies;
#[cfg(feature = "independent")]
mod iteration;
#[cfg(feature = "independent")]
mod pairs;
#[cfg(feature = "independent")]
pub(super) mod projection;
mod receivers;
mod updates;
use super::paths::{Path, Paths};
use crate::shapes::TypeKey;
use std::collections::BTreeSet;
use updates::exclude;
pub(super) use updates::{insert, without};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Literal(String),
    Parameter(usize),
    Any,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Copy)]
pub(super) enum Position {
    Row(usize),
    // Bitmask of projection depths collected by Map.new / Enum.into.
    Collected(u32),
    RowCollected(usize, u32),
    #[cfg(feature = "independent")]
    Every(usize),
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
    #[cfg(feature = "independent")]
    Spawned(crate::analysis::FunctionId),
    #[cfg(feature = "independent")]
    Server(*const super::TypedExpr),
    #[cfg(feature = "independent")]
    Caller(*const super::TypedExpr, TypeKey),
    #[cfg(feature = "independent")]
    Pending(tuples::Pending, Vec<Selection>),
    Parameter(usize, Vec<Selection>),
    #[cfg(feature = "independent")]
    ItemParameter(usize, Vec<Selection>, iteration::Items, Option<TypeKey>),
    // A literal can lack tracked elements. Its length still matters
    // when control flow joins it with a configured list.
    #[cfg(feature = "independent")]
    ListLength(usize),
    // Keep alternatives intact. Joining two equal-length lists by index
    // alone can pair one branch's key with the other branch's value.
    #[cfg(feature = "independent")]
    LocalPairs(std::sync::Arc<[pairs::LocalRow]>),
    // A list of already selected values, not raw keyword pairs.
    #[cfg(feature = "independent")]
    Values(Option<projection::Ordinal>, Box<Source>),
    #[cfg(feature = "independent")]
    Window(projection::View, Box<Source>),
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
    Entry(usize, String, Vec<Selection>, *const super::TypedExpr),
    // A fetch result only exposes its setting through the value field
    // of {:ok, value}. Keep this projection symbolic through helpers.
    Fetched(usize),
    // A directory is a receiver only when the address reaches an OTP
    // operation. The registration key never supplies that receiver.
    Via(Box<Source>),
    FieldParameter(usize, usize, Vec<Selection>),
    // A closure can match a pair captured earlier. Its field and
    // original read site are available only at the call.
    #[cfg(feature = "independent")]
    FetchDefault(usize, bool, Box<Source>),
    // Both inputs are parameters until a closure is invoked. Keep a
    // fixed-size relation so a recursive call cannot grow the summary.
    #[cfg(feature = "independent")]
    MapFallback {
        map: usize,
        key: String,
        fallback: Box<Source>,
    },
    TupleField(usize, Option<TypeKey>, Box<Source>),
    Member(Selection, TypeKey, Box<Source>, Side),
    Guarded(BTreeSet<Test>, Box<Source>),
    // A put prepends a pair. Deleting a key only removes pairs.
    Without(Box<Source>, BTreeSet<Key>, bool),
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

// Resolve deferred operations at the caller even when they are nested
// inside a tuple, map or list returned by another helper.
pub(super) enum Operation {
    Collect(Option<usize>, TypeKey, Sources),
    #[cfg(feature = "independent")]
    Reply(tuples::Pending),
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Selection {
    pub(super) key: Key,
    removed: BTreeSet<Key>,
}

impl Selection {
    #[cfg(feature = "independent")]
    pub(super) fn named(name: String) -> Self {
        Self {
            key: Key::Literal(name),
            removed: BTreeSet::new(),
        }
    }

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

    fn project(&self, key: Key, paths: &Paths) -> Option<Self> {
        self.project_without(key, BTreeSet::new(), paths)
    }

    fn project_without(&self, key: Key, removed: BTreeSet<Key>, paths: &Paths) -> Option<Self> {
        if key != Key::Any && removed.contains(&key) {
            return None;
        }
        let mut result = self.clone();
        match &mut result {
            #[cfg(feature = "independent")]
            Self::LocalPairs(rows) => {
                Self::local_pairs_omitted(rows, &key, &removed, false).then_some(Self::Unknown)
            }
            #[cfg(feature = "independent")]
            Self::ListLength(0) => None,
            #[cfg(feature = "independent")]
            Self::Member(_, _, _, Side::Last | Side::Each) => None,
            Self::Member(field, _, value, _) => {
                if key != Key::Any && field.removed.contains(&key) {
                    return None;
                }
                value
                    .as_ref()
                    .clone()
                    .try_guarded([Test(field.key.clone(), key, true)])
            }
            Self::Guarded(tests, value) => value
                .project_without(key, removed, paths)?
                .try_guarded(tests.iter().cloned()),
            Self::Without(root, inner, _) => {
                let mut all = removed;
                all.extend(inner.iter().cloned());
                root.project_without(key, all, paths)
            }
            #[cfg(feature = "independent")]
            Self::Pending(_, keys) => {
                if keys.len() <= paths.depth() {
                    keys.push(Selection { key, removed });
                }
                Some(result)
            }
            Self::Parameter(_, keys)
            | Self::Collected(_, _, _, keys)
            | Self::FieldParameter(_, _, keys)
            | Self::Cell(_, _, keys, _)
            | Self::Entry(_, _, keys, _) => {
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
                Some(result)
            }
            _ => Some(Self::Unknown),
        }
    }

    pub(super) fn resolve_with(
        &self,
        args: &[Sources],
        paths: &Paths,
        resolve: &mut impl FnMut(Operation) -> Sources,
    ) -> Sources {
        if let Self::Via(directory) = self {
            return via(directory.resolve_with(args, paths, resolve));
        }
        let (roots, keys) = match self {
            Self::Cell(index, position, keys, site) => (
                Sources::from([Self::Cell(*index, *position, Vec::new(), *site)]),
                keys,
            ),
            Self::Entry(index, name, keys, site) => (
                Sources::from([Self::Entry(*index, name.clone(), Vec::new(), *site)]),
                keys,
            ),
            Self::Parameter(index, keys) => (args[*index].clone(), keys),
            #[cfg(feature = "independent")]
            Self::LocalPairs(rows) => {
                let items = rows
                    .iter()
                    .filter_map(|row| row.resolve(args, paths, resolve))
                    .collect::<Vec<_>>();
                return Sources::from([Self::LocalPairs(items.into())]);
            }
            #[cfg(feature = "independent")]
            Self::Pending(reply, keys) => (resolve(Operation::Reply(reply.clone())), keys),
            #[cfg(feature = "independent")]
            Self::Values(row, items) => {
                return Self::elements(*row, items.resolve_with(args, paths, resolve));
            }
            #[cfg(feature = "independent")]
            Self::Window(skip, inner) => {
                return Self::view(
                    inner.resolve_with(args, paths, resolve),
                    skip.clone(),
                    paths,
                );
            }
            #[cfg(feature = "independent")]
            Self::ItemParameter(index, prefix, selector, fallback) => {
                let input = Self::Parameter(*index, prefix.clone());
                let roots = input.resolve_with(args, paths, resolve);
                let values = Self::items_in_caller(&roots, selector, args, paths);
                return Self::with_fallback(values, *fallback);
            }
            #[cfg(feature = "independent")]
            Self::Batch(layout, item) => {
                return Self::batch(*layout, item.resolve_with(args, paths, resolve));
            }
            #[cfg(feature = "independent")]
            Self::Flattened(index) => return Self::flatten(args[*index].clone()),
            Self::Collected(index, prefix, layout, keys) => {
                // Project the container before folding its entries. Only
                // a bare argument can use the caller's literal list.
                let source = Self::Parameter(*index, prefix.clone());
                let values = source.resolve_with(args, paths, resolve);
                (
                    resolve(Operation::Collect(
                        prefix.is_empty().then_some(*index),
                        *layout,
                        values,
                    )),
                    keys,
                )
            }
            #[cfg(feature = "independent")]
            Self::MapFallback { map, key, fallback } => {
                return Self::map_fallback(
                    &args[*map],
                    key,
                    fallback.resolve_with(args, paths, resolve),
                    paths,
                );
            }
            #[cfg(feature = "independent")]
            Self::FetchDefault(index, guarded, source) => {
                let payload = field(1, &args[*index]);
                return Self::fetch_defaults(&payload, Sources::from([*source.clone()]), *guarded);
            }
            Self::FieldParameter(index, position, keys) => {
                (projected_field(*position, &args[*index], paths), keys)
            }
            Self::Without(root, removed, prepended) => {
                return exclude(
                    root.resolve_with(args, paths, resolve),
                    resolve_removed(removed, args),
                    *prepended,
                );
            }
            Self::Guarded(tests, value) => {
                return value
                    .resolve_with(args, paths, resolve)
                    .into_iter()
                    .filter_map(|item| {
                        item.try_guarded(
                            tests.iter().map(|Test(a, b, eq)| {
                                Test(a.in_caller(args), b.in_caller(args), *eq)
                            }),
                        )
                    })
                    .collect();
            }
            Self::Member(field, layout, value, side) => {
                let keys = match &field.key {
                    Key::Parameter(i) => args[*i].clone(),
                    Key::Literal(name) => Sources::from([Self::Literal(name.clone())]),
                    Key::Any => Sources::from([Self::Unknown]),
                };
                let values = insert(
                    Sources::new(),
                    &keys,
                    value.resolve_with(args, paths, resolve),
                    *layout,
                );
                return exclude(values, resolve_removed(&field.removed, args), false)
                    .into_iter()
                    .map(|v| v.on_side(*side))
                    .collect();
            }
            Self::TupleField(position, layout, source) => {
                return tuple_field(
                    *position,
                    *layout,
                    source.resolve_with(args, paths, resolve),
                );
            }
            _ => return Sources::from([self.clone()]),
        };
        let mut roots = roots;
        for key in keys {
            roots = exclude(roots, resolve_removed(&key.removed, args), false);
            if let Key::Literal(name) = &key.key
                && let Some(index) = super::slot_index(name)
            {
                roots = projected_field(index, &roots, paths);
                continue;
            }
            roots = match &key.key {
                Key::Parameter(index) => lookup(&roots, &args[*index], paths),
                key => roots
                    .iter()
                    .filter_map(|root| root.project(key.clone(), paths))
                    .collect(),
            };
        }
        roots
    }
}

impl Source {
    // Keep pending tests outside tuple and directory wrappers so a
    // recursive call cannot use a test to hide an existing wrapper.
    fn try_transform(self, apply: impl FnOnce(Self) -> Option<Self>) -> Option<Self> {
        match self {
            Self::Guarded(tests, inner) => apply(*inner)?.try_guarded(tests),
            value => apply(value),
        }
    }
}

mod tuples;
#[cfg(feature = "independent")]
pub(super) use tuples::field;
#[cfg(feature = "independent")]
pub(super) use tuples::{Pending, Response};
pub(super) use tuples::{pair, projected_field, tuple_field};

pub(super) fn lookup(roots: &Sources, keys: &Sources, paths: &Paths) -> Sources {
    roots
        .iter()
        .flat_map(|root| {
            keys.iter()
                .filter_map(move |key| root.project(key.key(), paths))
        })
        .collect()
}

// Nesting an address as the provider cannot produce a module. In
// particular recursive summaries must not grow an unbounded wrapper.
pub(super) fn via(values: Sources) -> Sources {
    values
        .into_iter()
        .filter_map(|value| {
            value.try_transform(|value| {
                Some(match value {
                    Source::Via(_) | Source::Unknown => Source::Unknown,
                    other => Source::Via(Box::new(other)),
                })
            })
        })
        .collect()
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
            Self::Values(_, item) | Self::Window(_, item) => item.contains_layout(layout),
            #[cfg(feature = "independent")]
            Self::LocalPairs(rows) => rows
                .iter()
                .flat_map(|row| &row.fields)
                .any(|v| v.contains_layout(layout)),
            #[cfg(feature = "independent")]
            Self::Batch(shape, item) => layout == *shape || item.contains_layout(layout),
            Self::Member(_, shape, item, _) => layout == *shape || item.contains_layout(layout),
            Self::TupleField(_, Some(shape), item) => {
                layout == *shape || item.contains_layout(layout)
            }
            Self::Via(item)
            | Self::TupleField(_, None, item)
            | Self::Without(item, ..)
            | Self::Guarded(_, item) => item.contains_layout(layout),
            _ => false,
        }
    }

    // Keep a finite set of unresolved comparisons. A parameter means a
    // caller can decide the comparison. Any means either result is possible.
    fn try_guarded(self, tests: impl IntoIterator<Item = Test>) -> Option<Self> {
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
                    return None;
                }
            } else {
                if pending.contains(&Test(a.clone(), b.clone(), !equal))
                    || pending.contains(&Test(b.clone(), a.clone(), !equal))
                {
                    return None;
                }
                pending.insert(Test(a, b, equal));
            }
        }
        if pending.is_empty() || matches!(value, Self::Unknown) {
            Some(value)
        } else {
            Some(Self::Guarded(pending, Box::new(value)))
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
                .filter_map(|v| v.try_guarded([test(true)])),
        )
        .chain(
            different
                .difference(equal)
                .cloned()
                .filter_map(|v| v.try_guarded([test(false)])),
        )
        .collect()
}
