use super::{Analyzer, ExprKind, FunctionId, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::Shape;

impl Analyzer<'_> {
    pub(super) fn collectable_prepend(
        &mut self,
        item: TypedExpr,
        tail: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let Some((_, previous)) = self.list_domain(tail.ty) else {
            return Err(self.reject(
                "EXN-TYPE",
                "Collectable requires a typed list accumulator",
                &tail.span,
            ));
        };
        let element = self.shapes.union(previous.into_iter().chain([item.ty]));
        Ok((
            self.shapes.list(Some(element)),
            ExprKind::List {
                items: vec![item],
                tail: Some(Box::new(tail)),
            },
        ))
    }

    pub(super) fn collectable_open(
        &mut self,
        seed: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let builtin = "ExNative.Native.CollectableTargets";
        let target = match self.shapes.get(seed.ty) {
            Some(Shape::Struct { module, .. }) if module == "Elixir.MapSet" => {
                FunctionId::new(builtin, "open_set", 1)
            }
            Some(Shape::Struct { module, .. }) => {
                let module = module.strip_prefix("Elixir.").unwrap_or(module);
                FunctionId::new(&format!("Collectable.{module}"), "into", 1)
            }
            Some(Shape::Map(..)) => FunctionId::new(builtin, "open_map", 1),
            _ if self.shapes.is_list_domain(seed.ty) => FunctionId::new(builtin, "open_list", 1),
            _ if seed.ty.is_bit_sequence() => FunctionId::new(builtin, "open_bits", 1),
            _ => {
                return Err(self.reject(
                    "EXN-PROTOCOL",
                    "no native Collectable implementation for this destination layout",
                    &seed.span,
                ));
            }
        };
        let custom = target.module != builtin;
        let id = format!("{}.collectable", seed.id);
        let adapter = self.resolve_call(&target, true, span)?;
        let (ty, kind) = self.lower_call(target, adapter, vec![seed], span)?;
        if !custom {
            return Ok((ty, kind));
        }
        let protocol = TypedExpr {
            id,
            span: span.clone(),
            ty,
            kind,
        };
        let wrap = FunctionId::new(builtin, "open_custom", 1);
        self.lower_call(wrap, None, vec![protocol], span)
    }
}
