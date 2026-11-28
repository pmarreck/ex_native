//! Native lowering of the maps functions that list, remove, take, merge,
//! intersect and build maps: the built-in functions maps:to_list/1, keys/1,
//! values/1, remove/2, take/2, merge/2 and from_keys/2, which ExNative's own
//! Map calls, and maps:intersect/2, written in Erlang, to which Elixir's
//! compiler inlines Map.intersect/2. Each
//! accepts a map of any layout or a union of layouts, as maps:put/3 does; a
//! value that may not be a map is rejected at compile time. Emission is in
//! emit/maps.rs.

use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapPart {
    Entries,
    Keys,
    Values,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MapsOperation {
    List(MapPart),
    Remove,
    Take,
    Merge,
    Intersect,
    FromKeys,
}

impl MapsOperation {
    pub(super) fn resolve(name: &str, arity: usize) -> Option<Self> {
        Some(match (name, arity) {
            ("to_list", 1) => Self::List(MapPart::Entries),
            ("keys", 1) => Self::List(MapPart::Keys),
            ("values", 1) => Self::List(MapPart::Values),
            ("remove", 2) => Self::Remove,
            ("take", 2) => Self::Take,
            ("merge", 2) => Self::Merge,
            ("intersect", 2) => Self::Intersect,
            ("from_keys", 2) => Self::FromKeys,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::List(MapPart::Entries) => "maps.to_list/1",
            Self::List(MapPart::Keys) => "maps.keys/1",
            Self::List(MapPart::Values) => "maps.values/1",
            Self::Remove => "maps.remove/2",
            Self::Take => "maps.take/2",
            Self::Merge => "maps.merge/2",
            Self::Intersect => "maps.intersect/2",
            Self::FromKeys => "maps.from_keys/2",
        }
    }
}

impl Analyzer<'_> {
    /// `operands` are the built-in function's arguments in order. For a
    /// listed part, `tuples` holds each layout's entry tuple type, in the
    /// order of the map's alternatives.
    pub(super) fn lower_maps(
        &mut self,
        operation: MapsOperation,
        operands: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let layouts = |this: &Self, operand: &TypedExpr| {
            this.map_layouts(operand.ty).ok_or_else(|| {
                this.reject(
                    "EXN-TYPE",
                    format!("{} requires a typed map", operation.name()),
                    &operand.span,
                )
            })
        };
        let mut tuples = Vec::new();
        let mut domain = None;
        let ty = match operation {
            MapsOperation::List(part) => {
                let entries = layouts(self, &operands[0])?;
                let mut elements = Vec::new();
                for entry in entries {
                    let item = entry.map(|(key, value)| match part {
                        MapPart::Entries => self.shapes.tuple(vec![key, value]),
                        MapPart::Keys => key,
                        MapPart::Values => value,
                    });
                    elements.extend(item);
                    tuples.push(item);
                }
                let element = (!elements.is_empty()).then(|| self.shapes.union(elements));
                self.shapes.list(element)
            }
            MapsOperation::Remove | MapsOperation::Take => {
                let (key, map) = (&operands[0], &operands[1]);
                self.require_map_key(key.ty, "map lookup keys", &key.span)?;
                let entries = layouts(self, map)?;
                if operation == MapsOperation::Remove {
                    map.ty
                } else {
                    let values: Vec<_> = entries
                        .iter()
                        .flatten()
                        .filter(|(domain, _)| self.shapes.overlaps(*domain, key.ty))
                        .map(|(_, value)| *value)
                        .collect();
                    if values.is_empty() {
                        Type::Atom
                    } else {
                        let value = self.shapes.union(values);
                        let found = self.shapes.tuple(vec![value, map.ty]);
                        self.shapes.union([found, Type::Atom])
                    }
                }
            }
            MapsOperation::Merge => {
                let first = layouts(self, &operands[0])?;
                let second = layouts(self, &operands[1])?;
                let (keys, values): (Vec<_>, Vec<_>) = second.into_iter().flatten().unzip();
                if keys.is_empty() {
                    operands[0].ty
                } else {
                    let key = self.shapes.union(keys);
                    let value = self.shapes.union(values);
                    self.map_insert_layout(first, key, value)
                }
            }
            // The intersection is a subset of the second map's entries, in
            // its layout.
            MapsOperation::Intersect => {
                layouts(self, &operands[0])?;
                layouts(self, &operands[1])?;
                operands[1].ty
            }
            MapsOperation::FromKeys => {
                let keys = &operands[0];
                let Some((list_domain, element)) = self.list_domain(keys.ty) else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "maps.from_keys/2 requires a typed proper list of keys",
                        &keys.span,
                    ));
                };
                domain = Some(list_domain);
                match element {
                    Some(key) => {
                        self.require_map_key(key, "map keys", &keys.span)?;
                        self.shapes.map(Some((key, operands[1].ty)))
                    }
                    None => self.shapes.map(None),
                }
            }
        };
        self.record_capability("typed-map", operation.name());
        Ok((
            ty,
            ExprKind::Maps {
                operation,
                operands,
                tuples,
                domain,
            },
        ))
    }
}
