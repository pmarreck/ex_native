use super::{Analyzer, ChardataMode, Diagnostic, ExprKind, Shape, Type, TypedExpr};
use crate::analysis::Capability;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Filename {
    Component(FilenameComponent),
    Type,
    Relative,
    Join(bool),
    JoinMany(bool),
    PathChardata(PathChardata),
    AbsoluteName { public: bool },
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum FilenameComponent {
    Basename(bool),
    Dirname,
    Extension,
    Rootname(bool),
    Split,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PathChardata {
    Type,
    Relative,
    Join,
    JoinMany,
}

impl Analyzer<'_> {
    pub(super) fn lower_filename(
        &mut self,
        operation: Filename,
        path: bool,
        mut args: impl Iterator<Item = TypedExpr>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let adapter = operation.name(path);
        if matches!(operation, Filename::AbsoluteName { .. }) {
            self.record_capability(Capability::FILENAME_ABSOLUTE_NAME, adapter);
        }
        if matches!(operation, Filename::JoinMany(_)) {
            let parts = args.next().expect("resolved filename join arity");
            match self.shapes.list_element(parts.ty) {
                Some(None | Some(Type::Binary)) => {}
                _ if path && self.is_path_list(parts.ty) => {
                    self.record_capability(Capability::TYPED_LIST, adapter);
                    return Ok(self.path_chardata_call(
                        PathChardata::JoinMany,
                        vec![parts],
                        adapter,
                    ));
                }
                _ => {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native filename join requires a proper list of binary paths",
                        &parts.span,
                    ));
                }
            }
            self.record_capability(Capability::TYPED_LIST, adapter);
            self.record_capability(Capability::FILENAME_JOIN_LIST, adapter);
            return Ok((Type::Binary, ExprKind::Filename(operation, vec![parts])));
        }
        let chardata = match (path, operation) {
            (true, Filename::Type) => Some(PathChardata::Type),
            (true, Filename::Relative) => Some(PathChardata::Relative),
            (true, Filename::Join(true)) => Some(PathChardata::Join),
            _ => None,
        };
        let args: Vec<_> = args.collect();
        if let Some(chardata) = chardata
            && args.iter().any(|argument| !argument.ty.is_binary())
        {
            for argument in &args {
                if !self.is_path_argument(argument.ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "native Path operation requires a binary or character data list",
                        &argument.span,
                    ));
                }
            }
            return Ok(self.path_chardata_call(chardata, args, adapter));
        }
        if let Filename::Component(part) = operation
            && path
            && args.iter().any(|argument| {
                let ty = argument.ty;
                !ty.is_binary()
                    && (args.len() == 2
                        || !self.shapes.is_list_domain(ty)
                        || !self.shapes.is_chardata(ty))
            })
            && args
                .iter()
                .all(|argument| self.is_path_argument(argument.ty))
        {
            self.record_capability(Capability::FILENAME_CHARDATA, adapter);
            let result = self.filename_component_type(part);
            return Ok((result, ExprKind::Filename(operation, args)));
        }
        let arguments = args
            .into_iter()
            .map(|argument| {
                if argument.ty.is_binary() {
                    Ok(argument)
                } else if path {
                    self.chardata_value(argument, ChardataMode::Binary)
                } else {
                    Err(self.reject(
                        "EXN-TYPE",
                        "native filename operation requires a binary path",
                        &argument.span,
                    ))
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        let result = match operation {
            Filename::Component(part) => self.filename_component_type(part),
            Filename::Type => Type::ATOM,
            _ => Type::Binary,
        };
        Ok((result, ExprKind::Filename(operation, arguments)))
    }

    fn filename_component_type(&mut self, part: FilenameComponent) -> Type {
        if part == FilenameComponent::Split {
            self.shapes.list(Some(Type::Binary))
        } else {
            Type::Binary
        }
    }

    fn is_path_list(&self, ty: Type) -> bool {
        self.shapes.alternatives(&ty).iter().all(|&member| {
            member.is_binary_list()
                || matches!(
                    self.shapes.get(member),
                    Some(Shape::List(_) | Shape::ListPrefix { .. } | Shape::RecursiveList(_))
                )
        })
    }

    fn is_path_argument(&self, ty: Type) -> bool {
        self.shapes.alternatives(&ty).iter().all(|&member| {
            member.is_binary()
                || self.is_path_list(member)
                || matches!(
                    self.shapes.get(member),
                    Some(Shape::ImproperCons { .. } | Shape::ImproperList { .. })
                )
        })
    }

    fn path_chardata_call(
        &mut self,
        operation: PathChardata,
        arguments: Vec<TypedExpr>,
        adapter: &'static str,
    ) -> (Type, ExprKind) {
        self.record_capability(Capability::FILENAME_CHARDATA, adapter);
        let result = if operation == PathChardata::Type {
            Type::ATOM
        } else {
            Type::Binary
        };
        (
            result,
            ExprKind::Filename(Filename::PathChardata(operation), arguments),
        )
    }
}

impl Filename {
    pub(super) fn resolve(function: &str, arity: usize, path: bool) -> Option<Self> {
        if let Some(part) = FilenameComponent::resolve(function, arity, path) {
            return Some(Self::Component(part));
        }
        match (function, arity) {
            ("pathtype", 1) if !path => Some(Self::Type),
            ("type", 1) if path => Some(Self::Type),
            ("relative", 1) if path => Some(Self::Relative),
            ("join", 2) => Some(Self::Join(path)),
            ("join", 1) => Some(Self::JoinMany(path)),
            _ => None,
        }
    }

    pub(super) fn name(self, path: bool) -> &'static str {
        match (self, path) {
            (Self::Component(part), _) => part.name(path),
            (Self::Type, false) => "filename.pathtype/1",
            (Self::Type, true) => "Path.type/1",
            (Self::Relative, _) => "Path.relative/1",
            (Self::Join(false), _) => "filename.join/2",
            (Self::Join(true), _) => "Path.join/2",
            (Self::JoinMany(false), _) => "filename.join/1",
            (Self::JoinMany(true), _) => "Path.join/1",
            (Self::PathChardata(PathChardata::Type), _) => "Path.type/1",
            (Self::PathChardata(PathChardata::Relative), _) => "Path.relative/1",
            (Self::PathChardata(PathChardata::Join), _) => "Path.join/2",
            (Self::PathChardata(PathChardata::JoinMany), _) => "Path.join/1",
            (Self::AbsoluteName { public: true }, _) => "exnative_bif.path_absolute_name/2",
            (Self::AbsoluteName { public: false }, _) => "exnative_bif.filename_absolute_name/2",
        }
    }

    pub(crate) fn projects_path_terms(self, arguments: &[TypedExpr]) -> bool {
        match self {
            Self::Component(_) => arguments.iter().any(|argument| !argument.ty.is_binary()),
            Self::PathChardata(_) => true,
            _ => false,
        }
    }

    pub(super) fn converts_path_terms(self, arguments: &[TypedExpr]) -> bool {
        self.projects_path_terms(arguments) && self != Self::PathChardata(PathChardata::Type)
    }
}

