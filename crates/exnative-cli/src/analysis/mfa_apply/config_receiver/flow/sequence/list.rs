//! A computed key can select any field, but cannot outrank an earlier
//! literal in Keyword.get or a later one in Map.new. Preserve the source
//! of the corresponding value, including repeated uses of the same atom.
use super::super::super::paths::RowSource;
use super::{Demand, ExprKind, Side, Source, TypedExpr};
use crate::analysis::mfa_apply::config_receiver::sources::Sources;
use std::collections::BTreeSet;

#[derive(Clone)]
pub(in super::super) struct List {
    pub(super) single: bool,
    // A whole map may replace every prior field even when a key
    // is computed. This proves replacement, not key presence.
    pub(super) computed_map: bool,
    // A direct snapshot can restore this setting or replace another.
    pub(super) map_source: Option<usize>,
    // None in projected_non_atoms means that an entire alternative
    // is numeric. Its key set is unknown, but no value can pass is_atom.
    projected_non_atoms: Option<BTreeSet<String>>,
    projected_required: Option<BTreeSet<String>>,
    // A map update proves only the key it inserts. The rest of the
    // map can have an open layout.
    pub(super) map_put: Option<MapPut>,
    pub(super) names: Option<BTreeSet<String>>,
    rows: Option<Vec<Row>>,
    pub(in super::super) bindings: Vec<(u32, Sources)>,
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
    pub(in super::super) fn bound_map(bindings: Vec<(u32, Sources)>) -> Self {
        Self {
            single: false,
            computed_map: true,
            map_source: None,
            projected_non_atoms: Some(BTreeSet::new()),
            projected_required: Some(BTreeSet::new()),
            map_put: None,
            names: None,
            rows: None,
            bindings,
        }
    }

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
            computed_map: false,
            map_source: None,
            projected_non_atoms: Some(BTreeSet::new()),
            projected_required: None,
            map_put: None,
            names,
            rows,
            bindings: Vec::new(),
        }
    }

    // A literal map with atom keys has a complete key set, too. Its
    // values are checked by the ordinary map write pass.
    pub(in super::super) fn map(
        entries: &[(TypedExpr, TypedExpr)],
        values: Option<&[(Sources, Sources)]>,
    ) -> Option<Self> {
        let names = entries
            .iter()
            .map(|(key, _)| {
                if let ExprKind::Atom(name) = &key.kind {
                    Some(name.clone())
                } else {
                    None
                }
            })
            .collect::<Option<_>>();
        let mut required = None;
        if names.is_none() {
            // Each possible atom must be covered by the write pass.
            // A partial summary cannot rule out an older module.
            let rows = values.filter(|rows| rows.len() == entries.len())?;
            if rows.iter().any(|(_, values)| {
                // An observed environment read also carries a complete
                // origin. The copy pass follows its getter and selection.
                values.is_empty()
                    || !values.iter().all(|v| match v {
                        Source::Stored(..) => true,
                        Source::Cell(_, _, path, Some(_)) => {
                            !path.iter().any(|key| key.unresolved())
                        }
                        _ => false,
                    })
            }) {
                return None;
            }
            required = Some(
                entries
                    .iter()
                    .filter_map(|(key, _)| match &key.kind {
                        ExprKind::Atom(name) => Some(name.clone()),
                        _ => None,
                    })
                    .collect(),
            );
        }
        Some(Self {
            single: false,
            computed_map: names.is_none(),
            map_source: None,
            projected_non_atoms: Some(BTreeSet::new()),
            projected_required: required,
            map_put: None,
            names,
            rows: None,
            bindings: Vec::new(),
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
            computed_map: false,
            map_source: None,
            projected_non_atoms: Some(BTreeSet::new()),
            projected_required: None,
            map_put: Some(MapPut {
                keys,
                inherited,
                numeric,
            }),
            names: None,
            rows: None,
            bindings: Vec::new(),
        }
    }

    pub(in super::super) fn saved_map(source: usize) -> Self {
        Self {
            single: false,
            computed_map: false,
            map_source: Some(source),
            projected_non_atoms: Some(BTreeSet::new()),
            projected_required: None,
            map_put: None,
            names: None,
            rows: None,
            bindings: Vec::new(),
        }
    }

    // A map selected from another setting can omit a callback or
    // supply a value that fails an atom guard. Keep possible keys for
    // proving absence, and required keys for proving presence.
    pub(in super::super) fn projection(
        target: usize,
        sources: &Sources,
        ty: crate::analysis::Type,
        shapes: &crate::shapes::Shapes,
    ) -> Option<Self> {
        let Source::Cell(input, None, _, Some(_)) = sources.first()? else {
            return None;
        };
        if *input == target || !sources.iter().all(|source| {
            matches!(source, Source::Cell(i, None, keys, Some(_)) if i == input && !keys.is_empty())
        }) {
            return None;
        }
        let mut result = Self::saved_map(*input);
        let mut keys = BTreeSet::new();
        for &member in shapes.alternatives(&ty) {
            use super::super::super::written_map::Projection;
            let Projection::Fields(layout) = Projection::layout(shapes, member)? else {
                result.projected_non_atoms = None;
                result.projected_required = Some(BTreeSet::new());
                continue;
            };
            keys.extend(layout.keys().cloned());
            if let Some(required) = &mut result.projected_required {
                required.retain(|key| layout.contains_key(key));
            } else {
                result.projected_required = Some(layout.keys().cloned().collect());
            }
            for (name, ty) in layout {
                if let Some(names) = &mut result.projected_non_atoms
                    && shapes.alternatives(ty).iter().any(|t| !t.is_atom())
                {
                    names.insert(name.clone());
                }
            }
        }
        if result.projected_non_atoms.is_some() {
            result.names = Some(keys);
        }
        Some(result)
    }

    fn required(&self) -> Option<&BTreeSet<String>> {
        self.projected_required.as_ref().or(self.names.as_ref())
    }

    pub(super) fn complete(&self) -> bool {
        self.rows.is_some()
    }

    pub(super) fn selects(&self, name: &str, value: &Source, demand: &Demand) -> bool {
        let Some(rows) = &self.rows else { return true };
        let visible = |row: &&Row| !matches!(row, Row::Named(key) if key == name);
        let supplies = |row: &Row| matches!(row, Row::Computed(source) if source == value);
        (demand.first
            && demand.reads_from(name, Side::First)
            && rows.iter().take_while(visible).any(supplies))
            || (demand.last
                && demand.reads_from(name, Side::Last)
                && rows.iter().rev().take_while(visible).any(supplies))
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
                    && self.lists.get(&(cell, *site)).is_some_and(|list| {
                        list.projected_non_atoms
                            .as_ref()
                            .is_none_or(|names| names.contains(key))
                            || list
                                .map_put
                                .as_ref()
                                .is_some_and(|put| put.numeric && put.can_write(key))
                    })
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
                        .and_then(List::required)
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
                        || list.required().is_some_and(|names| names.contains(key))
                }) {
                    return false;
                }
            }
        }
        seen
    }

    pub(in super::super) fn deletion_reaches(&self, cell: usize, read: usize) -> bool {
        self.reaching.get(&cell).is_some_and(|sites| {
            sites.iter().any(|site| {
                self.deletes.contains(site)
                    && self
                        .demand
                        .get(&(cell, *site))
                        .is_some_and(|d| d.snapshots.contains(&read))
            })
        })
    }

    pub(in super::super) fn sees_startup(&self, cell: usize, read: usize) -> bool {
        self.startup
            .get(&cell)
            .is_some_and(|d| d.snapshots.contains(&read))
    }
}
impl super::Usage {
    // A complete empty replacement contributes no rows. Its site still
    // reaches the read, even though there is no element source to trace.
    pub(in super::super) fn empty_write(&self, cell: usize, site: super::Site) -> bool {
        self.lists
            .get(&(cell, site))
            .and_then(|list| list.names.as_ref())
            .is_some_and(BTreeSet::is_empty)
    }

