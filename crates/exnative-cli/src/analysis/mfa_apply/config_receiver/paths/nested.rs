//! A nested keyword list has its own duplicate positions. Only assign
//! them when the path to the list has a unique parent at every level.
use super::{EnvCell, ExprKind, Paths, TypedExpr, optional::Orders};
use crate::direct::{BootValue, BootWrite};
use std::collections::{BTreeMap, BTreeSet};

fn pairs(expr: &TypedExpr) -> Option<Vec<(&String, &TypedExpr)>> {
    let ExprKind::List { items, tail: None } = &expr.kind else {
        return None;
    };
    items
        .iter()
        .map(|item| {
            let ExprKind::Tuple(fields) = &item.kind else {
                return None;
            };
            let [key, value] = fields.as_slice() else {
                return None;
            };
            let ExprKind::Atom(name) = &key.kind else {
                return None;
            };
            Some((name, value))
        })
        .collect()
}

fn initial<'a>(
    mut value: Option<&'a TypedExpr>,
    path: &[String],
) -> Option<Vec<(&'a String, &'a TypedExpr)>> {
    for name in path {
        let Some(parent) = value else {
            return Some(Vec::new());
        };
        let mut matches = pairs(parent)?.into_iter().filter(|(key, _)| *key == name);
        value = matches.next().map(|(_, v)| v);
        if matches.next().is_some() {
            return None;
        }
    }
    value.map_or_else(|| Some(Vec::new()), pairs)
}

impl Paths {
    pub(super) fn nested_orders(&mut self, cell: usize, entry: &EnvCell, writes: &[&BootWrite]) {
        let mut paths = BTreeSet::new();
        let mut pending = Vec::new();
        if let Some(value) = &entry.initial {
            pending.push((Vec::new(), value));
        }
        while let Some((prefix, value)) = pending.pop() {
            if let Some(fields) = pairs(value) {
                if !prefix.is_empty() {
                    paths.insert(prefix.clone());
                }
                for (key, v) in fields {
                    if matches!(v.kind, ExprKind::List { .. }) {
                        let mut path = prefix.clone();
                        path.push(key.clone());
                        pending.push((path, v));
                    }
                }
            }
        }
        let mut children = BTreeMap::<&[String], Vec<&BootWrite>>::new();
        let mut invalid = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for &write in writes {
            let path = &write.path[2..];
            if path.is_empty() {
                seen.clear();
            }
            if !matches!(write.value, BootValue::Keyword) || !seen.insert(path) {
                invalid.insert(path);
            } else if !path.is_empty() {
                paths.insert(path.to_vec());
                children.entry(path).or_default().push(write);
            }
            if let Some((_, prefix)) = path.split_last() {
                children.entry(prefix).or_default().push(write);
            }
        }
        for path in paths {
            if (0..=path.len()).any(|end| invalid.contains(&path[..end])) {
                continue;
            }
            let Some(fields) = initial(entry.initial.as_ref(), &path) else {
                continue;
            };
            let Some(choices) = fields
                .iter()
                .map(|(_, v)| match &v.kind {
                    ExprKind::Atom(name) => Some(vec![name.clone()]),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let names: Vec<_> = fields.into_iter().map(|(k, _)| k.clone()).collect();
            let calls = children
                .get(path.as_slice())
                .map(Vec::as_slice)
                .unwrap_or_default();
            if let Some(orders) = Orders::build(&names, choices, calls, path.len() + 2) {
                self.nested.entry(cell).or_default().insert(path, orders);
            }
        }
    }
}