impl FilenameComponent {
    fn resolve(function: &str, arity: usize, path: bool) -> Option<Self> {
        match (function, arity) {
            ("basename", 1 | 2) => Some(Self::Basename(arity == 2)),
            ("dirname", 1) => Some(Self::Dirname),
            ("extension", 1) if !path => Some(Self::Extension),
            ("extname", 1) if path => Some(Self::Extension),
            ("rootname", 1 | 2) => Some(Self::Rootname(arity == 2)),
            ("split", 1) => Some(Self::Split),
            _ => None,
        }
    }

    fn name(self, path: bool) -> &'static str {
        match (self, path) {
            (Self::Basename(false), false) => "filename.basename/1",
            (Self::Basename(true), false) => "filename.basename/2",
            (Self::Dirname, false) => "filename.dirname/1",
            (Self::Extension, false) => "filename.extension/1",
            (Self::Rootname(false), false) => "filename.rootname/1",
            (Self::Rootname(true), false) => "filename.rootname/2",
            (Self::Split, false) => "filename.split/1",
            (Self::Basename(false), true) => "Path.basename/1",
            (Self::Basename(true), true) => "Path.basename/2",
            (Self::Dirname, true) => "Path.dirname/1",
            (Self::Extension, true) => "Path.extname/1",
            (Self::Rootname(false), true) => "Path.rootname/1",
            (Self::Rootname(true), true) => "Path.rootname/2",
            (Self::Split, true) => "Path.split/1",
        }
    }
}
