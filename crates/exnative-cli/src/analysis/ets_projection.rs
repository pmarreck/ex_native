use super::{Analyzer, ExprKind, FunctionId, LoweredFunction, Shape, Type, TypedExpr};
use crate::shapes::Shapes;
use std::collections::{BTreeMap, BTreeSet};

include!("../runtime/ets_variable.rs");

#[derive(Clone, Copy)]
pub(super) enum ProjectionSource {
    Ets,
    RegistryGrouped,
    RegistryTriples,
}

impl Analyzer<'_> {
    pub(super) fn ets_projection_type(&mut self, spec: &TypedExpr) -> Option<Type> {
        self.ets_projection_for(spec, self.ets_row?, ProjectionSource::Ets)
    }

    pub(super) fn ets_projection_for(
        &mut self,
        spec: &TypedExpr,
        row: Type,
        source: ProjectionSource,
    ) -> Option<Type> {
        let mut specifications = Vec::new();
        let spec = match source {
            ProjectionSource::RegistryTriples => {
                match Self::registry_source(spec, self.stack.last(), &self.lowered) {
                    SpecSource::Expression(spec) => spec,
                    SpecSource::Inline(projection) => return projection,
                }
            }
            ProjectionSource::Ets | ProjectionSource::RegistryGrouped => spec,
        };
        collect_specs(
            spec,
            &self.lowered,
            &mut BTreeSet::new(),
            &mut specifications,
        )?;
        let mut inferred = Vec::new();
        let mut projects = false;
        for clause in specifications.into_iter().flatten() {
            let ExprKind::Tuple(clause) = &clause.kind else {
                return None;
            };
            let [head, _, body] = clause.as_slice() else {
                return None;
            };
            let ExprKind::List { items, tail: None } = &body.kind else {
                return None;
            };
            let result = items.last()?;
            let subject = match source {
                ProjectionSource::Ets | ProjectionSource::RegistryGrouped => {
                    ets_tuple_subject(&mut self.shapes, row, head)
                }
                ProjectionSource::RegistryTriples => row,
            };
            if matches!(&result.kind, ExprKind::Atom(name) if name == "$_") {
                inferred.push(subject);
                continue;
            }
            projects = true;
            let mut bindings = BTreeMap::new();
            match source {
                ProjectionSource::Ets | ProjectionSource::RegistryGrouped => {
                    ets_bind_types(&self.shapes, head, subject, &mut bindings)
                }
                ProjectionSource::RegistryTriples => {
                    registry_bindings(&self.shapes, head, subject, &mut bindings)?
                }
            }
            inferred.push(ets_result_type(
                &mut self.shapes,
                result,
                subject,
                &bindings,
            )?);
        }
        if inferred.is_empty() || (!projects && matches!(source, ProjectionSource::Ets)) {
            return None;
        }
        let result = self.shapes.union(inferred);
        ets_decodable(&self.shapes, result).then_some(result)
    }
}

fn ets_tuple_subject(shapes: &mut Shapes, row: Type, head: &TypedExpr) -> Type {
    let ExprKind::Tuple(items) = &head.kind else {
        return row;
    };
    let matching: Vec<_> = shapes
        .alternatives(&row)
        .iter()
        .copied()
        .filter(|&member| {
            matches!(shapes.get(member), Some(Shape::Tuple(fields)) if fields.len() == items.len())
        })
        .collect();
    if matching.is_empty() {
        row
    } else {
        shapes.union(matching)
    }
}

fn collect_specs<'a>(
    spec: &'a TypedExpr,
    functions: &'a BTreeMap<FunctionId, LoweredFunction>,
    active: &mut BTreeSet<&'a FunctionId>,
    output: &mut Vec<&'a [TypedExpr]>,
) -> Option<()> {
    match &spec.kind {
        ExprKind::List { items, tail: None } => output.push(items),
        ExprKind::Block(items) => collect_specs(items.last()?, functions, active, output)?,
        ExprKind::Case { clauses, .. } => {
            for clause in clauses {
                collect_specs(&clause.body, functions, active, output)?;
            }
        }
        ExprKind::Call(id, _) if active.insert(id) => {
            collect_specs(&functions.get(id)?.body, functions, active, output)?;
            active.remove(id);
        }
        _ => return None,
    }
    Some(())
}

