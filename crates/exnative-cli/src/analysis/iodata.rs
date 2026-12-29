use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;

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
        self.record_capability(Capability::IODATA, name);
        self.record_capability(Capability::ERLANG_ERROR, name);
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
