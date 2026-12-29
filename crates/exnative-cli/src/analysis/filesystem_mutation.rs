use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::Diagnostic;

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum FilesystemMutation {
    MakeDirectory,
    RemoveDirectory,
    RemoveFile,
    RemoveWritableFile,
    SetWorkingDirectory,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum FilesystemPairOperation {
    HardLink,
    SymbolicLink,
    Rename,
}

impl FilesystemPairOperation {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::HardLink => "file.make_link/2",
            Self::SymbolicLink => "file.make_symlink/2",
            Self::Rename => "file.rename/2",
        }
    }

    pub(crate) fn runtime_call(self) -> &'static str {
        match self {
            Self::HardLink => "create_local_link(_existing.as_bytes(), _new.as_bytes(), false)",
            Self::SymbolicLink => "create_local_link(_existing.as_bytes(), _new.as_bytes(), true)",
            Self::Rename => "rename_local_file(_existing.as_bytes(), _new.as_bytes())",
        }
    }
}

impl FilesystemMutation {
    pub(super) fn resolve(module: &str, name: &str, arity: usize) -> Option<Self> {
        Some(match (module, name, arity) {
            ("file", "make_dir", 1) => Self::MakeDirectory,
            ("file", "del_dir", 1) => Self::RemoveDirectory,
            ("file", "delete", 1) => Self::RemoveFile,
            ("exnative_bif", "delete_writable_file", 1) => Self::RemoveWritableFile,
            ("file", "set_cwd", 1) => Self::SetWorkingDirectory,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::MakeDirectory => "file.make_dir/1",
            Self::RemoveDirectory => "file.del_dir/1",
            Self::RemoveFile => "file.delete/1",
            Self::RemoveWritableFile => "exnative_bif.delete_writable_file/1",
            Self::SetWorkingDirectory => "file.set_cwd/1",
        }
    }

    pub(crate) fn runtime_call(self) -> &'static str {
        match self {
            Self::MakeDirectory => "make_local_directory(_path.as_bytes())",
            Self::RemoveDirectory => "remove_local_directory(_path.as_bytes())",
            Self::RemoveFile => "remove_local_file(_path.as_bytes(), false)",
            Self::RemoveWritableFile => "remove_local_file(_path.as_bytes(), true)",
            Self::SetWorkingDirectory => "set_local_current_directory(_path.as_bytes())",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn copy_file(
        &mut self,
        source: TypedExpr,
        destination: TypedExpr,
        limit: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        for path in [&source, &destination] {
            if !path.ty.is_binary() {
                return Err(self.reject(
                    "EXN-TYPE",
                    "native file copying requires binary paths",
                    &path.span,
                ));
            }
        }
        let ok = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::Integer], "ok");
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([ok, error]),
            ExprKind::CopyFile {
                paths: Box::new([source, destination]),
                limit: limit.map(Box::new),
                ok,
                error,
            },
        ))
    }

    pub(super) fn file_type_info(
        &mut self,
        follow: bool,
        path: TypedExpr,
        options: Option<TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !path.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native file type information requires a binary path",
                &path.span,
            ));
        }
        if let Some(options) = &options
            && !self.shapes.alternatives(&options.ty).iter().all(|&member| {
                matches!(
                    self.shapes.list_element(member),
                    Some(None | Some(Type::Atom(_)))
                )
            })
        {
            return Err(self.reject(
                "EXN-TYPE",
                "native file type options require a proper list of atoms",
                &options.span,
            ));
        }
        let ok = self.shapes.tagged_tuple(vec![Type::ATOM, Type::ATOM], "ok");
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([ok, error]),
            ExprKind::FileTypeInfo {
                follow,
                path: Box::new(path),
                options: options.map(Box::new),
                ok,
                error,
            },
        ))
    }

    pub(super) fn read_link(&mut self, path: TypedExpr) -> Result<(Type, ExprKind), Diagnostic> {
        if !path.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native file:read_link requires a binary path",
                &path.span,
            ));
        }
        self.record_capability(Capability::TYPED_LIST, "file.read_link/1");
        let link = self.shapes.list(Some(Type::Integer));
        let ok = self.shapes.tagged_tuple(vec![Type::ATOM, link], "ok");
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([ok, error]),
            ExprKind::ReadFileLink {
                path: Box::new(path),
                ok,
                error,
            },
        ))
    }

    pub(super) fn filesystem_pair_operation(
        &mut self,
        operation: FilesystemPairOperation,
        paths: [TypedExpr; 2],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        for path in &paths {
            if !path.ty.is_binary() {
                return Err(self.reject(
                    "EXN-TYPE",
                    "native file operations on two paths require binary paths",
                    &path.span,
                ));
            }
        }
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([Type::ATOM, error]),
            ExprKind::FilesystemPairOperation {
                paths: Box::new(paths),
                operation,
                error,
            },
        ))
    }

    pub(super) fn filesystem_mutation(
        &mut self,
        operation: FilesystemMutation,
        path: TypedExpr,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if !path.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native file mutation requires a binary path",
                &path.span,
            ));
        }
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([Type::ATOM, error]),
            ExprKind::FilesystemMutation {
                operation,
                path: Box::new(path),
                error,
            },
        ))
    }

    pub(super) fn write_binary_file(
        &mut self,
        mut args: impl Iterator<Item = TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let [path, bytes, modes, public] =
            std::array::from_fn(|_| args.next().expect("resolved write arity"));
        if !path.ty.is_binary() || !bytes.ty.is_binary() {
            return Err(self.reject(
                "EXN-TYPE",
                "native file write requires a binary path and payload",
                &path.span,
            ));
        }
        if !self.shapes.alternatives(&modes.ty).iter().all(|&member| {
            matches!(
                self.shapes.list_element(member),
                Some(None | Some(Type::Atom(_)))
            )
        }) {
            return Err(self.reject(
                "EXN-TYPE",
                "native file write modes require a proper list of atoms",
                &modes.span,
            ));
        }
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([Type::ATOM, error]),
            ExprKind::WriteBinaryFile {
                operands: Box::new([path, bytes, modes, public]),
                error,
            },
        ))
    }
}
