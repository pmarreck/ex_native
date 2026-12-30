use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;
use crate::shapes::Shape;
use crate::type_predicate::TypePredicate;
use std::collections::BTreeMap;

pub(crate) struct MapReplacement {
    pub operands: [TypedExpr; 3],
    pub layouts: Vec<Replacement>,
    pub missing: Option<Type>,
    pub bad_map: Option<Type>,
    pub actor_arguments: Option<Type>,
    pub preserve_struct_tag: bool,
    pub origin: ReplacementOrigin,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum ReplacementOrigin {
    MapsUpdate,
    StructField,
    Syntax,
    /// The caller has matched the key, so the replacement cannot miss it and
    /// raises no KeyError of its own.
    Present,
}

pub(crate) enum Replacement {
    BadMap,
    Missing,
    Map(Type),
    Struct {
        fields: Option<StructFields>,
        tag: Option<Type>,
    },
}

pub(crate) struct StructFields {
    pub output: Type,
    pub literal_index: Option<usize>,
}

impl Analyzer<'_> {
    pub(super) fn lower_maps_update(
        &mut self,
        arguments: Vec<TypedExpr>,
        preserve_struct_tag: bool,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Ok(operands): Result<[TypedExpr; 3], _> = arguments.try_into() else {
            unreachable!("resolved maps.update arity");
        };
        let origin = if preserve_struct_tag {
            ReplacementOrigin::StructField
        } else {
            ReplacementOrigin::MapsUpdate
        };
        self.map_replacement(operands, origin)
    }

    pub(super) fn lower_present_replacement(
        &mut self,
        arguments: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Ok(operands): Result<[TypedExpr; 3], _> = arguments.try_into() else {
            unreachable!("resolved present replacement arity");
        };
        self.map_replacement(operands, ReplacementOrigin::Present)
    }

    pub(super) fn strict_map_update(
        &mut self,
        map: TypedExpr,
        key: TypedExpr,
        value: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self
            .shapes
            .alternatives(&map.ty)
            .iter()
            .any(|&member| matches!(self.shapes.get(member), Some(Shape::Struct { .. })))
        {
            self.map_replacement([key, value, map], ReplacementOrigin::Syntax)
        } else {
            self.map_insert(map, key, value, true, true)
        }
    }

