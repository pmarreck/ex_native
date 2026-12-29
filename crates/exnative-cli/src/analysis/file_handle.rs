use super::pattern::{CaseClause, MatchCheck, MatchFailure, MatchStep};
use super::{Analyzer, ExprKind, FunctionId, Shape, Target, Type, TypePredicate, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum FileHandleOp {
    Open,
    CookedDescriptor,
    BinaryDescriptor,
    ListDescriptor,
    Close,
    Sync { data_only: bool },
    Read,
    ReadLine,
    ReadUtf8,
    Write,
    Pread,
    Position,
    CheckOwner,
}

impl FileHandleOp {
    pub(super) fn can_report_wrong_owner(self) -> bool {
        !matches!(
            self,
            Self::Open | Self::CookedDescriptor | Self::ListDescriptor
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "file.open/2",
            Self::CookedDescriptor => "exnative_bif.cooked_file_descriptor/3",
            Self::BinaryDescriptor => "exnative_bif.raw_binary_file_descriptor/3",
            Self::ListDescriptor => "exnative_bif.raw_list_file_descriptor/3",
            Self::Close => "file.close/1",
            Self::Sync { data_only: false } => "file.sync/1",
            Self::Sync { data_only: true } => "file.datasync/1",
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
    RuntimeAtom,
    RuntimeTuple,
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
    pub(super) fn lower_public_file_open(
        &mut self,
        bang: bool,
        mut arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let has_callback = arguments.len() == 3
            || (arguments.len() == 2
                && self
                    .shapes
                    .alternatives(&arguments[1].ty)
                    .iter()
                    .all(|&ty| TypePredicate::Function.result_for(ty, &self.shapes) == Some(true)));
        let callback = has_callback.then(|| arguments.pop().expect("public file callback"));
        if arguments.len() == 1 {
            arguments.push(TypedExpr {
                id: format!("{}.file_default_modes", arguments[0].id),
                span: span.clone(),
                ty: self.shapes.list(None),
                kind: ExprKind::List {
                    items: Vec::new(),
                    tail: None,
                },
            });
        }
        let options = &arguments[1];
        let backend = if has_file_mode(options, "raw") {
            let name = raw_opener(options, true);
            FunctionId::new("ExNative.Native.CookedFile", name, 2)
        } else if literal_cooked_modes(options) {
            if self.target != Target::Actor {
                return Err(self.actor_error("cooked File.open", span));
            }
            FunctionId::new("ExNative.Native.CookedFile", "open", 2)
        } else {
            FunctionId::new("file", "open", 2)
        };
        arguments.push(callback.unwrap_or_else(|| TypedExpr {
            id: format!("{}.file_no_callback", arguments[0].id),
            span: span.clone(),
            ty: self.shapes.atom("nil"),
            kind: ExprKind::Atom("nil".into()),
        }));
        arguments.push(TypedExpr {
            id: format!("{}.file_opener", arguments[0].id),
            span: span.clone(),
            ty: self.shapes.function(backend, true),
            kind: ExprKind::FunctionRef,
        });
        let helper = if bang { "open!" } else { "open" };
        self.lower_call(
            FunctionId::new("ExNative.Native.FileOpen", helper, 4),
            None,
            arguments,
            span,
        )
    }

    pub(super) fn lower_file_handle(
        &mut self,
        operation: FileHandleOp,
        mut arguments: Vec<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        use FileHandleOp::*;

        if operation == Open && (!arguments[0].ty.is_binary() || !literal_raw_modes(&arguments[1]))
        {
            let options = &arguments[1];
            if has_file_mode(options, "raw") {
                return self.cooked_file_call(raw_opener(options, false), arguments);
            }
            if self.target != Target::Actor {
                return Err(self.actor_error("cooked file.open/2", &arguments[0].span));
            }
            let method = if literal_cooked_modes(&arguments[1]) {
                "open"
            } else {
                "open_dynamic"
            };
            return self.cooked_file_call(method, arguments);
        }
        if matches!(
            operation,
            Close | Sync { .. } | Read | ReadLine | Write | Position | Pread | CheckOwner
        ) {
            let alternatives = self.shapes.alternatives(&arguments[0].ty);
            let raw = alternatives
                .iter()
                .any(|&variant| self.is_raw_file(variant));
            if raw && alternatives.len() > 1 {
                let alternatives = alternatives.to_vec();
                return self.lower_file_variants(operation, arguments, alternatives);
            }
            if operation == Write && (!raw || !arguments[1].ty.is_binary()) {
                let helper = if raw {
                    "write_raw_device"
                } else {
                    "write_file_device"
                };
                let span = arguments[0].span.clone();
                return self.lower_call(
                    FunctionId::new("ExNative.Native.BinaryDevice", helper, 2),
                    None,
                    arguments,
                    &span,
                );
            }
            if !raw && operation != CheckOwner {
                if matches!(operation, Read | ReadLine) {
                    let name = if operation == Read {
                        "read"
                    } else {
                        "read_line"
                    };
                    let span = arguments[0].span.clone();
                    return self.lower_call(
                        FunctionId::new("file", name, arguments.len()),
                        None,
                        arguments,
                        &span,
                    );
                }
                let name = match operation {
                    Close => "close",
                    Sync { data_only: false } => "sync",
                    Sync { data_only: true } => "datasync",
                    Position => "position",
                    Pread => "pread",
                    _ => unreachable!(),
                };
                return self.cooked_file_call(name, arguments);
            }
        }
        let mut modes = Vec::new();
        let mut mode_list = None;
        let mut seek = None;
        let binary;
        let success = match operation {
            Open | CookedDescriptor | BinaryDescriptor | ListDescriptor => {
                if !arguments[0].ty.is_binary() {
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
                                Some(None | Some(Type::Atom(_)))
                            )
                        })
                    {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "expected a proper list of cooked file flags",
                            &options.span,
                        ));
                    }
                    mode_list = Some(self.shapes.list(Some(Type::ATOM)));
                    if !arguments[2].ty.is_integer() {
                        return Err(self.reject(
                            "EXN-TYPE",
                            "expected an integer file read-ahead size",
                            &arguments[2].span,
                        ));
                    }
                    binary = operation != ListDescriptor;
                }
                let descriptor = self.shapes.raw_file(binary);
                self.shapes.tagged_tuple(vec![Type::ATOM, descriptor], "ok")
            }
            Close
            | Sync { .. }
            | Read
            | ReadLine
            | ReadUtf8
            | Write
            | Pread
            | Position
            | CheckOwner => {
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
                            if !argument.ty.is_integer() {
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
                            self.record_capability(Capability::TYPED_LIST, operation.name());
                            self.shapes.list(Some(Type::Integer))
                        };
                        self.shapes.tagged_tuple(vec![Type::ATOM, data], "ok")
                    }
                    Write if !arguments[1].ty.is_binary() => {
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
                            .tagged_tuple(vec![Type::ATOM, Type::Integer], "ok")
                    }
                    Close | Sync { .. } | Write | CheckOwner => Type::ATOM,
                    Open | CookedDescriptor | BinaryDescriptor | ListDescriptor => {
                        unreachable!("handle creation was already checked")
                    }
                }
            }
        };
        self.record_capability(Capability::RAW_FILE, operation.name());
        if self.target == Target::Actor {
            self.record_capability(Capability::ACTOR_CONTEXT, operation.name());
        }
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        let mut results = vec![success];
        if operation != CheckOwner {
            results.push(error);
        }
        if matches!(operation, Read | ReadLine | ReadUtf8 | Pread) {
            results.push(Type::ATOM);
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

    pub(super) fn is_raw_file(&self, ty: Type) -> bool {
        matches!(self.shapes.get(ty), Some(Shape::RawFile { .. }))
    }

    fn lower_file_variants(
        &mut self,
        operation: FileHandleOp,
        arguments: Vec<TypedExpr>,
        alternatives: Vec<Type>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let projected = |index: usize, ty, steps| TypedExpr {
            id: format!("{}.file_argument", arguments[index].id),
            span: arguments[index].span.clone(),
            ty,
            kind: ExprKind::CaseValue {
                subject: index,
                steps,
            },
        };
        let mut clauses = Vec::with_capacity(alternatives.len());
        for (member, ty) in alternatives.into_iter().enumerate() {
            let inputs = std::iter::once(projected(0, ty, vec![MatchStep::Variant(0)]))
                .chain(
                    arguments
                        .iter()
                        .enumerate()
                        .skip(1)
                        .map(|(index, argument)| projected(index, argument.ty, Vec::new())),
                )
                .collect();
            let (result, kind) = self.lower_file_handle(operation, inputs)?;
            clauses.push(CaseClause {
                checks: vec![MatchCheck::Variant {
                    value: projected(0, arguments[0].ty, Vec::new()),
                    member,
                    id: 0,
                }],
                bindings: Vec::new(),
                guards: Vec::new(),
                body: TypedExpr {
                    id: format!("{}.file_variant.{member}", arguments[0].id),
                    span: arguments[0].span.clone(),
                    ty: result,
                    kind,
                },
            });
        }
        Ok(self.case_expression(arguments, clauses, true, MatchFailure::Unreachable))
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
                "compressed" | "compressed_one" | "delayed_write" | "ram" | "sync" | "directory"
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
        if position.ty.is_integer() {
            return Ok((SeekOrigin::Start, Some(position)));
        }
        if position.ty.is_atom() && !matches!(&position.kind, ExprKind::Atom(_)) {
            return Ok((SeekOrigin::RuntimeAtom, Some(position)));
        }
        if matches!(self.shapes.get(position.ty), Some(Shape::Tuple(fields)) if matches!(fields.as_slice(), [Type::Atom(_), Type::Integer]))
            && !matches!(&position.kind, ExprKind::Tuple(_))
        {
            return Ok((SeekOrigin::RuntimeTuple, Some(position)));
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
                if !offset.ty.is_integer() {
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

fn literal_raw_modes(options: &TypedExpr) -> bool {
    matches!(&options.kind, ExprKind::List { items, tail: None }
        if items.iter().all(|item| matches!(&item.kind, ExprKind::Atom(_))))
        && has_file_mode(options, "raw")
}

fn has_file_mode(options: &TypedExpr, name: &str) -> bool {
    matches!(&options.kind, ExprKind::List { items, .. }
        if items.iter().any(|item| matches!(&item.kind, ExprKind::Atom(mode) if mode == name)))
}

fn raw_opener(options: &TypedExpr, public: bool) -> &'static str {
    if !matches!(&options.kind, ExprKind::List { items, tail: None }
        if items.iter().all(|item| matches!(&item.kind, ExprKind::Atom(_) | ExprKind::Tuple(_))))
    {
        return "open_raw";
    }
    let public_binary =
        public && !has_file_mode(options, "charlist") && !has_file_mode(options, "char_list");
    if !has_file_mode(options, "list") && (has_file_mode(options, "binary") || public_binary) {
        "open_raw_binary"
    } else {
        "open_raw_list"
    }
}

fn literal_cooked_modes(options: &TypedExpr) -> bool {
    matches!(&options.kind, ExprKind::List { items, tail: None }
    if items.iter().all(|item| match &item.kind {
        ExprKind::Atom(mode) => mode != "raw",
        ExprKind::Tuple(_) => true,
        _ => false,
    }))
}
