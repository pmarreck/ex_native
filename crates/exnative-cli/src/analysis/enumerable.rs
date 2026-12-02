use super::pattern::{CaseClause, MatchCheck, MatchFailure, MatchStep};
use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Callback {
    Count,
    Member,
    Reduce,
    Slice,
}

impl Callback {
    pub(super) fn intrinsic(self) -> &'static str {
        match self {
            Self::Count => "exnative_bif.enumerable_count/3",
            Self::Member => "exnative_bif.enumerable_member/4",
            Self::Reduce => "exnative_bif.enumerable_reduce/5",
            Self::Slice => "exnative_bif.enumerable_slice/3",
        }
    }

    fn method(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Member => "member?",
            Self::Reduce => "reduce",
            Self::Slice => "slice",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_enumerable(
        &mut self,
        callback: Callback,
        mut args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if let Some(Shape::Union(members)) = self.shapes.get(args[0].ty).cloned() {
            return self.lower_enumerable_variants(callback, args, members, span);
        }
        let range = args.pop().expect("resolved Enumerable range callback");
        let plain_map = args.pop().expect("resolved Enumerable map callback");
        let source = &args[0];
        let module = match self.shapes.get(source.ty) {
            Some(Shape::Struct { module, .. }) if module == "Elixir.Range" => {
                let id = format!("{}.enumerable.range", source.id);
                return self.invoke_values(&id, span, range, args);
            }
            Some(Shape::Struct { module, .. }) => module,
            Some(Shape::Map(..)) => {
                if !self.source_is_plain_map(source) {
                    return Err(self.reject(
                        "EXN-PROTOCOL",
                        "map may carry an atom :__struct__ tag that changes Enumerable dispatch",
                        &source.span,
                    ));
                }
                let id = format!("{}.enumerable.map", source.id);
                return self.invoke_values(&id, span, plain_map, args);
            }
            _ => {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    "native Enumerable protocol dispatch requires a map or a known struct",
                    &source.span,
                ));
            }
        };
        let module = module.strip_prefix("Elixir.").unwrap_or(module);
        let implementation = FunctionId::new(
            &format!("Enumerable.{module}"),
            callback.method(),
            args.len(),
        );
        if !self.definitions.contains_key(&implementation) {
            return Err(self.reject(
                "EXN-PROTOCOL",
                format!("the Enumerable protocol implementation {implementation} is unavailable"),
                &source.span,
            ));
        }
        let adapter = self.resolve_call(&implementation, true, span)?;
        self.lower_call(implementation, adapter, args, span)
    }

    fn lower_enumerable_variants(
        &mut self,
        callback: Callback,
        args: Vec<TypedExpr>,
        members: Vec<Type>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut clauses = Vec::with_capacity(members.len());
        for (member, ty) in members.into_iter().enumerate() {
            let project = |index: usize, ty, steps| TypedExpr {
                id: format!("{}.enumerable.{member}.{index}", args[index].id),
                span: args[index].span.clone(),
                ty,
                kind: ExprKind::CaseValue {
                    subject: index,
                    steps,
                },
            };
            let mut projected = vec![project(0, ty, vec![MatchStep::Variant(member)])];
            projected
                .extend((1..args.len()).map(|index| project(index, args[index].ty, Vec::new())));
            let (ty, kind) = self.lower_enumerable(callback, projected, span)?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: project(0, args[0].ty, Vec::new()),
                    member,
                    id: member,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.enumerable.{member}.result", args[0].id),
                    span: span.clone(),
                    ty,
                    kind,
                },
            });
        }
        Ok(self.case_expression(args, clauses, false, MatchFailure::Unreachable))
    }
}
