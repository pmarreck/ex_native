// A parameter or comprehension can hide the expressions constructing the
// specification. In that case the list element type describes all possible
// clauses. Retain the syntactic path when available, e.g. for literal indices.
use super::{Shape, Shapes, Type, ets_decodable, ets_variable};

fn tuple<const N: usize>(shapes: &Shapes, ty: Type) -> Option<[Type; N]> {
    let Shape::Tuple(fields) = shapes.get(ty)? else {
        return None;
    };
    fields.as_slice().try_into().ok()
}

pub(in crate::analysis) fn clauses(shapes: &Shapes, spec: Type) -> Option<Vec<([Type; 3], Type)>> {
    let mut clauses = Vec::new();
    for &list in shapes.alternatives(&spec) {
        let Some(element) = shapes.list_element(list)? else {
            continue;
        };
        for &clause in shapes.alternatives(&element) {
            // Malformed clauses raise during regrouping, before ETS returns any rows.
            let Some([head, _, body]) = tuple(shapes, clause) else {
                continue;
            };
            for &head in shapes.alternatives(&head) {
                let Some(pattern) = tuple(shapes, head) else {
                    continue;
                };
                for &body in shapes.alternatives(&body) {
                    let result = shapes.list_element(body)??;
                    clauses.push((pattern, result));
                }
            }
        }
    }
    Some(clauses)
}

// Compare indices with the runtime parser. OTP accumulates in 32 bits,
// so different spellings can identify the same binding. An unknown atom
// in the head can bind any index, but still only to its own field.
#[derive(Default)]
pub(super) struct Bindings {
    known: std::collections::BTreeMap<u32, Vec<Type>>,
    unknown: Vec<Type>,
}

impl Bindings {
    pub(super) fn bind(&mut self, index: u32, value: Type) {
        self.known.entry(index).or_default().push(value);
    }

    pub(super) fn fields(&self, index: u32) -> impl Iterator<Item = Type> + '_ {
        self.known
            .get(&index)
            .into_iter()
            .flatten()
            .chain(&self.unknown)
            .copied()
    }

    fn all(&self) -> impl Iterator<Item = Type> + '_ {
        self.known.values().flatten().chain(&self.unknown).copied()
    }

    pub(super) fn list(&self, shapes: &mut Shapes) -> Type {
        let mut fields = self.all().peekable();
        let element = fields.peek().is_some().then(|| shapes.union(fields));
        shapes.list(element)
    }

    pub(super) fn record(&mut self, shapes: &Shapes, pattern: Type, value: Type) -> Option<()> {
        for &part in shapes.alternatives(&pattern) {
            if part.is_atom() {
                if let Some(names) = shapes.exact_atoms(part) {
                    for index in names
                        .iter()
                        .filter_map(|name| ets_variable(name.as_bytes()))
                    {
                        self.bind(index, value);
                    }
                } else {
                    self.unknown.push(value);
                }
            } else if let Some(Shape::Tuple(patterns)) = shapes.get(part) {
                for &member in shapes.alternatives(&value) {
                    if let Some(Shape::Tuple(fields)) = shapes.get(member)
                        && fields.len() == patterns.len()
                    {
                        for (&pattern, &field) in patterns.iter().zip(fields) {
                            self.record(shapes, pattern, field)?;
                        }
                    }
                }
            } else if let Some(pattern) = shapes.list_element(part) {
                if let Some(item) = pattern {
                    for &member in shapes.alternatives(&value) {
                        if let Some(Some(field)) = shapes.list_element(member) {
                            self.record(shapes, item, field)?;
                        }
                    }
                }
            } else if let Some(Shape::Map(pattern, _)) = shapes.get(part) {
                // Map keys in a match head are literals. Only values bind.
                if let Some((_, item)) = pattern {
                    for &member in shapes.alternatives(&value) {
                        if let Some(Shape::Map(Some((_, field)), _)) = shapes.get(member) {
                            if shapes.recursive_map_body(member).is_some() {
                                return None;
                            }
                            self.record(shapes, *item, *field)?;
                        }
                    }
                }
            } else if !scalar(shapes, part) {
                return None;
            }
        }
        Some(())
    }

    fn atom(&self, shapes: &mut Shapes, ty: Type, row: Type, results: &mut Vec<Type>) {
        if shapes.can_be_atom(ty, "$_") {
            results.push(row);
        }
        if shapes.can_be_atom(ty, "$$") {
            results.push(self.list(shapes));
        }
        if let Some(names) = shapes.exact_atoms(ty).cloned() {
            for name in &names {
                if let Some(index) = ets_variable(name.as_bytes()) {
                    results.extend(self.fields(index));
                } else if !matches!(name.as_str(), "$$" | "$_") {
                    results.push(shapes.atom(name));
                }
            }
        } else {
            results.extend(self.all());
            results.push(ty);
        }
    }

    pub(super) fn result(&self, shapes: &mut Shapes, body: Type, row: Type) -> Option<Type> {
        let mut results = Vec::new();
        for ty in shapes.alternatives(&body).to_vec() {
            if ty.is_atom() {
                self.atom(shapes, ty, row, &mut results);
            } else if scalar(shapes, ty) {
                results.push(ty);
            } else if let Some([operator, value]) = tuple(shapes, ty)
                && (shapes.singleton_atom(operator) == Some("const")
                    || shapes.tuple_tags_covered(body, ty, &["const"]))
            {
                results.push(value);
            } else if let Some([inner]) = tuple(shapes, ty) {
                for tuple_ty in shapes.alternatives(&inner).to_vec() {
                    let Shape::Tuple(fields) = shapes.get(tuple_ty)? else {
                        return None;
                    };
                    let fields = fields
                        .clone()
                        .into_iter()
                        .map(|part| self.result(shapes, part, row))
                        .collect::<Option<_>>()?;
                    results.push(shapes.tuple(fields));
                }
            } else if let Some(element) = shapes.list_element(ty) {
                let item = match element {
                    Some(item) => Some(self.result(shapes, item, row)?),
                    None => None,
                };
                results.push(shapes.list(item));
            } else if let Some(Shape::Map(entries, _)) = shapes.get(ty) {
                if shapes.recursive_map_body(ty).is_some() {
                    return None;
                }
                let entries = match *entries {
                    Some((key, value)) => {
                        let key = self.result(shapes, key, row)?;
                        if !shapes.is_map_key(key) {
                            return None;
                        }
                        Some((key, self.result(shapes, value, row)?))
                    }
                    None => None,
                };
                results.push(shapes.map(entries));
            } else if let Some(Shape::Tuple(fields)) = shapes.get(ty) {
                let [operator, .., last] = fields.as_slice() else {
                    return None;
                };
                let last = *last;
                let projection = super::Projection::infer(shapes, body, ty, *operator)?;
                results.push(
                    projection.result(shapes, last, |shapes| self.result(shapes, last, row))?,
                );
            } else {
                return None;
            }
        }
        (!results.is_empty()).then(|| shapes.union(results))
    }
}

