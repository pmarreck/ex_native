use super::{Analyzer, ExprKind, Shape, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum EtsOperation {
    New,
    Insert,
    InsertNew,
    Lookup,
    LookupElement {
        with_default: bool,
    },
    Member,
    Take,
    DeleteTable,
    Delete,
    DeleteObject,
    Match,
    MatchObject,
    MatchDelete,
    Select,
    SelectMany,
    SelectCount,
    SelectDelete,
    Info,
    /// `case :ets.info(table)`, where only `:undefined` matters.
    Exists,
}

impl EtsOperation {
    pub(super) fn resolve(function: &str, arity: usize) -> Option<Self> {
        match (function, arity) {
            ("new", 2) => Some(Self::New),
            ("insert", 2) => Some(Self::Insert),
            ("insert_new", 2) => Some(Self::InsertNew),
            ("lookup", 2) => Some(Self::Lookup),
            ("lookup_element", 3 | 4) => Some(Self::LookupElement {
                with_default: arity == 4,
            }),
            ("member", 2) => Some(Self::Member),
            ("take", 2) => Some(Self::Take),
            ("delete", 1) => Some(Self::DeleteTable),
            ("delete", 2) => Some(Self::Delete),
            ("delete_object", 2) => Some(Self::DeleteObject),
            ("match", 2) => Some(Self::Match),
            ("match_object", 2) => Some(Self::MatchObject),
            ("match_delete", 2) => Some(Self::MatchDelete),
            ("select", 2) => Some(Self::Select),
            ("select_count", 2) => Some(Self::SelectCount),
            ("select_delete", 2) => Some(Self::SelectDelete),
            ("info", 2) => Some(Self::Info),
            _ => None,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::New => "ets.new/2",
            Self::Insert => "ets.insert/2",
            Self::InsertNew => "ets.insert_new/2",
            Self::Lookup => "ets.lookup/2",
            Self::LookupElement {
                with_default: false,
            } => "ets.lookup_element/3",
            Self::LookupElement { with_default: true } => "ets.lookup_element/4",
            Self::Member => "ets.member/2",
            Self::Take => "ets.take/2",
            Self::DeleteTable => "ets.delete/1",
            Self::Delete => "ets.delete/2",
            Self::DeleteObject => "ets.delete_object/2",
            Self::Match => "ets.match/2",
            Self::MatchObject => "ets.match_object/2",
            Self::MatchDelete => "ets.match_delete/2",
            Self::Select | Self::SelectMany => "ets.select/2",
            Self::SelectCount => "ets.select_count/2",
            Self::SelectDelete => "ets.select_delete/2",
            Self::Info => "ets.info/2",
            Self::Exists => "ets.info/1",
        }
    }
}

pub struct EtsCall {
    pub operation: EtsOperation,
    pub args: Vec<TypedExpr>,
    pub rows: Vec<Type>,
    pub reference: Type,
    pub element: Option<(Type, Type)>,
    pub projection: Option<Type>,
}

impl Analyzer<'_> {
    pub(super) fn lower_ets(
        &mut self,
        operation: EtsOperation,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.record_capability(Capability::ETS, operation.name());
        if operation == EtsOperation::Match {
            return self.lower_ets_match(args, span);
        }
        let reference = self.shapes.actor_reference();
        let mut rows = Vec::new();
        let mut element = None;
        let mut projection = None;
        let result = match operation {
            EtsOperation::SelectMany => unreachable!("multi-table selects have an inferred result"),
            EtsOperation::Match => unreachable!("match has an inferred binding layout"),
            EtsOperation::New => {
                if !args[0].ty.is_atom() {
                    return Err(self.reject("EXN-TYPE", "ETS table name must be an atom", span));
                }
                self.record_capability(Capability::ETS_ORDERED_KEYS, operation.name());
                match self.ets_named_table(&args[1]) {
                    Some(true) => Type::ATOM,
                    Some(false) => reference,
                    None => self.shapes.union([Type::ATOM, reference]),
                }
            }
            EtsOperation::Insert | EtsOperation::InsertNew => {
                self.record_capability(Capability::ETS_PATTERN, operation.name());
                for &operand in self.shapes.alternatives(&args[1].ty) {
                    match self.shapes.list_element(operand) {
                        Some(Some(row)) => rows.extend(self.shapes.alternatives(&row)),
                        Some(None) => {}
                        None => rows.push(operand),
                    }
                }
                self.validate_ets_rows(&rows, &args[1].span)?;
                Type::ATOM
            }
            EtsOperation::DeleteTable => Type::ATOM,
            EtsOperation::Lookup
            | EtsOperation::Take
            | EtsOperation::Member
            | EtsOperation::Delete
            | EtsOperation::LookupElement { .. } => {
                if !self.shapes.is_ets_term(args[1].ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "ETS key requires an encodable term",
                        &args[1].span,
                    ));
                }
                match operation {
                    EtsOperation::Lookup | EtsOperation::Take => self.shapes.list(self.ets_row),
                    EtsOperation::LookupElement { with_default } => {
                        element = self.ets_lookup_element(&args[2]);
                        let default = with_default.then(|| args[3].ty);
                        match element {
                            Some((value, list)) => {
                                self.shapes.union([value, list].into_iter().chain(default))
                            }
                            None => default.unwrap_or(Type::ATOM),
                        }
                    }
                    _ => Type::ATOM,
                }
            }
            EtsOperation::DeleteObject => {
                self.record_capability(Capability::ETS_PATTERN, operation.name());
                self.validate_ets_rows(self.shapes.alternatives(&args[1].ty), &args[1].span)?;
                Type::ATOM
            }
            EtsOperation::MatchDelete
            | EtsOperation::MatchObject
            | EtsOperation::Select
            | EtsOperation::SelectCount
            | EtsOperation::SelectDelete => {
                if !self.shapes.is_ets_term(args[1].ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "ETS pattern requires an encodable term",
                        &args[1].span,
                    ));
                }
                self.record_capability(Capability::ETS_PATTERN, operation.name());
                if operation == EtsOperation::MatchObject {
                    self.shapes.list(self.ets_row)
                } else if operation == EtsOperation::MatchDelete {
                    Type::ATOM
                } else {
                    self.record_capability(Capability::ETS_MATCH_SPEC, operation.name());
                    if operation == EtsOperation::Select {
                        projection = self.ets_projection_type(&args[1]);
                        if projection.is_some() {
                            self.record_capability(
                                Capability::ETS_SELECT_PROJECTION,
                                operation.name(),
                            );
                        }
                        self.shapes.list(projection.or(self.ets_row))
                    } else {
                        Type::Integer
                    }
                }
            }
            EtsOperation::Exists => Type::ATOM,
            EtsOperation::Info => match &args[1].kind {
                ExprKind::Atom(name) if name == "name" => Type::ATOM,
                ExprKind::Atom(name) if matches!(name.as_str(), "size" | "keypos") => {
                    self.shapes.union([Type::ATOM, Type::Integer])
                }
                ExprKind::Atom(name) if name == "owner" => {
                    let pid = self.shapes.actor_pid();
                    self.shapes.union([Type::ATOM, pid])
                }
                ExprKind::Atom(_) => {
                    return Err(self.reject(
                        "EXN-UNSUPPORTED",
                        "ETS info supports :name, :size, :keypos and :owner",
                        &args[1].span,
                    ));
                }
                _ => {
                    let pid = self.shapes.actor_pid();
                    self.shapes.union([Type::ATOM, Type::Integer, pid])
                }
            },
        };
        Ok((
            result,
            ExprKind::Ets(EtsCall {
                operation,
                args,
                rows,
                reference,
                element,
                projection,
            }),
        ))
    }

    fn lower_ets_match(
        &mut self,
        mut args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let head = args.pop().expect("resolved ETS match pattern");
        if !self.shapes.is_ets_term(head.ty) {
            return Err(self.reject(
                "EXN-TYPE",
                "ETS pattern requires an encodable term",
                &head.span,
            ));
        }
        let expression = |id: &str, ty, kind| TypedExpr {
            id: format!("{}.match.{id}", args[0].id),
            span: span.clone(),
            ty,
            kind,
        };
        let empty = self.shapes.list(None);
        let guards = expression(
            "guards",
            empty,
            ExprKind::List {
                items: Vec::new(),
                tail: None,
            },
        );
        let bindings = expression(
            "bindings",
            self.shapes.atom("$$"),
            ExprKind::Atom("$$".into()),
        );
        let atoms = self.shapes.list(Some(Type::ATOM));
        let body = expression(
            "body",
            atoms,
            ExprKind::List {
                items: vec![bindings],
                tail: None,
            },
        );
        let clause_type = self.shapes.tuple(vec![head.ty, guards.ty, body.ty]);
        let clause = expression(
            "clause",
            clause_type,
            ExprKind::Tuple(vec![head, guards, body]),
        );
        let clauses = self.shapes.list(Some(clause_type));
        let spec = expression(
            "spec",
            clauses,
            ExprKind::List {
                items: vec![clause],
                tail: None,
            },
        );
        let projection = if self.ets_row.is_some() {
            self.ets_projection_type(&spec).ok_or_else(|| {
                self.reject(
                    "EXN-TYPE",
                    "ETS match requires an inferable binding layout",
                    span,
                )
            })?
        } else {
            empty
        };
        args.push(spec);
        self.record_capability(Capability::ETS_MATCH_SPEC, EtsOperation::Match.name());
        self.record_capability(
            Capability::ETS_SELECT_PROJECTION,
            EtsOperation::Match.name(),
        );
        let reference = self.shapes.actor_reference();
        Ok((
            self.shapes.list(Some(projection)),
            ExprKind::Ets(EtsCall {
                operation: EtsOperation::Match,
                args,
                rows: Vec::new(),
                reference,
                element: None,
                projection: Some(projection),
            }),
        ))
    }

    fn ets_named_table(&self, options: &TypedExpr) -> Option<bool> {
        let ExprKind::List { items, tail: None } = &options.kind else {
            return None;
        };
        let mut dynamic_atom = false;
        for item in items {
            if let ExprKind::Atom(name) = &item.kind {
                if name == "named_table" {
                    return Some(true);
                }
            } else {
                dynamic_atom |= self
                    .shapes
                    .alternatives(&item.ty)
                    .iter()
                    .any(|member| member.is_atom());
            }
        }
        (!dynamic_atom).then_some(false)
    }

    fn validate_ets_rows(&self, rows: &[Type], span: &Span) -> Result<(), Diagnostic> {
        if rows.iter().any(|&row| {
            !matches!(self.shapes.get(row), Some(Shape::Tuple(fields)) if !fields.is_empty())
                || !self.shapes.is_ets_term(row)
                || !self.shapes.is_sendable(row)
        }) {
            return Err(self.reject(
                "EXN-TYPE",
                "ETS objects must be typed tuples containing encodable terms",
                span,
            ));
        }
        Ok(())
    }

    fn ets_lookup_element(&mut self, position: &TypedExpr) -> Option<(Type, Type)> {
        let row = self.ets_row?;
        let known = match position.kind {
            ExprKind::Integer(value) => Some(usize::try_from(value).ok()?.checked_sub(1)?),
            _ if self
                .shapes
                .alternatives(&position.ty)
                .iter()
                .any(|ty| ty.is_integer()) =>
            {
                None
            }
            _ => return None,
        };
        let mut types = Vec::new();
        for &row in self.shapes.alternatives(&row) {
            let Some(Shape::Tuple(fields)) = self.shapes.get(row) else {
                unreachable!("ETS object layouts are tuples");
            };
            if let Some(known) = known {
                types.extend(fields.get(known));
            } else {
                types.extend(fields);
            }
        }
        if types.is_empty() {
            return None;
        }
        let value = self.shapes.union(types);
        Some((value, self.shapes.list(Some(value))))
    }
}
