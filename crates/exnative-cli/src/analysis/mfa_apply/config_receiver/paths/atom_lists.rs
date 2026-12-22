//! List endpoints are relative to each possible assignment. A write
//! never appends to the startup list. Keep their row numbers disjoint.
use super::super::sources::Side;
use super::Paths;
use crate::analysis::app_env::WrittenAtom;
use crate::analysis::{ListEnd, Type};
use crate::shapes::Shapes;

pub(super) struct Row {
    side: Side,
    position: Option<usize>,
    atoms: Vec<String>,
    origin: Option<WrittenAtom>,
}

impl Paths {
    pub(in super::super) fn list_row(
        &mut self,
        cell: usize,
        side: Side,
        position: Option<usize>,
        ty: Type,
        origin: Option<WrittenAtom>,
        shapes: &Shapes,
    ) {
        let atoms = shapes
            .exact_atoms(ty)
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        self.written_lists.entry(cell).or_default().push(Row {
            side,
            position,
            atoms,
            origin,
        });
    }

    // The first summary pass needs a witness for cells that have
    // no initial list. Keep the element layout as a fallback when a
    // write cannot be resolved to individual list expressions.
    pub(super) fn list_layout(&mut self, cell: usize, ty: Type, shapes: &Shapes) {
        for &list in shapes.alternatives(&ty) {
            if let Some(Some(element)) = shapes.list_element(list) {
                for &item in shapes.alternatives(&element) {
                    if item.is_atom() {
                        self.list_row(cell, Side::Both, None, item, None, shapes);
                    }
                }
            }
        }
    }

    pub(in super::super) fn replace_rows(&mut self, cell: usize, keep_startup: bool) {
        self.written_lists.remove(&cell);
        // A conditional assignment still has exact positions. Only discard
        // the original rows if no path to a receiver can bypass the write.
        if keep_startup {
            return;
        }
        self.atom_lists.remove(&cell);
        self.replaced.insert((cell, Vec::new()));
    }

    pub(in super::super) fn list_len(&self, cell: usize) -> Option<usize> {
        let len = self.initial_len(cell) + self.written_lists.get(&cell).map_or(0, Vec::len);
        (len > 0).then_some(len)
    }

    fn initial_len(&self, cell: usize) -> usize {
        self.atom_lists.get(&cell).map_or(0, Vec::len)
    }

    fn written_row(&self, cell: usize, row: usize) -> Option<&Row> {
        self.written_lists
            .get(&cell)?
            .get(row.checked_sub(self.initial_len(cell))?)
    }

    pub(super) fn row_atoms(&self, cell: usize, row: usize) -> Option<&[String]> {
        if let Some(value) = self.written_row(cell, row) {
            return Some(&value.atoms);
        }
        self.atom_lists.get(&cell)?.get(row..=row)
    }

    pub(in super::super) fn record_row(
        &self,
        cell: usize,
        row: usize,
        target: &mut super::EnvCell,
    ) {
        if let Some(value) = self.written_row(cell, row) {
            if let Some(origin) = &value.origin {
                target.written_receivers.insert(origin.clone());
            }
        } else if let Some([atom]) = self.row_atoms(cell, row) {
            target.element_receivers.insert((row, None), atom.clone());
        }
    }

    pub(in super::super) fn offset(&self, prior: usize, count: usize) -> usize {
        prior.saturating_add(count).min(self.max_list.max(1))
    }

    pub(in super::super) fn selects_row(
        &self,
        cell: usize,
        row: usize,
        skip: usize,
        end: Option<ListEnd>,
    ) -> bool {
        if let Some(value) = self.written_row(cell, row) {
            // An unresolved list layout can supply any remaining item.
            return value.position.is_none_or(|i| {
                super::super::sources::projection::includes(value.side, i, skip, end)
            });
        }
        row >= skip
            && match end {
                None => true,
                Some(ListEnd::First) => row == skip,
                Some(ListEnd::Last) => row + 1 == self.initial_len(cell),
            }
    }
}
