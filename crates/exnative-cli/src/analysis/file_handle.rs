use super::{Analyzer, ExprKind, FunctionId, Shape, Target, Type, TypedExpr};
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum FileHandleOp {
    Open,
    CookedDescriptor,
    Close,
    Read,
    ReadLine,
    ReadUtf8,
    Write,
    Pread,
    Position,
    CheckOwner,
}

impl FileHandleOp {
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "file.open/2",
            Self::CookedDescriptor => "exnative_bif.cooked_file_descriptor/2",
            Self::Close => "file.close/1",
            Self::Read => "file.read/2",
            Self::ReadLine => "file.read_line/1",
            Self::ReadUtf8 => "exnative_bif.cooked_file_read_utf8/2",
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
    pub mode_list: Option<Type>,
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

        if operation == Open && !has_raw_mode(&arguments[1]) {
            if self.target != Target::Actor {
                return Err(self.actor_error("cooked file.open/2", &arguments[0].span));
            }
            return self.cooked_file_call("open", arguments);
        }
        if matches!(operation, Close | Position | Pread)
            && !self
                .shapes
                .alternatives(&arguments[0].ty)
                .iter()
                .any(|&variant| matches!(self.shapes.get(variant), Some(Shape::RawFile { .. })))
        {
            let name = match operation {
                Close => "close",
                Position => "position",
                Pread => "pread",
                _ => unreachable!(),
            };
            return self.cooked_file_call(name, arguments);
        }
        let mut modes = Vec::new();
        let mut mode_list = None;
        let mut seek = None;
        let binary;
        let success = match operation {
            Open | CookedDescriptor => {
                if arguments[0].ty != Type::Binary {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "file.open requires a binary path",
                        &arguments[0].span,
                    ));
                }
                if operation == Open {
                    modes = self.raw_file_modes(arguments.pop().unwrap())?;
                    binary = modes.iter().any(|atom| atom == "binary")
                        && !modes.iter().any(|atom| atom == "list");
                } else {
                    let options = &arguments[1];
                    if !self
                        .shapes
                        .alternatives(&options.ty)
                        .iter()
                        .all(|&variant| {
                            matches!(
                                self.shapes.list_element(variant),
                                Some(None | Some(Type::Atom))
                            )
                        })
                    {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "expected a proper list of cooked file flags",
                            &options.span,
                        ));
                    }
                    mode_list = Some(self.shapes.list(Some(Type::Atom)));
                    binary = true;
                }
                let descriptor = self.shapes.raw_file(binary);
                self.shapes.tagged_tuple(vec![Type::Atom, descriptor], "ok")
            }
            Close | Read | ReadLine | ReadUtf8 | Write | Pread | Position | CheckOwner => {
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
                    Read | ReadLine | ReadUtf8 | Pread => {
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
                    Open | CookedDescriptor => unreachable!("handle creation was already checked"),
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
        if matches!(operation, Read | ReadLine | ReadUtf8 | Pread) {
            results.push(Type::Atom);
        }
        Ok((
            self.shapes.union(results),
            ExprKind::FileHandle(FileHandleCall {
                operation,
                arguments,
                modes,
                mode_list,
                binary,
                seek,
                success,
                error,
            }),
        ))
    }

    fn cooked_file_call(
        &mut self,
        name: &str,
        arguments: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let helper = FunctionId::new("ExNative.Native.CookedFile", name, arguments.len());
        let span = arguments[0].span.clone();
        self.lower_call(helper, None, arguments, &span)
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

fn has_raw_mode(options: &TypedExpr) -> bool {
    matches!(&options.kind, ExprKind::List { items, .. }
        if items.iter().any(|item| matches!(&item.kind, ExprKind::Atom(mode) if mode == "raw")))
}
