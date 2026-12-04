use super::{Analyzer, ExprKind, FunctionId, Iteration, Shape, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

impl Analyzer<'_> {
    pub(super) fn list_keymap(
        &mut self,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [function, index, list] = <Vec<_> as TryInto<[_; 3]>>::try_into(args)
            .unwrap_or_else(|_| unreachable!("resolved keymap arity"));
        if let ExprKind::Integer(index) = index.kind
            && let Some(position) = index
                .checked_sub(1)
                .and_then(|index| usize::try_from(index).ok())
            && self.shapes.function_arity(function.ty) == Some(1)
            && let Some(element) = self.shapes.list_element(list.ty).flatten()
            && let Some(Shape::Tuple(fields)) = self.shapes.get(element)
            && position < fields.len()
        {
            return self.iterate(
                [function, list],
                Iteration::ListKeyMap(position),
                span,
                false,
            );
        }
        let keymap = FunctionId::new("lists", "keymap", 3);
        self.lower_call(keymap, None, vec![function, index, list], span)
    }
}