fn ets_bind_types(
    shapes: &Shapes,
    pattern: &TypedExpr,
    value: Type,
    bindings: &mut BTreeMap<u32, Vec<Type>>,
) {
    match &pattern.kind {
        ExprKind::Atom(name) => {
            if let Some(index) = ets_variable(name.as_bytes()) {
                bindings.entry(index).or_default().push(value);
            }
        }
        ExprKind::Tuple(patterns) => {
            for &candidate in shapes.alternatives(&value) {
                let Some(Shape::Tuple(fields)) = shapes.get(candidate) else {
                    continue;
                };
                if fields.len() == patterns.len() {
                    for (pattern, &field) in patterns.iter().zip(fields) {
                        ets_bind_types(shapes, pattern, field, bindings);
                    }
                }
            }
        }
        ExprKind::List { items, tail: None } => {
            for &candidate in shapes.alternatives(&value) {
                if let Some(Some(element)) = shapes.list_element(candidate) {
                    for pattern in items {
                        ets_bind_types(shapes, pattern, element, bindings);
                    }
                }
            }
        }
        ExprKind::Map(entries) => {
            for &candidate in shapes.alternatives(&value) {
                if let Some(Shape::Map(Some((_, element)), _)) = shapes.get(candidate) {
                    for (_, pattern) in entries {
                        ets_bind_types(shapes, pattern, *element, bindings);
                    }
                }
            }
        }
        _ => {}
    }
}

