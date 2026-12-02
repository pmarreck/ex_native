use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

impl Analyzer<'_> {
    pub(super) fn enum_extrema(
        &mut self,
        method: &str,
        mut args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let helper_module = "ExNative.Native.EnumExtrema";
        let sorter_index = 1 + usize::from(method.ends_with("_by"));
        if args.len() == sorter_index + 1
            && self.shapes.function_arity(args[sorter_index].ty) == Some(0)
        {
            let helper = FunctionId::new(helper_module, &format!("{method}_or"), args.len());
            return self.lower_call(helper, None, args, span);
        }
        if let Some(sorter) = args.get_mut(sorter_index)
            && let ExprKind::Atom(module) = &sorter.kind
            && let Some(module) = module.strip_prefix("Elixir.")
        {
            let compare = FunctionId::new(module, "compare", 2);
            let capture = TypedExpr {
                id: format!("{}.compare", sorter.id),
                span: sorter.span.clone(),
                ty: self.shapes.function(compare, true),
                kind: ExprKind::FunctionRef,
            };
            let order = if method.starts_with("min_max") {
                "pair_order"
            } else if method.starts_with("min") {
                "minimum_order"
            } else {
                "maximum_order"
            };
            let helper = FunctionId::new(helper_module, order, 1);
            let (ty, kind) = self.lower_call(helper, None, vec![capture], span)?;
            sorter.ty = ty;
            sorter.kind = kind;
        }

        let helper = FunctionId::new(helper_module, method, args.len());
        self.lower_call(helper, None, args, span)
    }
}
