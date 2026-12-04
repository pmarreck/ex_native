use super::{Adapter, Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

impl Analyzer<'_> {
    pub(super) fn lower_make_fun(
        &mut self,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [module, name, arity] = arguments.as_slice() else {
            unreachable!("resolved make_fun arity")
        };
        let unavailable = |role, span| {
            self.reject(
                "EXN-TYPE-UNRESOLVED",
                format!("native make_fun/3 requires a statically resolved {role}"),
                span,
            )
        };
        let (ty, kind) = if self.invalid_capture_argument(module, Type::Atom)
            || self.invalid_capture_argument(name, Type::Atom)
            || self.invalid_capture_argument(arity, Type::Integer)
        {
            self.bad_capture_argument(span)?
        } else {
            let count = self
                .capture_arity(arity)
                .ok_or_else(|| unavailable("arity", &arity.span))?;
            if !(0..=255).contains(&count) {
                self.bad_capture_argument(span)?
            } else {
                let module = self
                    .literal_module(module)
                    .ok_or_else(|| unavailable("module", &module.span))?;
                let name = self
                    .literal_module(name)
                    .ok_or_else(|| unavailable("function", &name.span))?;
                let id = FunctionId::new(
                    module.strip_prefix("Elixir.").unwrap_or(&module),
                    &name,
                    count as usize,
                );
                let ty = self.shapes.function(id, true);
                if !self
                    .shapes
                    .register_function_metadata(ty, None, Some(&module))
                {
                    return Err(self.reject(
                        "EXN-CALL",
                        "ambiguous external function identity",
                        span,
                    ));
                }
                (ty, ExprKind::FunctionRef)
            }
        };
        let result = TypedExpr {
            id: format!("{}.capture", arity.id),
            span: span.clone(),
            ty,
            kind,
        };
        Ok((
            ty,
            ExprKind::Block(arguments.into_iter().chain([result]).collect()),
        ))
    }

    fn invalid_capture_argument(&self, argument: &TypedExpr, domain: Type) -> bool {
        !self.shapes.alternatives(&argument.ty).contains(&domain)
    }

    fn capture_arity(&self, argument: &TypedExpr) -> Option<i64> {
        match &argument.kind {
            ExprKind::Integer(value) => Some(*value),
            ExprKind::ListLength { value, .. } => match self.shapes.get(value.ty) {
                Some(Shape::List(None)) => Some(0),
                Some(Shape::ListPrefix { facts, .. }) if facts.rest.is_none() => {
                    i64::try_from(facts.head.len()).ok()
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn bad_capture_argument(&mut self, span: &Span) -> Result<(Type, ExprKind), Diagnostic> {
        self.lower_adapter(
            Adapter::ErlangError,
            vec![TypedExpr {
                id: "make_fun.badarg".into(),
                span: span.clone(),
                ty: Type::Atom,
                kind: ExprKind::Atom("badarg".into()),
            }],
            span,
        )
    }
}
