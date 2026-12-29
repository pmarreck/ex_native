use super::{
    Analyzer, Diagnostic, ExprKind, MapFieldAccess, MatchCheck, MatchStep, Pattern, PatternNode,
    PatternPlan, PatternScope, Shape, Span, StructFieldAccess, Subject, Type, TypedExpr,
    pattern_atom, static_field_key,
};
use crate::analysis::Capability;

impl Analyzer<'_> {
    pub(super) fn field_pattern(
        &mut self,
        entries: &[(Pattern, Pattern)],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        if entries.is_empty() {
            return Ok(self
                .narrow_subject(subject, plan, span, |ty, shapes| {
                    matches!(shapes.get(ty), Some(Shape::Map(..) | Shape::Struct { .. }))
                })
                .is_some());
        }
        match self.shapes.get(subject.ty).cloned() {
            Some(Shape::Map(Some((domain, value_type)), None)) => {
                for (key, expected) in entries {
                    let key = self.map_pattern_key(key, scope)?;
                    if !self.shapes.map_key_layouts_overlap(domain, key.ty) {
                        return Ok(false);
                    }
                    let id = plan.slot();
                    plan.checks.push(MatchCheck::MapField {
                        value: subject.expression("map-pattern-subject", span),
                        key,
                        domain,
                        id,
                    });
                    let field = Subject {
                        index: subject.index,
                        ty: value_type,
                        steps: vec![MatchStep::MapValue(id)],
                    };
                    if !self.pattern(expected, &field, plan, scope)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Some(Shape::Struct { module, fields, .. })
                if entries
                    .iter()
                    .all(|(key, _)| static_field_key(key).is_some()) =>
            {
                for (key, expected) in entries {
                    let key = static_field_key(key).expect("checked literal struct field keys");
                    let mut field = subject.clone();
                    if key == "__struct__" {
                        if let Some(tag) = pattern_atom(expected) {
                            if tag != module {
                                return Ok(false);
                            }
                            continue;
                        }
                        field.ty = Type::ATOM;
                        field.steps.push(MatchStep::StructModule(module.clone()));
                    } else {
                        let Ok(index) =
                            fields.binary_search_by(|(field, _)| field.as_str().cmp(key))
                        else {
                            return Ok(false);
                        };
                        field.ty = fields[index].1;
                        field.steps.push(MatchStep::Field(index));
                    }
                    if !self.pattern(expected, &field, plan, scope)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Some(Shape::Union(_) | Shape::Struct { .. } | Shape::Map(_, Some(_))) => {
                self.field_variants(entries, span, subject, plan, scope)
            }
            _ => Ok(false),
        }
    }

    fn map_pattern_key(
        &mut self,
        key: &Pattern,
        scope: PatternScope<'_>,
    ) -> Result<TypedExpr, Diagnostic> {
        let PatternScope { caller, outer } = scope;
        let key = match &key.node {
            PatternNode::Pin {
                version: Some(version),
            } => self.pin(*version, outer, &key.span)?,
            PatternNode::Literal { value } => self.expression(value, caller, outer)?,
            PatternNode::Tuple { items } => {
                let items = items
                    .iter()
                    .map(|item| self.map_pattern_key(item, scope))
                    .collect::<Result<Vec<_>, _>>()?;
                TypedExpr {
                    id: "map-pattern-tuple-key".into(),
                    span: key.span.clone(),
                    ty: self
                        .shapes
                        .tuple(items.iter().map(|item| item.ty).collect()),
                    kind: ExprKind::Tuple(items),
                }
            }
            PatternNode::List { items, tail } => {
                let items = items
                    .iter()
                    .map(|item| self.map_pattern_key(item, scope))
                    .collect::<Result<Vec<_>, _>>()?;
                let tail = tail
                    .as_ref()
                    .map(|tail| self.map_pattern_key(tail, scope).map(Box::new))
                    .transpose()?;
                let (ty, kind) = self.list_literal(items, tail)?;
                TypedExpr {
                    id: "map-pattern-list-key".into(),
                    span: key.span.clone(),
                    ty,
                    kind,
                }
            }
            _ => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "map pattern key requires a literal, tuple, list, or pin",
                    &key.span,
                ));
            }
        };
        self.require_map_key(key.ty, "map pattern keys", &key.span)?;
        Ok(key)
    }

    pub(in crate::analysis) fn map_field_access(
        &self,
        map: Type,
        key: &TypedExpr,
    ) -> Option<MapFieldAccess> {
        let literal = match &key.kind {
            ExprKind::Atom(atom) => Some(atom.as_str()),
            _ => None,
        };
        match self.shapes.get(map) {
            Some(Shape::Map(Some((domain, storage)), literals))
                if self.shapes.map_key_layouts_overlap(*domain, key.ty) =>
            {
                let field = match (literals, literal) {
                    (Some(literals), Some(atom)) => *literals.get(atom)?,
                    _ => *storage,
                };
                Some(MapFieldAccess::Map {
                    domain: *domain,
                    storage: *storage,
                    field,
                })
            }
            Some(Shape::Struct { module, fields, .. })
                if self.shapes.overlaps(Type::ATOM, key.ty) =>
            {
                let entries: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .map(|(index, (field, ty))| {
                        (field.clone(), StructFieldAccess::Field { index, ty: *ty })
                    })
                    .chain([(
                        "__struct__".into(),
                        StructFieldAccess::Module(module.clone()),
                    )])
                    .filter(|(name, _)| literal.is_none_or(|key| *name == key))
                    .collect();
                (!entries.is_empty()).then_some(MapFieldAccess::Struct(entries))
            }
            _ => None,
        }
    }

    fn field_variants(
        &mut self,
        entries: &[(Pattern, Pattern)],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        for (key, expected) in entries {
            let key = self.map_pattern_key(key, scope)?;
            let mut members = Vec::new();
            let mut result = Vec::new();
            for (member, &ty) in self.shapes.alternatives(&subject.ty).iter().enumerate() {
                if let Some(access) = self.map_field_access(ty, &key) {
                    access.result_fields(&mut result);
                    members.push((member, access));
                }
            }
            if members.is_empty() {
                return Ok(false);
            }
            let output = self.shapes.union(result);
            let id = plan.slot();
            plan.checks.push(MatchCheck::MapFields {
                value: subject.expression("map-pattern-subject", span),
                key,
                members,
                output,
                id,
            });
            let field = Subject {
                index: subject.index,
                ty: output,
                steps: vec![MatchStep::OwnedMapValue(id)],
            };
            if !self.pattern(expected, &field, plan, scope)? {
                return Ok(false);
            }
        }
        self.record_capability(
            Capability::MAP_PATTERN_PROJECTION,
            "map or struct field projection",
        );
        Ok(true)
    }
}
