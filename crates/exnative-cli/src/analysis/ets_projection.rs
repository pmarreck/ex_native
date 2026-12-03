use super::{Analyzer, ExprKind, Shape, Type, TypedExpr};
use std::collections::BTreeMap;

include!("../runtime/ets_variable.rs");

impl Analyzer<'_> {
    pub(super) fn ets_projection_type(&mut self, spec: &TypedExpr) -> Option<Type> {
        let row = self.ets_row?;
        let ExprKind::List { items, tail: None } = &spec.kind else {
            return None;
        };
        let mut inferred = Vec::new();
        let mut projects = false;
        for clause in items {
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
            if matches!(&result.kind, ExprKind::Atom(name) if name == "$_") {
                inferred.push(row);
                continue;
            }
            projects = true;
            let mut bindings = BTreeMap::new();
            self.ets_bind_types(head, row, &mut bindings);
            inferred.push(self.ets_result_type(result, row, &bindings)?);
        }
        if !projects {
            return None;
        }
        let result = self.shapes.union(inferred);
        self.ets_decodable(result).then_some(result)
    }

    fn ets_bind_types(
        &self,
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
                for &candidate in self.shapes.alternatives(&value) {
                    let Some(Shape::Tuple(fields)) = self.shapes.get(candidate) else {
                        continue;
                    };
                    if fields.len() == patterns.len() {
                        for (pattern, &field) in patterns.iter().zip(fields) {
                            self.ets_bind_types(pattern, field, bindings);
                        }
                    }
                }
            }
            ExprKind::List { items, tail: None } => {
                for &candidate in self.shapes.alternatives(&value) {
                    if let Some(Some(element)) = self.shapes.list_element(candidate) {
                        for pattern in items {
                            self.ets_bind_types(pattern, element, bindings);
                        }
                    }
                }
            }
            ExprKind::Map(entries) => {
                for &candidate in self.shapes.alternatives(&value) {
                    if let Some(Shape::Map(Some((_, element)), _)) = self.shapes.get(candidate) {
                        for (_, pattern) in entries {
                            self.ets_bind_types(pattern, *element, bindings);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn ets_result_type(
        &mut self,
        result: &TypedExpr,
        row: Type,
        bindings: &BTreeMap<u32, Vec<Type>>,
    ) -> Option<Type> {
        Some(match &result.kind {
            ExprKind::Atom(name) if name == "$_" => row,
            ExprKind::Atom(name) if name == "$$" => {
                let bound: Vec<_> = bindings.values().flatten().copied().collect();
                let element = (!bound.is_empty()).then(|| self.shapes.union(bound));
                self.shapes.list(element)
            }
            ExprKind::Atom(name) => match ets_variable(name.as_bytes()) {
                Some(index) => self.shapes.union(bindings.get(&index)?.iter().copied()),
                None => result.ty,
            },
            ExprKind::Tuple(args) => match args.as_slice() {
                [inner] => {
                    let ExprKind::Tuple(fields) = &inner.kind else {
                        return None;
                    };
                    let fields = fields
                        .iter()
                        .map(|field| self.ets_result_type(field, row, bindings))
                        .collect::<Option<_>>()?;
                    self.shapes.tuple(fields)
                }
                [operator, value] if matches!(&operator.kind, ExprKind::Atom(name) if name == "const") => {
                    value.ty
                }
                [operator, ..] if matches!(&operator.kind, ExprKind::Atom(name) if ets_boolean_expression(name)) => {
                    Type::Atom
                }
                _ => return None,
            },
            ExprKind::List { items, tail: None } => {
                let types: Vec<_> = items
                    .iter()
                    .map(|item| self.ets_result_type(item, row, bindings))
                    .collect::<Option<_>>()?;
                let element = (!types.is_empty()).then(|| self.shapes.union(types));
                self.shapes.list(element)
            }
            ExprKind::Integer(_)
            | ExprKind::LargeInteger(_)
            | ExprKind::Float(_)
            | ExprKind::Binary(_) => result.ty,
            _ => return None,
        })
    }

    fn ets_decodable(&self, ty: Type) -> bool {
        match self.shapes.get(ty) {
            Some(Shape::Union(members) | Shape::Tuple(members)) => {
                members.iter().all(|&member| self.ets_decodable(member))
            }
            Some(Shape::Map(None, _) | Shape::ActorPid | Shape::ActorReference) => true,
            Some(Shape::Map(Some((key, value)), _)) => {
                self.shapes.recursive_map_body(ty).is_none()
                    && self.ets_decodable(*key)
                    && self.ets_decodable(*value)
            }
            Some(Shape::List(element)) => element.is_none_or(|element| self.ets_decodable(element)),
            None => matches!(ty, Type::Atom | Type::Integer | Type::Float | Type::Binary),
            _ => false,
        }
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
