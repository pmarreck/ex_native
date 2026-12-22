//! Project a position relative to the current suffix. A recursive
//! walker may revisit a helper after consuming more of the same list.
//! Once past every known list, further offsets describe the same
//! unknown suffix, so the summary vocabulary stays finite.
use super::{Paths, Position, Side, Source, Sources, iteration::Items};
use crate::analysis::ListEnd;

impl Source {
    pub(in super::super) fn list_projection(
        roots: &Sources,
        end: Option<ListEnd>,
        paths: &Paths,
    ) -> Sources {
        Self::project_item(roots, 0, end, paths)
    }

    pub(in super::super) fn project_item(
        roots: &Sources,
        skip: usize,
        end: Option<ListEnd>,
        paths: &Paths,
    ) -> Sources {
        let mut values = Self::selected_items(roots, skip, end, paths);
        // An untracked element can still supply an atom to a writer.
        if values.is_empty() {
            values.insert(Self::Unknown);
        }
        values
    }

    pub(in super::super) fn selected_items(
        roots: &Sources,
        skip: usize,
        end: Option<ListEnd>,
        paths: &Paths,
    ) -> Sources {
        let mut items = Sources::new();
        for root in roots {
            match root {
                Self::Cell(index, None, path, site) if path.is_empty() => {
                    if let Some(len) = paths.list_len(*index) {
                        for row in 0..len {
                            if paths.selects_row(*index, row, skip, end) {
                                items.insert(Self::Cell(
                                    *index,
                                    Some(Position::Row(row)),
                                    Vec::new(),
                                    *site,
                                ));
                            }
                        }
                    }
                }
                Self::Tail(count, inner) => {
                    let offset = paths.offset(skip, *count);
                    items.extend(Self::selected_items(
                        &Sources::from([*inner.clone()]),
                        offset,
                        end,
                        paths,
                    ));
                }
                Self::Values(side, Some(row), inner) => {
                    if includes(*side, *row, skip, end) {
                        items.insert(*inner.clone());
                    }
                }
                Self::Values(_, None, inner) => {
                    // Defer the ordinal until the caller supplies the
                    // keyword and its list of alternative key orders.
                    items.extend(inner.selected(skip, end, paths));
                }
                Self::Parameter(index, path) => {
                    items.insert(Self::ItemParameter(
                        *index,
                        path.clone(),
                        Items::Values(skip, end),
                        None,
                    ));
                }
                _ => (),
            }
        }
        items
    }

    pub(in super::super) fn tail(roots: Sources, count: usize, paths: &Paths) -> Sources {
        if count == 0 {
            return roots;
        }
        roots
            .into_iter()
            .filter_map(|root| match root {
                Self::Parameter(..)
                | Self::Values(..)
                | Self::Cell(..)
                | Self::Without(.., false) => {
                    Some(Self::Tail(paths.offset(0, count), Box::new(root)))
                }
                Self::Without(inner, removed, true) => {
                    let rest = Self::Without(inner, removed, false);
                    Self::tail(Sources::from([rest]), count - 1, paths).pop_first()
                }
                Self::Guarded(tests, inner) => Self::tail(Sources::from([*inner]), count, paths)
                    .pop_first()
                    .map(|value| value.guarded(tests)),
                Self::Tail(prior, inner) => Some(Self::Tail(paths.offset(prior, count), inner)),
                _ => None,
            })
            .collect()
    }
}

pub(in super::super) fn includes(
    side: Side,
    row: usize,
    skip: usize,
    end: Option<ListEnd>,
) -> bool {
    row >= skip
        && match end {
            None => true,
            Some(ListEnd::First) => row == skip,
            Some(ListEnd::Last) => matches!(side, Side::Last | Side::Both),
        }
}
