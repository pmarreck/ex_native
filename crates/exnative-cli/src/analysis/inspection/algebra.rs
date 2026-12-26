//! Inspect.Algebra documents, nesting and safe rendering.
use super::*;
use crate::analysis::MatchCheck;
use crate::compare::Comparison;
fn literal_nesting(value: &TypedExpr) -> Option<u32> {
    let ExprKind::Integer(level) = value.kind else {
        return None;
    };
    u32::try_from(level).ok().filter(|&level| level < u32::MAX)
}

fn literal_nesting_mode(value: &TypedExpr) -> Option<&str> {
    let ExprKind::Atom(mode) = &value.kind else {
        return None;
    };
    matches!(mode.as_str(), "always" | "break").then_some(mode.as_str())
}

/// Whether the clauses take `true` and `false`, and the only subject is
/// always one of them, as in an `if` with a comparison.
fn takes_both_booleans(subjects: &[TypedExpr], clauses: &[CaseClause]) -> bool {
    let [subject] = subjects else {
        return false;
    };
    let mut answer = subject;
    while let ExprKind::BooleanNot(value) = &answer.kind {
        answer = value;
    }
    if !matches!(
        answer.kind,
        ExprKind::Compare(..) | ExprKind::TypePredicate(..)
    ) {
        return false;
    }
    let taken: BTreeSet<_> = clauses
        .iter()
        .filter(|clause| clause.guards.is_empty())
        .filter_map(|clause| match clause.checks.as_slice() {
            [MatchCheck::Predicate(check)] => Some(&check.kind),
            _ => None,
        })
        .filter_map(|check| match check {
            ExprKind::Compare(Comparison::ExactEqual, left, right) => {
                match (&left.kind, &right.kind) {
                    (ExprKind::CaseValue { subject: 0, steps }, ExprKind::Atom(atom))
                        if steps.is_empty() =>
                    {
                        Some(atom.as_str())
                    }
                    _ => None,
                }
            }
            _ => None,
        })
        .collect();
    taken.is_superset(&BTreeSet::from(["true", "false"]))
}

