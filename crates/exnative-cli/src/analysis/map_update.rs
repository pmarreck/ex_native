use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Map,
    Key,
    Callback,
    Fallback,
    Previous,
}

impl Input {
    pub fn name(self) -> &'static str {
        match self {
            Self::Map => "_update_map",
            Self::Key => "_update_key",
            Self::Callback => "_update_callback",
            Self::Fallback => "_update_fallback",
            Self::Previous => "_update_previous",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn map_update_same_layout(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let mut args = args;
        let fallback = args.pop().expect("resolved map update fallback");
        let id = format!("{}.update", args[0].id);
        let Some(Shape::Map(Some((Type::Atom, value)), _)) = self.shapes.get(args[0].ty) else {
            return self.invoke_values(&id, span, fallback, args);
        };
        if args[1].ty != Type::Atom || matches!(self.shapes.get(*value), Some(Shape::Union(_))) {
            return self.invoke_values(&id, span, fallback, args);
        }
        let value = *value;
        let project = |ty, input: Input| TypedExpr {
            id: format!("{id}.{}", input.name()),
            span: span.clone(),
            ty,
            kind: ExprKind::MapUpdateInput(input),
        };
        let (updated, kind) = self.invoke_values(
            &format!("{id}.update"),
            span,
            project(args[2].ty, Input::Callback),
            vec![project(value, Input::Previous)],
        )?;
        if updated != value {
            return self.invoke_values(&id, span, fallback, args);
        }
        let update = TypedExpr {
            id: format!("{id}.updated"),
            span: span.clone(),
            ty: updated,
            kind,
        };
        let (result, kind) = self.invoke_values(
            &format!("{id}.missing"),
            span,
            project(fallback.ty, Input::Fallback),
            vec![
                project(args[0].ty, Input::Map),
                project(args[1].ty, Input::Key),
                project(args[2].ty, Input::Callback),
            ],
        )?;
        if !matches!(self.shapes.get(result), Some(Shape::Map(Some((Type::Atom, result_value)), _)) if *result_value == value)
        {
            return self.invoke_values(&id, span, fallback, args);
        }
        let missing = TypedExpr {
            id: format!("{id}.fallback"),
            span: span.clone(),
            ty: result,
            kind,
        };
        let arguments = Box::new([args.remove(0), args.remove(0), args.remove(0), fallback]);
        Ok((
            result,
            ExprKind::MapUpdateSame {
                arguments,
                update: Box::new(update),
                missing: Box::new(missing),
            },
        ))
    }
}
