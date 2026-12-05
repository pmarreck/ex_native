use super::{Analyzer, ExprKind, Shape, Target, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum FileHandleOp {
    Open,
    Close,
    Read,
    ReadLine,
    Write,
    Pread,
    Position,
    CheckOwner,
}

impl FileHandleOp {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "file.open/2",
            Self::Close => "file.close/1",
            Self::Read => "file.read/2",
            Self::ReadLine => "file.read_line/1",
            Self::Write => "file.write/2",
            Self::Pread => "file.pread/3",
            Self::Position => "file.position/2",
            Self::CheckOwner => "exnative_bif.raw_file_check_owner/1",
        }
    }
}

pub enum SeekOrigin {
    Start,
    Current,
    End,
}

pub struct FileHandleCall {
    pub operation: FileHandleOp,
    pub arguments: Vec<TypedExpr>,
    pub modes: Vec<String>,
    pub binary: bool,
    pub seek: Option<SeekOrigin>,
    pub success: Type,
    pub error: Type,
}

impl Analyzer<'_> {
    pub(super) fn lower_file_handle(
        &mut self,
        operation: FileHandleOp,
        mut arguments: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        use FileHandleOp::*;

        let mut modes = Vec::new();
        let mut seek = None;
        let binary;
        let success = match operation {
            Open => {
                if arguments[0].ty != Type::Binary {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "file.open requires a binary path",
                        &arguments[0].span,
                    ));
                }
                modes = self.raw_file_modes(arguments.pop().unwrap())?;
                binary = modes.iter().any(|atom| atom == "binary")
                    && !modes.iter().any(|atom| atom == "list");
                let descriptor = self.shapes.raw_file(binary);
                self.shapes.tagged_tuple(vec![Type::Atom, descriptor], "ok")
            }
            Close | Read | ReadLine | Write | Pread | Position | CheckOwner => {
                let Some(Shape::RawFile { binary: format }) = self.shapes.get(arguments[0].ty)
                else {
                    return Err(self.reject(
                        "EXN-TYPE",
                        format!("{} requires a local raw file descriptor", operation.name()),
                        &arguments[0].span,
                    ));
                };
                binary = *format;
                match operation {
                    Read | ReadLine | Pread => {
                        for argument in &arguments[1..] {
                            if argument.ty != Type::Integer {
                                return Err(self.reject(
                                    "EXN-TYPE",
                                    "expected an integer file offset or length",
                                    &argument.span,
                                ));
                            }
                        }
                        let data = if binary {
                            Type::Binary
                        } else {
                            self.record_capability("typed-list", operation.name());
                            self.shapes.list(Some(Type::Integer))
                        };
                        self.shapes.tagged_tuple(vec![Type::Atom, data], "ok")
                    }
                    Write if arguments[1].ty != Type::Binary => {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "raw file writes require a binary payload",
                            &arguments[1].span,
                        ));
                    }
                    Position => {
                        let (origin, offset) = self.raw_file_seek(arguments.pop().unwrap())?;
                        seek = Some(origin);
                        arguments.extend(offset);
                        self.shapes
                            .tagged_tuple(vec![Type::Atom, Type::Integer], "ok")
                    }
                    Close | Write | CheckOwner => Type::Atom,
                    Open => unreachable!("handle creation was already checked"),
                }
            }
        };
        self.record_capability("raw-file", operation.name());
        if self.target == Target::Actor {
            self.record_capability("actor-context", operation.name());
        }
        let error = self
            .shapes
            .tagged_tuple(vec![Type::Atom, Type::Atom], "error");
        let mut results = vec![success];
        if operation != CheckOwner {
            results.push(error);
        }
        if matches!(operation, Read | ReadLine | Pread) {
            results.push(Type::Atom);
        }
        Ok((
            self.shapes.union(results),
            ExprKind::FileHandle(FileHandleCall {
                operation,
                arguments,
                modes,
                binary,
                seek,
                success,
                error,
            }),
        ))
    }

    fn raw_file_modes(&self, options: TypedExpr) -> Result<Vec<String>, Diagnostic> {
        let invalid = || {
            self.reject(
                "EXN-TYPE",
                "file.open requires a literal list of raw file modes",
                &options.span,
            )
        };
        let ExprKind::List { items, tail: None } = options.kind else {
            return Err(invalid());
        };
        let mut modes = Vec::with_capacity(items.len());
        for item in items {
            let ExprKind::Atom(mode) = item.kind else {
                return Err(invalid());
            };
            if matches!(
                mode.as_str(),
                "compressed"
                    | "compressed_one"
                    | "delayed_write"
                    | "read_ahead"
                    | "ram"
                    | "sync"
                    | "directory"
            ) {
                return Err(self.reject(
                    "EXN-TYPE",
                    format!("raw file mode :{mode} is unsupported"),
                    &item.span,
                ));
            }
            modes.push(mode);
        }
        if !modes.iter().any(|mode| mode == "raw") {
            return Err(self.reject(
                "EXN-TYPE",
                "file.open with a cooked device is unsupported",
                &options.span,
            ));
        }
        Ok(modes)
    }

    fn raw_file_seek(
        &self,
        position: TypedExpr,
    ) -> Result<(SeekOrigin, Option<TypedExpr>), Diagnostic> {
        if position.ty == Type::Integer {
            return Ok((SeekOrigin::Start, Some(position)));
        }
        let invalid = || {
            self.reject(
            "EXN-TYPE",
            "file.position requires an integer, :bof, :cur, :eof, or an origin and integer offset",
            &position.span,
        )
        };
        let (base, offset) = match position.kind {
            ExprKind::Atom(base) => (base, None),
            ExprKind::Tuple(items) => {
                let [origin, offset] = <[_; 2]>::try_from(items).map_err(|_| invalid())?;
                let ExprKind::Atom(base) = origin.kind else {
                    return Err(invalid());
                };
                if offset.ty != Type::Integer {
                    return Err(invalid());
                }
                (base, Some(offset))
            }
            _ => return Err(invalid()),
        };
        let origin = match base.as_str() {
            "bof" => SeekOrigin::Start,
            "cur" => SeekOrigin::Current,
            "eof" => SeekOrigin::End,
            _ => return Err(invalid()),
        };
        Ok((origin, offset))
    }
}
