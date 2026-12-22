//! A computed key can select any field, but cannot outrank an earlier
//! literal in Keyword.get or a later one in Map.new. Preserve the source
//! of the corresponding value, including repeated uses of the same atom.
use super::{Demand, ExprKind, Source, TypedExpr};
use crate::analysis::mfa_apply::config_receiver::sources::Sources;
use std::collections::BTreeSet;

#[derive(Clone)]
pub(in super::super) struct List {
    pub(super) single: bool,
    pub(super) saved_map: bool,
    // A map update proves only the key it inserts. The rest of the
    // map can have an open layout.
    pub(super) map_put: Option<MapPut>,
    pub(super) names: Option<BTreeSet<String>>,
    rows: Option<Vec<Row>>,
}

#[derive(Clone)]
pub(super) struct MapPut {
    keys: Option<BTreeSet<String>>,
    inherited: bool,
    numeric: bool,
}

impl MapPut {
    fn can_write(&self, key: &str) -> bool {
        self.keys.as_ref().is_none_or(|keys| keys.contains(key))
    }

    fn always_writes(&self, key: &str) -> bool {
        self.keys
            .as_ref()
            .is_some_and(|keys| keys.len() == 1 && keys.contains(key))
    }
}

#[derive(Clone)]
enum Row {
    Named(String),
    Computed(Source),
}

impl List {
    pub(in super::super) fn new(
        items: &[TypedExpr],
        entries: Option<&[(Sources, Sources)]>,
    ) -> Self {
        let names = items
            .iter()
            .map(|item| {
                if let ExprKind::Tuple(pair) = &item.kind
                    && let [key, _] = pair.as_slice()
                    && let ExprKind::Atom(name) = &key.kind
                {
                    Some(name.clone())
                } else {
                    None
                }
            })
            .collect();
        // A partial list or a parameter still awaiting substitution
        // cannot prove every possible value has been accounted for.
        let rows = entries
            .filter(|rows| rows.len() == items.len())
            .and_then(|entries| {
                let rows: Vec<_> = entries
                    .iter()
                    .map(|(keys, values)| {
                        let Source::Stored(_, origin) = keys.first().filter(|_| keys.len() == 1)?
                        else {
                            return None;
                        };
                        let value @ Source::Stored(..) =
                            values.first().filter(|_| values.len() == 1)?
                        else {
                            return None;
                        };
                        Some(match origin {
                            Some(site) => Row::Named(site.name.clone()),
                            None => Row::Computed(value.clone()),
                        })
                    })
                    .collect::<Option<_>>()?;
                Some(rows)
            });
        Self {
            single: items.len() == 1,
            saved_map: false,
            map_put: None,
            names,
            rows,
        }
    }

    // A literal map with atom keys has a complete key set, too. Its
    // values are checked by the ordinary map write pass.
    pub(in super::super) fn map(entries: &[(TypedExpr, TypedExpr)]) -> Option<Self> {
        let names = entries
            .iter()
            .map(|(key, _)| {
                if let ExprKind::Atom(name) = &key.kind {
                    Some(name.clone())
                } else {
                    None
                }
            })
            .collect::<Option<_>>()?;
        Some(Self {
            single: false,
            saved_map: false,
            map_put: None,
            names: Some(names),
            rows: None,
        })
    }

    pub(super) fn forwards(&self, name: &str) -> bool {
        self.map_put
            .as_ref()
            .is_some_and(|put| put.inherited && !put.can_write(name))
    }
    pub(in super::super) fn map_put(
        keys: Option<BTreeSet<String>>,
        inherited: bool,
        numeric: bool,
    ) -> Self {
        Self {
            single: false,
            saved_map: false,
            map_put: Some(MapPut {
                keys,
                inherited,
                numeric,
            }),
            names: None,
            rows: None,
        }
    }

    pub(in super::super) fn saved_map() -> Self {
        Self {
            single: false,
            saved_map: true,
            map_put: None,
            names: None,
            rows: None,
        }
    }

    pub(super) fn complete(&self) -> bool {
        self.rows.is_some()
    }

    pub(super) fn selects(&self, name: &str, value: &Source, demand: &Demand) -> bool {
        let Some(rows) = &self.rows else { return true };
        let visible = |row: &&Row| !matches!(row, Row::Named(key) if key == name);
        let supplies = |row: &Row| matches!(row, Row::Computed(source) if source == value);
        (demand.first && rows.iter().take_while(visible).any(supplies))
            || (demand.last && rows.iter().rev().take_while(visible).any(supplies))
    }
}

impl super::Usage {
    // A numeric insertion takes the fallback of an atom guard, but
    // still satisfies a plain Map.fetch. Check this specific snapshot.
    pub(in super::super) fn numeric_hit(&self, cell: usize, key: &str, read: usize) -> bool {
        self.reaching.get(&cell).is_some_and(|sites| {
            sites.iter().any(|site| {
                self.demand
                    .get(&(cell, *site))
                    .is_some_and(|d| d.snapshots.contains(&read))
                    && self
                        .lists
                        .get(&(cell, *site))
                        .and_then(|list| list.map_put.as_ref())
                        .is_some_and(|put| put.numeric && put.can_write(key))
            })
        })
    }

    // A literal replacement or deletion can expose a lookup default
    // even if the startup value and all field updates preserved the key.
    pub(in super::super) fn can_remove(&self, cell: usize, key: &str, read: usize) -> bool {
        self.reaching.get(&cell).is_some_and(|sites| {
            sites.iter().any(|site| {
                self.demand
                    .get(&(cell, *site))
                    .is_some_and(|d| d.snapshots.contains(&read) && d.reads(key))
                    && self
                        .lists
                        .get(&(cell, *site))
                        .and_then(|list| list.names.as_ref())
                        .is_some_and(|names| !names.contains(key))
            })
        })
    }

    // When a replacement leaves no receiver row, require positive
    // evidence of omission at every reaching store. An opaque write
    // must still fail verification.
    pub(in super::super) fn always_omits(&self, cell: usize, key: &str) -> bool {
        self.reaching.get(&cell).is_some_and(|sites| {
            !sites.is_empty()
                && sites.iter().all(|site| {
                    self.lists
                        .get(&(cell, *site))
                        .and_then(|list| list.names.as_ref())
                        .is_some_and(|names| !names.contains(key))
                })
        })
    }

    // Replacing a startup field alone does not prove presence. A
    // replacement may omit it, whereas a Map.put establishes the key.
    pub(in super::super) fn always_inserts(&self, cell: usize, key: &str, read: usize) -> bool {
        // A separate snapshot can escape as a whole map and set
        // unknown. Only a startup path to this particular read can
        // expose its default. Require at least one proven store below.
        if self.sees_startup(cell, read) {
            return false;
        }
        let mut seen = false;
        for &site in self.reaching.get(&cell).into_iter().flatten() {
            if self
                .demand
                .get(&(cell, site))
                .is_some_and(|d| d.snapshots.contains(&read))
            {
                seen = true;
                if !self.lists.get(&(cell, site)).is_some_and(|list| {
                    list.map_put
                        .as_ref()
                        .is_some_and(|put| put.always_writes(key))
                        || list.names.as_ref().is_some_and(|names| names.contains(key))
                }) {
                    return false;
                }
            }
        }
        seen
    }

    pub(in super::super) fn sees_startup(&self, cell: usize, read: usize) -> bool {
        self.startup
            .get(&cell)
            .is_some_and(|d| d.snapshots.contains(&read))
    }
}