fn scalar(shapes: &Shapes, ty: Type) -> bool {
    matches!(ty, Type::Integer | Type::Float | Type::Binary)
        || matches!(
            shapes.get(ty),
            Some(Shape::ActorPid | Shape::ActorReference)
        )
}

pub(in crate::analysis) fn projection(shapes: &mut Shapes, spec: Type, row: Type) -> Option<Type> {
    let mut results = Vec::new();
    for (pattern, body) in clauses(shapes, spec)? {
        let mut bindings = Bindings::default();
        for &member in shapes.alternatives(&row) {
            let [key, pair] = tuple(shapes, member)?;
            let [owner, value] = tuple(shapes, pair)?;
            for (pattern, field) in pattern.into_iter().zip([key, owner, value]) {
                bindings.record(shapes, pattern, field)?;
            }
        }
        results.push(bindings.result(shapes, body, row)?);
    }
    if results.is_empty() {
        return None;
    }
    let ty = shapes.union(results);
    ets_decodable(shapes, ty).then_some(ty)
}

impl super::Analyzer<'_> {
    // Specialize only on the output decoder. Equivalent projections can
    // share a function even when guards, row keys and literal values differ.
    // Runtime arguments still use the normal widened representation.
    pub(in crate::analysis) fn registry_parameters(
        &mut self,
        function: &crate::wire::Function,
        inputs: &[super::TypedExpr],
    ) -> std::collections::BTreeMap<u32, Option<crate::analysis::TypeKey>> {
        let mut outputs = std::collections::BTreeMap::new();
        let Some(crate::wire::Implementation::Direct { params, .. }) = &function.implementation
        else {
            return outputs;
        };
        for &index in &function.literal_params {
            let (Some(&version), Some(spec)) = (params.get(index), inputs.get(index)) else {
                continue;
            };
            if self.shapes.list_element(spec.ty).is_some() && self.registry_spec_visible(spec) {
                let ty = self.registry_projection(spec, super::ProjectionSource::RegistryTriples);
                outputs.insert(version, ty.map(Type::canonical_key));
            }
        }
        outputs
    }
}

// Keep the tag through a helper that inserts one expression in a body.
// A choice of operations can share one decoder for all their results.
// Preserve the literal operand type when const is one possible choice.
pub(in crate::analysis) fn match_expression(shapes: &Shapes, ty: Type) -> bool {
    let Some(Shape::Tuple(fields)) = shapes.get(ty) else {
        return false;
    };
    let [operator, .., _] = fields.as_slice() else {
        return false;
    };
    (fields.len() == 2 && shapes.singleton_atom(*operator) == Some("const"))
        || super::Projection::infer(shapes, ty, ty, *operator).is_some()
}