    fn map_replacement(
        &mut self,
        operands: [TypedExpr; 3],
        origin: ReplacementOrigin,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let preserve_struct_tag = origin == ReplacementOrigin::StructField;
        let [key, value, map] = &operands;
        let literal_key = self.literal_module(key);
        let has_atom_key = self
            .shapes
            .alternatives(&key.ty)
            .iter()
            .any(|member| member.is_atom());
        let can_match_tag =
            has_atom_key && literal_key.as_deref().is_none_or(|key| key == "__struct__");
        let alternatives = self.shapes.alternatives(&map.ty).to_vec();
        let mut results = Vec::new();
        let mut invalid = Vec::new();
        let mut layouts = Vec::new();
        let mut has_map = false;
        for member in alternatives {
            let layout = match self.shapes.get(member).cloned() {
                Some(Shape::Map(entries, known)) => {
                    has_map = true;
                    if preserve_struct_tag && can_match_tag {
                        results.push(member);
                    }
                    if entries.is_some_and(|(domain, _)| {
                        self.shapes.map_key_layouts_overlap(domain, key.ty)
                    }) {
                        let result = self.replaced_map_layout(
                            vec![entries],
                            known,
                            self.shapes.has_distinct_float_keys(member),
                            key,
                            value.ty,
                        );
                        results.push(result);
                        Replacement::Map(result)
                    } else {
                        Replacement::Missing
                    }
                }
                Some(Shape::Struct {
                    module,
                    fields,
                    declaration_order,
                }) => {
                    has_map = true;
                    if !has_atom_key {
                        Replacement::Missing
                    } else {
                        let updated_fields = self.replaced_struct_fields(
                            &module,
                            &fields,
                            &declaration_order,
                            literal_key.as_deref(),
                            value.ty,
                        );
                        let tag = if can_match_tag {
                            let result = if preserve_struct_tag
                                || self.literal_module(value).as_deref() == Some(module.as_str())
                            {
                                member
                            } else {
                                let values = self
                                    .shapes
                                    .union(fields.iter().map(|(_, ty)| *ty).chain([value.ty]));
                                self.shapes.map(Some((Type::ATOM, values)))
                            };
                            Some(result)
                        } else {
                            None
                        };
                        results.extend(updated_fields.as_ref().map(|fields| fields.output));
                        results.extend(tag);
                        Replacement::Struct {
                            fields: updated_fields,
                            tag,
                        }
                    }
                }
                _ if TypePredicate::Map.result_for(member, &self.shapes) == Some(false) => {
                    invalid.push(member);
                    Replacement::BadMap
                }
                _ => return Err(self.reject("EXN-TYPE", "expected a typed map", &map.span)),
            };
            layouts.push(layout);
        }
        if has_map {
            self.require_map_key(key.ty, "map replacement keys", &key.span)?;
        }
        let missing = (has_map && origin != ReplacementOrigin::Present).then(|| match origin {
            ReplacementOrigin::Syntax => key.ty,
            _ => self.shapes.tuple(vec![key.ty, map.ty]),
        });
        let bad_map = (!invalid.is_empty()).then(|| self.shapes.union(invalid));
        let actor_arguments = (origin != ReplacementOrigin::Syntax
            && self.retains_arguments()
            && operands
                .iter()
                .all(|operand| self.shapes.is_sendable(operand.ty)))
        .then(|| {
            let argument = self.shapes.union(operands.iter().map(|operand| operand.ty));
            self.shapes.list(Some(argument))
        });
        let output = if results.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(results)
        };
        self.record_capability(Capability::DOT_FIELD_ERRORS, "map replacement");
        Ok((
            output,
            ExprKind::MapReplace(Box::new(MapReplacement {
                operands,
                layouts,
                missing,
                bad_map,
                actor_arguments,
                preserve_struct_tag: preserve_struct_tag && can_match_tag,
                origin,
            })),
        ))
    }

    // Empty maps and maps with explicit fields have a complete key set.
    // A computed insertion can introduce a struct tag or overwrite any
    // previous field. Only keep facts that hold for every possible key.
    fn complete_map_fields(&mut self, map: Type) -> Option<BTreeMap<String, Type>> {
        let members = self.shapes.alternatives(&map).to_vec();
        if members
            .iter()
            .all(|&ty| matches!(self.shapes.get(ty), Some(Shape::Map(None, _))))
        {
            return Some(BTreeMap::new());
        }
        self.shared_map_fields(&members, None)
    }

    pub(super) fn inserted_fields_layout(
        &mut self,
        map: Type,
        key: &TypedExpr,
        value: Type,
        storage: Type,
    ) -> Type {
        let Some(atom) = self.literal_module(key) else {
            // An insertion can only replace a field when every possible
            // key is already present. Keep unrelated fields unchanged.
            let Some(names) = self.shapes.exact_atoms(key.ty).cloned() else {
                return storage;
            };
            let Some(mut fields) = self.complete_map_fields(map) else {
                return storage;
            };
            for name in names {
                let Some(previous) = fields.get_mut(&name) else {
                    return storage;
                };
                *previous = self.shapes.union([*previous, value]);
            }
            let Some(Shape::Map(entries, _)) = self.shapes.get(storage) else {
                return storage;
            };
            let result = self.shapes.map_literal(*entries, Some(fields), false);
            return if self.shapes.has_partial_fields(map) {
                self.shapes.with_partial_fields(result)
            } else {
                result
            };
        };
        // Map.put overwrites this key on every input. The presence
        // and previous type of that field can differ across variants.
        let members = self.shapes.alternatives(&map).to_vec();
        let Some(mut fields) = self.shared_map_fields(&members, Some(&atom)) else {
            return if atom != "__struct__" && self.shapes.excludes_struct_tag(map) {
                self.shapes.plain_map(storage)
            } else {
                storage
            };
        };
        let Some(Shape::Map(entries, _)) = self.shapes.get(storage) else {
            return storage;
        };
        fields.insert(atom, value);
        let result = self.shapes.map_literal(*entries, Some(fields), false);
        if self.shapes.has_partial_fields(map) {
            self.shapes.with_partial_fields(result)
        } else {
            result
        }
    }

    // Preserve the right-hand map's replacements even when values share
    // one storage layout. Only a complete set of fields proves that the
    // merged map cannot contain a struct tag.
    pub(super) fn merged_fields_layout(&mut self, left: Type, right: Type, storage: Type) -> Type {
        let Some(Shape::Map(entries, _)) = self.shapes.get(storage) else {
            return storage;
        };
        let entries = *entries;
        let mut fields = BTreeMap::new();
        for map in [left, right] {
            let Some(known) = self.complete_map_fields(map) else {
                return if self.shapes.excludes_struct_tag(left)
                    && self.shapes.excludes_struct_tag(right)
                {
                    self.shapes.plain_map(storage)
                } else {
                    storage
                };
            };
            // A prior removal on the right can leave a matching key
            // absent. In that case Map.merge retains the left value.
            if self.shapes.has_partial_fields(map) {
                for (name, value) in known {
                    fields
                        .entry(name)
                        .and_modify(|old| *old = self.shapes.union([*old, value]))
                        .or_insert(value);
                }
            } else {
                fields.extend(known);
            }
        }
        let result = self.shapes.map_literal(entries, Some(fields), false);
        if self.shapes.has_partial_fields(left) || self.shapes.has_partial_fields(right) {
            self.shapes.with_partial_fields(result)
        } else {
            result
        }
    }

    pub(super) fn exact_map_update_layout(
        &mut self,
        map: Type,
        entries: Vec<Option<(Type, Type)>>,
        key: &TypedExpr,
        value: Type,
    ) -> Type {
        let members = self.shapes.alternatives(&map).to_vec();
        let known = self.shared_map_fields(&members, None);
        let distinct_float_keys = members
            .iter()
            .all(|member| self.shapes.has_distinct_float_keys(*member));
        let result = self.replaced_map_layout(entries, known, distinct_float_keys, key, value);
        if self.shapes.has_partial_fields(map) {
            self.shapes.with_partial_fields(result)
        } else {
            result
        }
    }

    fn shared_map_fields(
        &mut self,
        members: &[Type],
        overwritten: Option<&str>,
    ) -> Option<BTreeMap<String, Type>> {
        let fields = |shapes: &crate::shapes::Shapes, member| {
            let mut result = match shapes.get(member)? {
                Shape::Map(_, Some(fields)) => fields.clone(),
                Shape::Map(None, _) if overwritten.is_some() => BTreeMap::new(),
                _ => return None,
            };
            if let Some(key) = overwritten {
                result.remove(key);
            }
            Some(result)
        };
        let (&first, rest) = members.split_first()?;
        let mut shared = fields(&self.shapes, first)?;
        // A strict update preserves the keys of every successful input. A fold
        // can widen its accumulator to several layouts of that same key set.
        for &member in rest {
            let fields = fields(&self.shapes, member)?;
            if shared.keys().ne(fields.keys()) {
                return None;
            }
            for ((_, previous), (_, next)) in shared.iter_mut().zip(fields) {
                *previous = self.shapes.union([*previous, next]);
            }
        }
        Some(shared)
    }

    fn replaced_map_layout(
        &mut self,
        entries: Vec<Option<(Type, Type)>>,
        known: Option<BTreeMap<String, Type>>,
        distinct_float_keys: bool,
        key: &TypedExpr,
        value: Type,
    ) -> Type {
        let literal = self.literal_module(key);
        let atom_key = self
            .shapes
            .alternatives(&key.ty)
            .iter()
            .any(|member| member.is_atom());
        let known = known.map(|mut fields| {
            if atom_key {
                for (name, field) in &mut fields {
                    match literal.as_deref() {
                        Some(literal) if literal == name => *field = value,
                        Some(_) => (),
                        None => *field = self.shapes.union([*field, value]),
                    }
                }
            }
            fields
        });
        let output = self.map_insert_layout(entries, key.ty, value);
        let Some(Shape::Map(output, _)) = self.shapes.get(output) else {
            unreachable!()
        };
        self.shapes.map_literal(*output, known, distinct_float_keys)
    }

    fn replaced_struct_fields(
        &mut self,
        module: &str,
        fields: &[(String, Type)],
        order: &[usize],
        literal: Option<&str>,
        value: Type,
    ) -> Option<StructFields> {
        let literal_index = match literal {
            Some(name) => Some(fields.iter().position(|(field, _)| field == name)?),
            None if fields.is_empty() => return None,
            None => None,
        };
        let declared: Vec<_> = order.iter().map(|&index| fields[index].0.clone()).collect();
        let updated = fields
            .iter()
            .enumerate()
            .map(|(index, (name, current))| {
                let ty = match literal_index {
                    Some(edited) if edited == index => value,
                    Some(_) => *current,
                    None => self.shapes.union([*current, value]),
                };
                (name.clone(), ty)
            })
            .collect();
        Some(StructFields {
            output: self
                .shapes
                .struct_type(module.to_owned(), updated, &declared),
            literal_index,
        })
    }
}

impl Analyzer<'_> {
    // The shared fold in proplists.to_map/1 widens ordinary atom data.
    // At a particular call, keys can only come from atom entries and
    // the first field of pairs. Other tuples can remove keys. Preserve
    // the caller's key domain without specializing the fold or claiming
    // that any individual property survives.
    pub(super) fn property_map_result(&mut self, list: Type, result: Type) -> Option<Type> {
        let element = self.shapes.list_element(list)??;
        let keys = self
            .shapes
            .alternatives(&element)
            .iter()
            .map(|&item| match self.shapes.get(item) {
                Some(Shape::Tuple(fields)) if fields.len() == 2 => Some(fields[0]),
                _ if item.is_atom() => Some(item),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let key = self.shapes.union(keys);
        let mut members = self.shapes.alternatives(&result).to_vec();
        for member in &mut members {
            match self.shapes.get(*member) {
                Some(Shape::Map(None, _)) => {}
                Some(Shape::Map(Some((old, value)), None)) if self.shapes.same_repr(*old, key) => {
                    *member = self.shapes.map(Some((key, *value)));
                }
                _ => return None,
            }
        }
        let narrowed = self.shapes.union(members);
        self.shapes.same_repr(narrowed, result).then_some(narrowed)
    }
}
