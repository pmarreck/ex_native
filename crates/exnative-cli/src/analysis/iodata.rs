use super::{Analyzer, ExprKind, Type, TypedExpr};

impl Analyzer<'_> {
    pub(super) fn iodata(&mut self, value: TypedExpr, length: bool) -> (Type, ExprKind) {
        let name = if length {
            "erlang.iolist_size/1"
        } else {
            "IO.iodata_to_binary/1"
        };
        self.record_capability("iodata", name);
        self.record_capability("erlang-error", name);
        let ty = if length { Type::Integer } else { Type::Binary };
        (
            ty,
            ExprKind::Iodata {
                value: Box::new(value),
                length,
            },
        )
    }
}