    // The body of a shared writer has a joined demand, while each
    // invocation can supply distinct values to different snapshots.
    pub(in super::super) fn row_store(
        &self,
        cell: usize,
        site: super::super::writes::WriteSite,
    ) -> RowSource {
        let caller = site
            .caller
            .filter(|id| self.calls.contains_key(&(cell, *id)));
        RowSource::Store(caller.unwrap_or(site.store))
    }

    pub(in super::super) fn row_reads(
        &self,
        cell: usize,
    ) -> impl Iterator<Item = (usize, RowSource)> + '_ {
        let initial = self.startup[&cell]
            .snapshots
            .iter()
            .map(|&read| (read, RowSource::Startup));
        let stored = self.reaching[&cell].iter().flat_map(move |site| {
            self.demand[&(cell, *site)]
                .snapshots
                .iter()
                .map(move |&read| (read, RowSource::Store(*site)))
        });
        let invocations = self
            .calls
            .iter()
            .filter(move |((target, _), _)| *target == cell)
            .flat_map(|((_, caller), demand)| {
                demand
                    .snapshots
                    .iter()
                    .map(move |&read| (read, RowSource::Store(*caller)))
            });
        initial.chain(stored).chain(invocations)
    }

    // A getter may execute on both sides of a store. Only reads that
    // cannot observe any assignment have a definite startup order.
    pub(in super::super) fn saved_reads(&self, cell: usize) -> BTreeSet<usize> {
        let mut reads = self.startup[&cell].snapshots.clone();
        for site in &self.reaching[&cell] {
            let Some(demand) = self.demand.get(&(cell, *site)) else {
                return BTreeSet::new();
            };
            reads.retain(|read| !demand.snapshots.contains(read));
        }
        reads
    }
}
