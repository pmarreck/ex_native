use super::{Analyzer, ExprKind, Type, TypedExpr};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IodataOperation {
    Flatten,
    Length,
    ListToBinary,
}

impl Analyzer<'_> {
    pub(super) fn iodata(
        &mut self,
        value: TypedExpr,
        operation: IodataOperation,
    ) -> (Type, ExprKind) {
        let name = match operation {
            IodataOperation::Flatten => "IO.iodata_to_binary/1",
            IodataOperation::Length => "erlang.iolist_size/1",
            IodataOperation::ListToBinary => "erlang.list_to_binary/1",
        };
        self.record_capability("iodata", name);
        self.record_capability("erlang-error", name);
        let ty = if operation == IodataOperation::Length {
            Type::Integer
        } else {
            Type::Binary
        };
        (
            ty,
            ExprKind::Iodata {
                value: Box::new(value),
                operation,
            },
        )
    }
}
