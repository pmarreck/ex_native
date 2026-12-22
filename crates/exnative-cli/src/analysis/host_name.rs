//! The :inet call for the name of the system. It needs no socket, so both
//! targets have it.
use super::{Analyzer, ExprKind, Type};

impl Analyzer<'_> {
    /// As in OTP, the call always finds some name.
    pub(super) fn host_name(&mut self) -> (Type, ExprKind) {
        let name = self.shapes.list(Some(Type::Integer));
        let result = self.shapes.tuple(vec![Type::ATOM, name]);
        (result, ExprKind::HostName)
    }
}
