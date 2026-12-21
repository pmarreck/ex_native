//! Keep parameter keys symbolic until the caller supplies an argument.
//! A shared lookup helper may read both a label and a module from the
//! same options. Only the keys at the dispatching call are receivers.
use super::paths::{Path, Paths};
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Key {
    Literal(String),
    Parameter(usize),
    Any,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Parameter(usize, Vec<Key>),
    Cell(usize, Vec<Key>),
    // A get_all_env entry needs one extra selection before the
    // receiver path begins. Its key can be supplied by a caller.
    Entry(usize, String, Vec<Key>),
    // A fetch result only exposes its setting through the value field
    // of {:ok, value}. Keep this projection symbolic through helpers.
    Fetched(usize),
    // A directory is a receiver only when the address reaches an OTP
    // operation. The registration key never supplies that receiver.
    Via(Box<Source>),
    PayloadParameter(usize, Vec<Key>),
    Literal(String),
    Unknown,
}

pub(super) type Sources = BTreeSet<Source>;

impl Source {
    fn key(&self) -> Key {
        match self {
            Self::Literal(name) => Key::Literal(name.clone()),
            Self::Parameter(index, path) if path.is_empty() => Key::Parameter(*index),
            _ => Key::Any,
        }
    }

    fn project(&self, key: Key, paths: &Paths) -> Self {
        let mut result = self.clone();
        match &mut result {
            Self::Parameter(_, keys)
            | Self::PayloadParameter(_, keys)
            | Self::Cell(_, keys)
            | Self::Entry(_, _, keys) => {
                // One extra step distinguishes the leaf itself from a
                // lookup inside it. Deeper steps cannot reach a new leaf,
                // even when a recursive call keeps projecting its input.
                let envelope = matches!(self, Self::Parameter(..) | Self::Entry(..));
                if keys.len() <= paths.depth() + usize::from(envelope) {
                    keys.push(key);
                }
                result
            }
            _ => Self::Unknown,
        }
    }

    pub(super) fn resolve(&self, args: &[Sources], paths: &Paths) -> Sources {
        if let Self::Via(directory) = self {
            return via(directory.resolve(args, paths));
        }
        let (mut roots, keys) = match self {
            Self::Cell(index, keys) => (Sources::from([Self::Cell(*index, Vec::new())]), keys),
            Self::Entry(index, name, keys) => (
                Sources::from([Self::Entry(*index, name.clone(), Vec::new())]),
                keys,
            ),
            Self::Parameter(index, keys) => (args[*index].clone(), keys),
            Self::PayloadParameter(index, keys) => (payload(&args[*index]), keys),
            _ => return Sources::from([self.clone()]),
        };
        for key in keys {
            roots = match key {
                Key::Parameter(index) => lookup(&roots, &args[*index], paths),
                key => roots
                    .iter()
                    .map(|root| root.project(key.clone(), paths))
                    .collect(),
            };
        }
        roots
    }

    pub(super) fn receivers(&self, paths: &Paths) -> BTreeSet<(usize, Path)> {
        let (index, keys) = match self {
            Self::Via(directory) => return directory.receivers(paths),
            Self::Cell(index, keys) => (index, keys.as_slice()),
            Self::Entry(index, name, keys) => match keys.split_first() {
                Some((Key::Literal(key), rest)) if key == name => (index, rest),
                Some((Key::Any, rest)) => (index, rest),
                _ => return BTreeSet::new(),
            },
            _ => return BTreeSet::new(),
        };
        let mut current = BTreeSet::from([Path::default()]);
        for key in keys {
            let mut next = BTreeSet::new();
            for prefix in current {
                match key {
                    Key::Literal(name) => {
                        next.extend(paths.append(prefix, std::slice::from_ref(name)))
                    }
                    Key::Any => paths.children(*index, prefix, &mut next),
                    // The callee has no concrete receiver until the
                    // caller resolves this parameter.
                    Key::Parameter(_) => return BTreeSet::new(),
                }
            }
            current = next;
        }
        current.into_iter().map(|path| (*index, path)).collect()
    }
}

pub(super) fn lookup(roots: &Sources, keys: &Sources, paths: &Paths) -> Sources {
    roots
        .iter()
        .flat_map(|root| keys.iter().map(move |key| root.project(key.key(), paths)))
        .collect()
}

pub(super) fn payload(values: &Sources) -> Sources {
    values
        .iter()
        .map(|value| match value {
            Source::Via(directory) => *directory.clone(),
            Source::Fetched(cell) => Source::Cell(*cell, Vec::new()),
            Source::Parameter(index, keys) if keys.is_empty() => {
                Source::PayloadParameter(*index, Vec::new())
            }
            _ => Source::Unknown,
        })
        .collect()
}

// Nesting an address as the provider cannot produce a module. In
// particular recursive summaries must not grow an unbounded wrapper.
pub(super) fn via(values: Sources) -> Sources {
    values
        .into_iter()
        .map(|value| match value {
            Source::Via(_) | Source::Unknown => Source::Unknown,
            other => Source::Via(Box::new(other)),
        })
        .collect()
}
