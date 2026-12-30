//! Native lowering of the maps functions that list, remove, take, merge,
//! intersect and build maps: the built-in functions maps:to_list/1, keys/1,
//! values/1, remove/2, take/2, merge/2 and from_keys/2, which ExNative's own
//! Map calls, and maps:intersect/2, written in Erlang, to which Elixir's
//! compiler inlines Map.intersect/2. Each
//! accepts a map of any layout or a union of layouts, as maps:put/3 does; a
//! value that may not be a map is rejected at compile time. Emission is in
//! emit/maps.rs.

use super::{
    Adapter, Analyzer, CaseClause, ExprKind, FunctionId, MatchFailure, Projection, Type, TypedExpr,
};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;
use crate::type_predicate::TypePredicate;
use crate::wire::Expr;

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
    RemoveStructTag,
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
            Self::Remove | Self::RemoveStructTag => "maps.remove/2",
            Self::Take => "maps.take/2",
            Self::Merge => "maps.merge/2",
            Self::Intersect => "maps.intersect/2",
            Self::FromKeys => "maps.from_keys/2",
        }
    }
}

impl Analyzer<'_> {
    // Select the layouts the lookup can actually return. A required
    // lookup raises when no key matches. Optional lookups add the
    // fallback separately, including when a known field was removed.
    pub(super) fn computed_map_field(&mut self, map: Type, key: Type) -> Option<(Type, bool)> {
        let names = self.shapes.exact_atoms(key)?;
        let Shape::Map(_, Some(fields)) = self.shapes.get(map)? else {
            return None;
        };
        let selected: Vec<_> = names
            .iter()
            .filter_map(|name| fields.get(name).copied())
            .collect();
        let all_present = selected.len() == names.len();
        (!selected.is_empty()).then(|| (self.shapes.union(selected), all_present))
    }

    pub(super) fn lower_maps_get_required(
        &mut self,
        adapter: Adapter,
        key: TypedExpr,
        map: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut has_map = false;
        let mut values = Vec::new();
        let mut invalid = Vec::new();
        let mut layouts = Vec::new();
        let members = self.shapes.alternatives(&map.ty).to_vec();
        for member in members {
            match self.shapes.get(member) {
                Some(Shape::Map(..) | Shape::Struct { .. }) => {
                    has_map = true;
                }
                _ if TypePredicate::Map.result_for(member, &self.shapes) == Some(false) => {
                    invalid.push(member);
                }
                _ => return Err(self.reject("EXN-TYPE", "expected a typed map", &map.span)),
            }
            let mut access = self.map_field_access(member, &key);
            // A required lookup raises on a missing key. When the key is
            // one of several known atoms only the corresponding fields
            // can contribute to its result. Keep the full storage type
            // for the actual map lookup and its exception arguments.
            if !matches!(key.kind, ExprKind::Atom(_))
                && let Some(super::MapFieldAccess::Map { field, .. }) = &mut access
                && let Some((selected, _)) = self.computed_map_field(member, key.ty)
            {
                *field = selected;
            }
            if let Some(access) = &access {
                access.result_fields(&mut values);
            }
            layouts.push(access);
        }
        if has_map {
            self.require_map_key(key.ty, "map lookup keys", &key.span)?;
        }
        self.record_capability(Capability::DOT_FIELD_ERRORS, adapter.name());
        let missing = has_map.then(|| self.shapes.tuple(vec![key.ty, map.ty]));
        let bad_map = (!invalid.is_empty()).then(|| self.shapes.union(invalid));
        let actor_arguments = (self.retains_arguments()
            && self.shapes.is_sendable(key.ty)
            && self.shapes.is_sendable(map.ty))
        .then(|| {
            let argument = self.shapes.union([key.ty, map.ty]);
            self.shapes.list(Some(argument))
        });
        let result = if values.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(values)
        };
        Ok((
            result,
            ExprKind::MapGetRequired {
                map: Box::new(map),
                key: Box::new(key),
                key_first: !matches!(adapter, Adapter::MapFetchRequired),
                layouts,
                missing,
                bad_map,
                actor_arguments,
            },
        ))
    }

    pub(super) fn lower_maps_get_default(
        &mut self,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.map_layouts(arguments[1].ty).is_none() {
            return self.lower_call(
                FunctionId::new("maps", "get_default", 3),
                None,
                arguments,
                span,
            );
        }
        let operand = |subject: usize| {
            let entry = &arguments[subject];
            TypedExpr {
                id: format!("{}.lookup", entry.id),
                span: entry.span.clone(),
                ty: entry.ty,
                kind: ExprKind::CaseValue {
                    subject,
                    steps: Vec::new(),
                },
            }
        };
        // Evaluate the Erlang arguments before arranging them for the shared lookup.
        let (ty, kind) = self.lower_adapter(
            Adapter::MapGetDefault,
            vec![operand(1), operand(0), operand(2)],
            span,
        )?;
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body: TypedExpr {
                id: "maps.get.default".into(),
                span: span.clone(),
                ty,
                kind,
            },
        };
        Ok(self.case_expression(arguments, vec![clause], true, MatchFailure::Unreachable))
    }

    pub(super) fn lower_map_update_batch(
        &mut self,
        expression: &Expr,
        subjects: Vec<TypedExpr>,
        order: &[usize],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let count = (subjects.len() - 1) / 2;
        let mut seen = vec![false; count];
        if order.len() != count
            || order.iter().any(|&index| {
                seen.get_mut(index)
                    .is_none_or(|seen| std::mem::replace(seen, true))
            })
        {
            return Err(self.reject("EXN-INTERNAL", "invalid map update order", &expression.span));
        }

        // A case with no pattern evaluates its subjects once in source order.
        // Its body performs the exact updates using the captured operands.
        let operand = |subject| {
            let entry: &TypedExpr = &subjects[subject];
            TypedExpr {
                id: format!("{}.operand.{subject}", expression.id),
                span: entry.span.clone(),
                ty: entry.ty,
                kind: ExprKind::CaseValue {
                    subject,
                    steps: Vec::new(),
                },
            }
        };
        let mut body = operand(0);
        for &index in order {
            let key_index = 2 * index + 1;
            let key = if let Some(atom) = self.literal_module(&subjects[key_index]) {
                TypedExpr {
                    kind: ExprKind::Atom(atom),
                    ..operand(key_index)
                }
            } else {
                operand(key_index)
            };
            let (ty, kind) = self.strict_map_update(body, key, operand(2 * index + 2))?;
            body = TypedExpr {
                id: format!("{}.update.{index}", expression.id),
                span: expression.span.clone(),
                ty,
                kind,
            };
        }
        self.record_capability(Capability::TYPED_MAP, "map update");
        self.record_capability(Capability::MAP_UPDATE, "map update");
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };
        Ok(self.case_expression(subjects, vec![clause], true, MatchFailure::Unreachable))
    }

    /// `operands` are the built-in function's arguments in order. For a
    /// listed part, `tuples` holds each layout's entry tuple type, in the
    /// order of the map's alternatives.
    pub(super) fn lower_maps(
        &mut self,
        operation: MapsOperation,
        operands: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let removed = if operation == MapsOperation::Remove {
            self.literal_module(&operands[0])
        } else {
            None
        };
        if let Some(field) = removed.as_deref()
            && field != "__struct__"
            && let Some(Shape::Struct { .. }) = self.shapes.get(operands[1].ty)
        {
            return Ok(self.remove_struct_field(operands, field));
        }
        if operation == MapsOperation::List(MapPart::Entries)
            && self.map_layouts(operands[0].ty).is_none()
            && self
                .shapes
                .alternatives(&operands[0].ty)
                .iter()
                .all(|&member| {
                    !matches!(
                        self.shapes.get(member),
                        Some(crate::shapes::Shape::Struct { .. })
                    )
                })
        {
            let span = operands[0].span.clone();
            let iterator_list = super::FunctionId::new("maps", "list_from_input", 1);
            return self.lower_call(iterator_list, None, operands, &span);
        }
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
        let struct_fields = if removed.as_deref() == Some("__struct__") {
            self.shapes
                .alternatives(&operands[1].ty)
                .iter()
                .map(|&member| match self.shapes.get(member) {
                    Some(crate::shapes::Shape::Struct { fields, .. }) => Some(fields.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
        } else {
            None
        };
        let operation = if struct_fields.is_some() {
            MapsOperation::RemoveStructTag
        } else {
            operation
        };
        let ty = match operation {
            MapsOperation::List(part) => {
                let mut elements = Vec::new();
                let members = self.shapes.alternatives(&operands[0].ty).to_vec();
                for member in members {
                    let entry = match self.shapes.get(member) {
                        Some(Shape::Map(entries, _)) => *entries,
                        Some(Shape::Struct { fields, .. }) => {
                            let mut values: Vec<_> = fields.iter().map(|(_, ty)| *ty).collect();
                            values.push(Type::ATOM);
                            let value = self.shapes.union(values);
                            Some((Type::ATOM, value))
                        }
                        _ => {
                            return Err(self.reject(
                                "EXN-TYPE",
                                format!("{} requires a typed map", operation.name()),
                                &operands[0].span,
                            ));
                        }
                    };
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
                let remaining = self.shapes.with_partial_fields(map.ty);
                if operation == MapsOperation::Remove {
                    remaining
                } else {
                    let values: Vec<_> = entries
                        .iter()
                        .flatten()
                        .filter(|(domain, _)| self.shapes.map_key_layouts_overlap(*domain, key.ty))
                        .map(|(_, value)| *value)
                        .collect();
                    if values.is_empty() {
                        Type::ATOM
                    } else {
                        let value = self.shapes.union(values);
                        let found = self.shapes.tuple(vec![value, remaining]);
                        self.shapes.union([found, Type::ATOM])
                    }
                }
            }
            MapsOperation::RemoveStructTag => {
                let layouts = struct_fields.expect("validated struct layouts");
                let values: Vec<_> = layouts.iter().flatten().map(|&(_, ty)| ty).collect();
                let entries = (!values.is_empty()).then(|| (Type::ATOM, self.shapes.union(values)));
                let known = if let [fields] = layouts.as_slice() {
                    Some(fields.iter().cloned().collect())
                } else {
                    None
                };
                self.shapes.map_literal(entries, known, false)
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
                    let storage = self.map_insert_layout(first, key, value);
                    self.merged_fields_layout(operands[0].ty, operands[1].ty, storage)
                }
            }
            // The intersection is a subset of the second map's entries, in
            // its layout.
            MapsOperation::Intersect => {
                layouts(self, &operands[0])?;
                layouts(self, &operands[1])?;
                // The first operand can exclude any key, including one
                // that was guaranteed to occur in the second operand.
                self.shapes.with_partial_fields(operands[1].ty)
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
        self.record_capability(Capability::TYPED_MAP, operation.name());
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

    fn remove_struct_field(&mut self, operands: Vec<TypedExpr>, removed: &str) -> (Type, ExprKind) {
        let map = &operands[1];
        let Some(Shape::Struct {
            module,
            fields,
            declaration_order,
        }) = self.shapes.get(map.ty)
        else {
            unreachable!("literal struct field removal requires a struct");
        };
        let source = || TypedExpr {
            id: format!("{}.remove-struct-field", map.id),
            span: map.span.clone(),
            ty: map.ty,
            kind: ExprKind::CaseValue {
                subject: 1,
                steps: Vec::new(),
            },
        };
        let body = if fields.iter().any(|(name, _)| name == removed) {
            let declared: Vec<_> = declaration_order
                .iter()
                .map(|&index| &fields[index].0)
                .filter(|name| name.as_str() != removed)
                .cloned()
                .collect();
            let kept: Vec<_> = fields
                .iter()
                .filter(|(name, _)| name != removed)
                .cloned()
                .collect();
            let values = kept
                .iter()
                .enumerate()
                .map(|(index, (name, ty))| {
                    let value = TypedExpr {
                        id: format!("{}.remove-struct-field.{index}", map.id),
                        span: map.span.clone(),
                        ty: *ty,
                        kind: ExprKind::Project {
                            value: Box::new(source()),
                            projection: Projection::StructField(name.clone()),
                        },
                    };
                    (index, value)
                })
                .collect();
            let ty = self.shapes.struct_type(module.clone(), kept, &declared);
            TypedExpr {
                ty,
                kind: ExprKind::Struct(values),
                ..source()
            }
        } else {
            source()
        };
        let clause = CaseClause {
            checks: Vec::new(),
            bindings: Vec::new(),
            guards: Vec::new(),
            body,
        };
        self.case_expression(operands, vec![clause], true, MatchFailure::Unreachable)
    }
}
