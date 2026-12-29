use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;

pub struct FileInfoCall {
    pub operands: Box<[TypedExpr; 3]>,
    pub datetime: Type,
    pub timestamp: Type,
    pub ok: Type,
    pub error: Type,
}

impl Analyzer<'_> {
    pub(super) fn file_info(
        &mut self,
        operands: [TypedExpr; 3],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [path, _, follow] = &operands;
        if !path.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native file metadata requires a binary path",
                &path.span,
            ));
        }
        if !follow.ty.is_atom() {
            return Err(self.reject(
                "EXN-TYPE",
                "native file metadata requires an atom for link following",
                &follow.span,
            ));
        }
        self.record_capability(Capability::BIGINT, "unsigned file size");
        let triple = self.shapes.tuple(vec![Type::Integer; 3]);
        let datetime = self.shapes.tuple(vec![triple, triple]);
        let timestamp = self.shapes.union([Type::Integer, datetime]);
        let fields = [
            Type::ATOM,
            Type::Integer,
            Type::ATOM,
            Type::ATOM,
            timestamp,
            timestamp,
            timestamp,
            Type::Integer,
            Type::Integer,
            Type::Integer,
            Type::Integer,
            Type::Integer,
            Type::Integer,
            Type::Integer,
        ];
        let record = self.shapes.tagged_tuple(fields.to_vec(), "file_info");
        let ok = self.shapes.tagged_tuple(vec![Type::ATOM, record], "ok");
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([ok, error]),
            ExprKind::FileInfo(FileInfoCall {
                operands: Box::new(operands),
                datetime,
                timestamp,
                ok,
                error,
            }),
        ))
    }
}
