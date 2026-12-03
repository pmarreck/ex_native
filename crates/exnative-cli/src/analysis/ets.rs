use super::{Analyzer, ExprKind, Shape, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum EtsOperation {
    New,
    Insert,
    InsertNew,
    Lookup,
    LookupElement,
    Member,
    Take,
    Delete,
    DeleteObject,
    MatchDelete,
    Select,
    SelectMany,
    SelectCount,
    SelectDelete,
    Info,
}

impl EtsOperation {
    pub(super) fn resolve(function: &str, arity: usize) -> Option<Self> {
        match (function, arity) {
            ("new", 2) => Some(Self::New),
            ("insert", 2) => Some(Self::Insert),
            ("insert_new", 2) => Some(Self::InsertNew),
            ("lookup", 2) => Some(Self::Lookup),
            ("lookup_element", 3) => Some(Self::LookupElement),
            ("member", 2) => Some(Self::Member),
            ("take", 2) => Some(Self::Take),
            ("delete", 2) => Some(Self::Delete),
            ("delete_object", 2) => Some(Self::DeleteObject),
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
            Self::LookupElement => "ets.lookup_element/3",
            Self::Member => "ets.member/2",
            Self::Take => "ets.take/2",
            Self::Delete => "ets.delete/2",
            Self::DeleteObject => "ets.delete_object/2",
            Self::MatchDelete => "ets.match_delete/2",
            Self::Select | Self::SelectMany => "ets.select/2",
            Self::SelectCount => "ets.select_count/2",
            Self::SelectDelete => "ets.select_delete/2",
            Self::Info => "ets.info/2",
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
        self.record_capability("ets", operation.name());
        let reference = self.shapes.actor_reference();
        let mut rows = Vec::new();
        let mut element = None;
        let mut projection = None;
        let result = match operation {
            EtsOperation::SelectMany => unreachable!("multi-table selects have an inferred result"),
            EtsOperation::New => {
                if args[0].ty != Type::Atom {
                    return Err(self.reject("EXN-TYPE", "ETS table name must be an atom", span));
                }
                self.record_capability("ets-ordered-keys", operation.name());
                match self.ets_named_table(&args[1]) {
                    Some(true) => Type::Atom,
                    Some(false) => reference,
                    None => self.shapes.union([Type::Atom, reference]),
                }
            }
            EtsOperation::Insert | EtsOperation::InsertNew => {
                for &operand in self.shapes.alternatives(&args[1].ty) {
                    match self.shapes.list_element(operand) {
                        Some(Some(row)) => rows.extend(self.shapes.alternatives(&row)),
                        Some(None) => {}
                        None => rows.push(operand),
                    }
                }
                self.validate_ets_rows(&rows, &args[1].span)?;
                Type::Atom
            }
            EtsOperation::Lookup
            | EtsOperation::Take
            | EtsOperation::Member
            | EtsOperation::Delete
            | EtsOperation::LookupElement => {
                if !self.shapes.is_ets_term(args[1].ty) {
                    return Err(self.reject(
                        "EXN-TYPE",
                        "ETS key requires an encodable term",
                        &args[1].span,
                    ));
                }
                match operation {
                    EtsOperation::Lookup | EtsOperation::Take => self.shapes.list(self.ets_row),
                    EtsOperation::LookupElement => {
                        element = self.ets_lookup_element(&args[2]);
                        element.map_or(Type::Atom, |(value, list)| self.shapes.union([value, list]))
                    }
                    _ => Type::Atom,
                }
            }
            EtsOperation::DeleteObject => {
                self.validate_ets_rows(self.shapes.alternatives(&args[1].ty), &args[1].span)?;
                Type::Atom
            }
            EtsOperation::MatchDelete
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
                self.record_capability("ets-pattern", operation.name());
                if operation == EtsOperation::MatchDelete {
                    Type::Atom
                } else {
                    self.record_capability("ets-match-spec", operation.name());
                    if operation == EtsOperation::Select {
                        projection = self.ets_projection_type(&args[1]);
                        if projection.is_some() {
                            self.record_capability("ets-select-projection", operation.name());
                        }
                        self.shapes.list(projection.or(self.ets_row))
                    } else {
                        Type::Integer
                    }
                }
            }
            EtsOperation::Info => match &args[1].kind {
                ExprKind::Atom(name) if name == "size" => {
                    self.shapes.union([Type::Atom, Type::Integer])
                }
                ExprKind::Atom(name) if name == "owner" => {
                    let pid = self.shapes.actor_pid();
                    self.shapes.union([Type::Atom, pid])
                }
                ExprKind::Atom(_) => {
                    return Err(self.reject(
                        "EXN-UNSUPPORTED",
                        "ETS info supports :size and :owner",
                        &args[1].span,
                    ));
                }
                _ => {
                    let pid = self.shapes.actor_pid();
                    self.shapes.union([Type::Atom, Type::Integer, pid])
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
                dynamic_atom |= self.shapes.alternatives(&item.ty).contains(&Type::Atom);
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
                .contains(&Type::Integer) =>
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