impl Analyzer<'_> {
    pub(in crate::analysis) fn inspection_concat(
        &mut self,
        left: TypedExpr,
        right: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        for argument in [&left, &right] {
            if self
                .inspection_document_layout(argument, &mut BTreeSet::new(), 0)
                .is_none_or(|layout| layout.contains_group())
            {
                return Err(self.reject(
                    "EXN-UNSUPPORTED",
                    "native Inspect.Algebra.concat/2 supports binary fragments and strict breaks",
                    &argument.span,
                ));
            }
        }
        // The pinned concat/2 builds a cons cell. Keep its original value
        // layout and flatten documents only when an inspector returns one.
        self.list_literal(vec![left], Some(Box::new(right)))
    }

    pub(in crate::analysis) fn inspection_break(
        &mut self,
        separator: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !separator.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native Inspect.Algebra.break/1 requires a binary separator",
                &separator.span,
            ));
        }
        Ok(self.inspection_algebra_tuple("doc_break", separator, None, "strict"))
    }

    pub(in crate::analysis) fn inspection_group(
        &mut self,
        document: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self
            .inspection_document_layout(&document, &mut BTreeSet::new(), 0)
            .is_none_or(|layout| layout.contains_group())
        {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                "native Inspect.Algebra.group/1 supports binary fragments and strict breaks without inner groups",
                &document.span,
            ));
        }
        Ok(self.inspection_algebra_tuple("doc_group", document, None, "normal"))
    }

    pub(in crate::analysis) fn inspection_nest(
        &mut self,
        document: TypedExpr,
        level: TypedExpr,
        mode: Option<&TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let name = if mode.is_some() {
            "Inspect.Algebra.nest/3"
        } else {
            "Inspect.Algebra.nest/2"
        };
        let Some(padding) = literal_nesting(&level) else {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!("native {name} requires a supported nonnegative literal indentation"),
                &level.span,
            ));
        };
        let mode = mode
            .map(|mode| {
                literal_nesting_mode(mode).ok_or_else(|| {
                    self.reject(
                        "EXN-UNSUPPORTED",
                        "native Inspect.Algebra.nest/3 requires a literal :always or :break mode",
                        &mode.span,
                    )
                })
            })
            .transpose()?
            .unwrap_or("always");
        if self
            .inspection_document_layout(&document, &mut BTreeSet::new(), padding)
            .is_none_or(|layout| layout.contains_group())
        {
            return Err(self.reject(
                "EXN-UNSUPPORTED",
                format!(
                    "native {name} supports binary fragments and strict breaks without inner groups"
                ),
                &document.span,
            ));
        }
        if padding == 0 {
            return Ok((document.ty, document.kind));
        }
        Ok(self.inspection_algebra_tuple("doc_nest", document, Some(level), mode))
    }

    fn inspection_algebra_tuple(
        &mut self,
        tag: &str,
        body: TypedExpr,
        level: Option<TypedExpr>,
        mode: &str,
    ) -> (Type, ExprKind) {
        let mut atom = |name: &str| TypedExpr {
            id: format!("{}.algebra.{name}", body.id),
            span: body.span.clone(),
            ty: self.shapes.atom(name),
            kind: ExprKind::Atom(name.into()),
        };
        let tag = atom(tag);
        let mode = atom(mode);
        let fields: Vec<_> = [tag, body].into_iter().chain(level).chain([mode]).collect();
        let ty = self
            .shapes
            .tuple(fields.iter().map(|field| field.ty).collect());
        (ty, ExprKind::Tuple(fields))
    }

    pub(super) fn inspection_document_layout(
        &self,
        value: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
        padding: u32,
    ) -> Option<InspectionDocumentLayout> {
        use InspectionDocumentLayout as Document;
        if let Some(flat) = Document::from_type(value.ty, &self.shapes) {
            return Some(flat);
        }
        match &value.kind {
            ExprKind::Tuple(fields) => {
                if let [tag, document, level, mode] = fields.as_slice()
                    && matches!(&tag.kind, ExprKind::Atom(tag) if tag == "doc_nest")
                    && literal_nesting_mode(mode).is_some()
                {
                    // In this subset indentation is used only by broken strict breaks.
                    // Both modes apply it there and flat output ignores the padding.
                    // A nested group can inherit one more column from a tuple.
                    // Leave room for that column on 32-bit targets.
                    let padding = padding.checked_add(literal_nesting(level)?)?;
                    if padding == u32::MAX {
                        return None;
                    }
                    let body = self.inspection_document_layout(document, active, padding)?;
                    return (!body.contains_group()).then(|| Document::Nest(Box::new(body)));
                }
                let [tag, document, mode] = fields.as_slice() else {
                    return None;
                };
                let (ExprKind::Atom(tag), ExprKind::Atom(mode)) = (&tag.kind, &mode.kind) else {
                    return None;
                };
                match (tag.as_str(), mode.as_str()) {
                    ("doc_break", "strict") if document.ty.is_binary() => {
                        Some(Document::Break(padding))
                    }
                    ("doc_group", "normal") => {
                        let body = self.inspection_document_layout(document, active, padding)?;
                        (!body.contains_group()).then(|| Document::Group(Box::new(body)))
                    }
                    _ => None,
                }
            }
            ExprKind::ConsVariants { items, tail, .. }
                if matches!(self.shapes.get(value.ty), Some(Shape::ImproperCons { .. })) =>
            {
                let tail = self.inspection_document_layout(tail, active, padding)?;
                items.iter().rev().try_fold(tail, |tail, item| {
                    let head = self.inspection_document_layout(item, active, padding)?;
                    Some(Document::Cons(Box::new(head), Box::new(tail)))
                })
            }
            ExprKind::Call(target, _) if active.insert(target.clone()) => {
                let result = self.lowered.get(target).and_then(|function| {
                    self.inspection_document_layout(&function.body, active, padding)
                });
                active.remove(target);
                result
            }
            ExprKind::Block(items) => {
                self.inspection_document_layout(items.last()?, active, padding)
            }
            ExprKind::Case { clauses, .. } => {
                let mut layouts = clauses.iter().map(|clause| {
                    let body = &clause.body;
                    (self.shapes.same_repr(body.ty, value.ty))
                        .then(|| self.inspection_document_layout(body, active, padding))
                        .flatten()
                });
                let first = layouts.next()??;
                layouts
                    .all(|layout| layout.as_ref() == Some(&first))
                    .then_some(first)
            }
            _ => None,
        }
    }

    // Elixir formats failing Inspect implementations through Inspect.Error.
    // Admit reached documents whose construction cannot raise.
    pub(in crate::analysis) fn nonraising_document(
        &self,
        expr: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
    ) -> bool {
        self.document_effects(expr, active, false)
    }

    pub(in crate::analysis) fn pure_document(
        &self,
        expr: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
    ) -> bool {
        self.document_effects(expr, active, true)
    }

    fn document_effects(
        &self,
        expr: &TypedExpr,
        active: &mut BTreeSet<FunctionId>,
        may_raise: bool,
    ) -> bool {
        let defined = match &expr.kind {
            ExprKind::Call(id, _) => {
                if !active.insert(id.clone()) {
                    return false;
                }
                let proven = self.lowered.get(id).is_some_and(|function| {
                    self.document_effects(&function.body, active, may_raise)
                });
                active.remove(id);
                proven
            }
            ExprKind::IntegerRadix {
                operation: crate::analysis::RadixOp::Format | crate::analysis::RadixOp::FormatChars,
                value,
                radix: None,
            } => value.ty.is_integer(),
            ExprKind::AtomToBinary { value, .. } => may_raise || value.ty.is_atom(),
            ExprKind::BitBuild(parts) => parts.iter().all(|part| {
                matches!(
                    part.kind,
                    crate::analysis::bit_build::BitPartKind::Slice(
                        crate::analysis::BitWidth::Remaining(1 | 8)
                    )
                ) && part.value.ty.is_binary()
            }),
            ExprKind::Case {
                exhaustive,
                subjects,
                clauses,
                ..
            } => *exhaustive || may_raise || takes_both_booleans(subjects, clauses),
            // `not` raises for a value that is no boolean.
            ExprKind::BooleanNot(value) => matches!(
                value.kind,
                ExprKind::Compare(..) | ExprKind::TypePredicate(..) | ExprKind::BooleanNot(_)
            ),
            // A number, an atom or a binary always has a text.
            ExprKind::StringChars(value) => self.shapes.is_scalar(value.ty),
            ExprKind::Project {
                projection: Projection::StructField(_),
                ..
            }
            | ExprKind::Block(_)
            | ExprKind::Tuple(_)
            | ExprKind::Compare(..)
            | ExprKind::TypePredicate(..)
            | ExprKind::InspectScalar(_)
            | ExprKind::InspectValue { custom: None, .. }
            | ExprKind::Atom(_)
            | ExprKind::Integer(_)
            | ExprKind::Binary(_)
            | ExprKind::Variable(_)
            | ExprKind::CaseValue { .. }
            | ExprKind::Struct(_)
            | ExprKind::List { .. }
            | ExprKind::ConsVariants { .. }
            | ExprKind::FunctionRef => true,
            _ => false,
        };
        defined
            && expr
                .children()
                .all(|child| self.document_effects(child, active, may_raise))
    }

    // Inspect.Algebra.container_doc drops a literal empty-list document.
    // The nonraising proof has already excluded cyclic calls.
    pub(super) fn keeps_document_item(&self, expr: &TypedExpr) -> bool {
        if expr.ty.is_binary()
            || matches!(
                self.shapes.get(expr.ty),
                Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
            )
        {
            return true;
        }
        match &expr.kind {
            ExprKind::Call(id, _) => self.keeps_document_item(&self.lowered[id].body),
            ExprKind::Case { clauses, .. } => clauses
                .iter()
                .all(|clause| self.keeps_document_item(&clause.body)),
            ExprKind::Block(items) => items
                .last()
                .is_some_and(|last| self.keeps_document_item(last)),
            ExprKind::List { items, .. } | ExprKind::ConsVariants { items, .. } => {
                !items.is_empty()
            }
            _ => false,
        }
    }
}