fn ets_result_type(
    shapes: &mut Shapes,
    result: &TypedExpr,
    row: Type,
    bindings: &BTreeMap<u32, Vec<Type>>,
) -> Option<Type> {
    Some(match &result.kind {
        ExprKind::Atom(name) if name == "$_" => row,
        ExprKind::Atom(name) if name == "$$" => {
            let bound: Vec<_> = bindings.values().flatten().copied().collect();
            let element = (!bound.is_empty()).then(|| shapes.union(bound));
            shapes.list(element)
        }
        ExprKind::Map(entries) => {
            if entries.is_empty() {
                shapes.map(None)
            } else {
                let mut keys = Vec::with_capacity(entries.len());
                let mut values = Vec::with_capacity(entries.len());
                for (key, value) in entries {
                    keys.push(ets_result_type(shapes, key, row, bindings)?);
                    values.push(ets_result_type(shapes, value, row, bindings)?);
                }
                let key = shapes.union(keys);
                let value = shapes.union(values);
                if !shapes.is_map_key(key) {
                    return None;
                }
                shapes.map(Some((key, value)))
            }
        }
        ExprKind::Atom(name) => match ets_variable(name.as_bytes()) {
            Some(index) => shapes.union(bindings.get(&index)?.iter().copied()),
            None => result.ty,
        },
        ExprKind::Tuple(args) => match args.as_slice() {
            [inner] => {
                let ExprKind::Tuple(fields) = &inner.kind else {
                    return None;
                };
                let fields = fields
                    .iter()
                    .map(|field| ets_result_type(shapes, field, row, bindings))
                    .collect::<Option<_>>()?;
                shapes.tuple(fields)
            }
            [operator, value] if matches!(&operator.kind, ExprKind::Atom(name) if name == "const") => {
                value.ty
            }
            [operator, index, value] if matches!(&operator.kind, ExprKind::Atom(name) if name == "element") =>
            {
                let ExprKind::Integer(position) = index.kind else {
                    return None;
                };
                let position = usize::try_from(position).ok()?.checked_sub(1)?;
                let value = ets_result_type(shapes, value, row, bindings)?;
                let fields = shapes
                    .alternatives(&value)
                    .iter()
                    .map(|&member| match shapes.get(member) {
                        Some(Shape::Tuple(fields)) => fields.get(position).copied(),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?;
                shapes.union(fields)
            }
            [operator, ..] if matches!(&operator.kind, ExprKind::Atom(name) if ets_boolean_expression(name)) => {
                Type::ATOM
            }
            _ => return None,
        },
        ExprKind::List { items, tail: None } => {
            let types: Vec<_> = items
                .iter()
                .map(|item| ets_result_type(shapes, item, row, bindings))
                .collect::<Option<_>>()?;
            let element = (!types.is_empty()).then(|| shapes.union(types));
            shapes.list(element)
        }
        ExprKind::Integer(_)
        | ExprKind::LargeInteger(_)
        | ExprKind::Float(_)
        | ExprKind::Binary(_) => result.ty,
        // A computed scalar normally represents itself. An atom can also
        // name a bound field, all bindings ($$), or the stored object ($_).
        // Let the runtime interpret the atom, and type every possible result.
        _ if shapes.alternatives(&result.ty).iter().all(|&member| {
            matches!(
                member,
                Type::Atom(_) | Type::Integer | Type::Float | Type::Binary
            ) || matches!(
                shapes.get(member),
                Some(Shape::ActorPid | Shape::ActorReference)
            )
        }) =>
        {
            if !shapes
                .alternatives(&result.ty)
                .iter()
                .any(|ty| ty.is_atom())
            {
                return Some(result.ty);
            }
            let fields: Vec<_> = bindings.values().flatten().copied().collect();
            let element = (!fields.is_empty()).then(|| shapes.union(fields));
            let all = shapes.list(element);
            shapes.union([result.ty, row, all].into_iter().chain(element))
        }
        _ => return None,
    })
}

fn ets_decodable(shapes: &Shapes, ty: Type) -> bool {
    match shapes.get(ty) {
        Some(Shape::Union(members) | Shape::Tuple(members)) => {
            members.iter().all(|&member| ets_decodable(shapes, member))
        }
        Some(Shape::Map(None, _) | Shape::ActorPid | Shape::ActorReference) => true,
        Some(Shape::Map(Some((key, value)), _)) => {
            shapes.recursive_map_body(ty).is_none()
                && ets_decodable(shapes, *key)
                && ets_decodable(shapes, *value)
        }
        Some(Shape::List(element)) => element.is_none_or(|element| ets_decodable(shapes, element)),
        None => matches!(
            ty,
            Type::Atom(_) | Type::Integer | Type::Float | Type::Binary
        ),
        _ => false,
    }
}

fn ets_boolean_expression(name: &str) -> bool {
    matches!(
        name,
        "and"
            | "or"
            | "not"
            | "xor"
            | "andalso"
            | "orelse"
            | "=:="
            | "=/="
            | "=="
            | "/="
            | ">"
            | "<"
            | ">="
            | "=<"
    ) || name.starts_with("is_")
}

// Registry patterns expose three fields. ETS stores {key, {pid, value}}
// and the whole-object match variable still denotes that stored row.
fn registry_bindings(
    shapes: &Shapes,
    head: &TypedExpr,
    row: Type,
    bindings: &mut BTreeMap<u32, Vec<Type>>,
) -> Option<()> {
    let ExprKind::Tuple(pattern) = &head.kind else {
        return None;
    };
    let [key, owner, value] = pattern.as_slice() else {
        return None;
    };
    for &member in shapes.alternatives(&row) {
        let Shape::Tuple(fields) = shapes.get(member)? else {
            return None;
        };
        let [key_ty, pair] = fields.as_slice() else {
            return None;
        };
        let Shape::Tuple(pair) = shapes.get(*pair)? else {
            return None;
        };
        let [pid, data] = pair.as_slice() else {
            return None;
        };
        ets_bind_types(shapes, key, *key_ty, bindings);
        ets_bind_types(shapes, owner, *pid, bindings);
        ets_bind_types(shapes, value, *data, bindings);
    }
    Some(())
}

impl Analyzer<'_> {
    pub(super) fn registry_spec_visible(&self, spec: &TypedExpr) -> bool {
        let mut leaves = Vec::new();
        let SpecSource::Expression(source) =
            Self::registry_source(spec, self.stack.last(), &self.lowered)
        else {
            return true;
        };
        if collect_specs(source, &self.lowered, &mut BTreeSet::new(), &mut leaves).is_none()
            || leaves.is_empty()
        {
            return false;
        }
        leaves.into_iter().flatten().all(|clause| {
            let ExprKind::Tuple(parts) = &clause.kind else {
                return false;
            };
            let [head, _, body] = parts.as_slice() else {
                return false;
            };
            matches!(&head.kind, ExprKind::Tuple(pattern) if pattern.len() == 3)
                && matches!(&body.kind, ExprKind::List { items, tail: None } if !items.is_empty())
        })
    }
}

#[derive(Clone)]
pub(super) enum RegistrySpec {
    Builder(FunctionId),
    Inline(Option<Type>),
}

impl Analyzer<'_> {
    // Bind only the projection information. Execution always reads the
    // original variable, even when the builder has observable effects.
    pub(super) fn with_registry_spec<T>(
        &mut self,
        pattern: &crate::wire::Pattern,
        value: &TypedExpr,
        body: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let crate::wire::PatternNode::Variable {
            version: Some(version),
        } = pattern.node
        else {
            return body(self);
        };
        let Some(frame) = self.stack.last() else {
            return body(self);
        };
        if !self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .any(|&ty| self.shapes.list_element(ty).is_some())
        {
            return body(self);
        }
        let binding = match &value.kind {
            // Defer inspecting helper bodies until a Registry consumer actually
            // selects on the result. Most bindings never reach such a call.
            ExprKind::Call(id, _) => Some(RegistrySpec::Builder(id.clone())),
            ExprKind::Variable(source) => frame.registry_specs.get(source).cloned(),
            ExprKind::Case { .. } | ExprKind::List { .. } | ExprKind::Block(_)
                if self.registry_spec_visible(value) =>
            {
                // The ETS approximation is fixed within one lowering pass.
                // Recompute the projection when that approximation changes.
                Some(RegistrySpec::Inline(self.registry_projection(
                    value,
                    ProjectionSource::RegistryTriples,
                )))
            }
            _ => None,
        };
        let Some(binding) = binding else {
            return body(self);
        };
        let previous = self
            .stack
            .last_mut()
            .expect("binding frame")
            .registry_specs
            .insert(version, binding);
        let result = body(self);
        let bindings = &mut self.stack.last_mut().expect("binding frame").registry_specs;
        if let Some(previous) = previous {
            bindings.insert(version, previous);
        } else {
            bindings.remove(&version);
        }
        result
    }

    fn registry_source<'a>(
        value: &'a TypedExpr,
        frame: Option<&super::CallFrame>,
        lowered: &'a BTreeMap<FunctionId, LoweredFunction>,
    ) -> SpecSource<'a> {
        if let ExprKind::Variable(version) = &value.kind
            && let Some(frame) = frame
            && let Some(binding) = frame.registry_specs.get(version)
        {
            return match binding {
                RegistrySpec::Builder(id) => {
                    lowered.get(id).map_or(SpecSource::Expression(value), |f| {
                        SpecSource::Expression(&f.body)
                    })
                }
                RegistrySpec::Inline(projection) => SpecSource::Inline(*projection),
            };
        }
        SpecSource::Expression(value)
    }
}

enum SpecSource<'a> {
    Expression(&'a TypedExpr),
    Inline(Option<Type>),
}
