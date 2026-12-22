//! Keep known prefixes as shared links. A series of N prepends must
//! not materialize the N intermediate lists in every subsequent read.
use super::super::sources::{Position, Source, Sources};
use super::Paths;
use crate::shapes::Shapes;
use std::collections::{BTreeMap, BTreeSet};

pub(in super::super) struct Prefix {
    pub(in super::super) items: Vec<Sources>,
    pub(in super::super) rest: Option<(usize, usize)>,
}

pub(in super::super) struct Leading {
    // Alias witnesses are appended after the ordinary rows. Other
    // projections must continue to see the original element layout.
    pub(super) visible: usize,
    reads: BTreeMap<usize, usize>,
    heads: BTreeMap<usize, usize>,
    literals: BTreeMap<usize, Prefix>,
}

impl Paths {
    pub(in super::super) fn add_prefixes(
        &mut self,
        cell: usize,
        reads: BTreeMap<usize, usize>,
        heads: BTreeMap<usize, usize>,
        literals: &BTreeMap<usize, &Prefix>,
        shapes: &Shapes,
    ) {
        let Some(visible) = self.list_len(cell) else {
            return;
        };
        let mut resolved = BTreeMap::new();
        for &id in reads.values().chain(heads.values()) {
            if resolved.contains_key(&id) {
                continue;
            }
            let Some(prefix) = literals.get(&id) else {
                continue;
            };
            let mut items = Vec::with_capacity(prefix.items.len());
            for choices in &prefix.items {
                let mut values = Sources::new();
                for value in choices {
                    let item = if let Source::Stored(ty, origin) = value {
                        let row = self.list_len(cell).expect("nonempty application layout");
                        self.list_row(
                            cell,
                            (None, None),
                            Vec::new(),
                            ty.ty(),
                            origin.as_deref().cloned(),
                            shapes,
                        );
                        Source::Cell(cell, Some(Position::Row(row)), Vec::new(), None)
                    } else {
                        value.clone()
                    };
                    values.insert(item);
                }
                items.push(values);
            }
            resolved.insert(
                id,
                Prefix {
                    items,
                    rest: prefix.rest,
                },
            );
        }
        if !resolved.is_empty() {
            self.leading.insert(
                cell,
                Leading {
                    visible,
                    reads,
                    heads,
                    literals: resolved,
                },
            );
        }
    }

    pub(in super::super) fn leading_item(
        &self,
        cell: usize,
        read: usize,
        mut offset: usize,
    ) -> Option<&Sources> {
        let mut current = (cell, read);
        let mut seen = BTreeSet::new();
        loop {
            let group = self.leading.get(&current.0)?;
            let id = if offset == 0 {
                group.heads.get(&current.1)
            } else {
                None
            }
            .or_else(|| group.reads.get(&current.1))?;
            let prefix = group.literals.get(id)?;
            if let Some(item) = prefix.items.get(offset) {
                return Some(item);
            }
            if !seen.insert(current) {
                return None;
            }
            offset -= prefix.items.len();
            current = prefix.rest?;
        }
    }
}
