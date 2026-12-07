use super::{Analyzer, ExprKind, FunctionId, LoweredFunction, Shape, Type, TypedExpr};
use crate::shapes::Shapes;
use std::collections::{BTreeMap, BTreeSet};

include!("../runtime/ets_variable.rs");

impl Analyzer<'_> {
    pub(super) fn ets_projection_type(&mut self, spec: &TypedExpr) -> Option<Type> {
        self.ets_projection_for(spec, self.ets_row?, false)
    }

    pub(super) fn ets_projection_for(
        &mut self,
        spec: &TypedExpr,
        row: Type,
        allow_complete_objects: bool,
    ) -> Option<Type> {
        let mut specifications = Vec::new();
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
            let subject = ets_tuple_subject(&mut self.shapes, row, head);
            if matches!(&result.kind, ExprKind::Atom(name) if name == "$_") {
                inferred.push(subject);
                continue;
            }
            projects = true;
            let mut bindings = BTreeMap::new();
            ets_bind_types(&self.shapes, head, subject, &mut bindings);
            inferred.push(ets_result_type(
                &mut self.shapes,
                result,
                subject,
                &bindings,
            )?);
        }
        if inferred.is_empty() || (!projects && !allow_complete_objects) {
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
