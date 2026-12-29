use super::{
    BTreeSet, BitEncoding, BitOrder, Clause, ClauseHead, FunctionId, Pattern, PatternNode, Span,
    Type, TypedExpr,
};
use crate::analysis::Capability;
use crate::analysis::partial_arithmetic::ArithmeticFailure;

pub enum MatchCheck {
    Predicate(TypedExpr),
    AvailableModule(TypedExpr),
    BitExtent {
        value: TypedExpr,
        start: BitPosition,
        width: BitWidth,
        id: usize,
    },
    BitDecode {
        value: TypedExpr,
        start: BitPosition,
        decoder: BitDecoder,
        id: usize,
    },
    ListPrefix {
        value: TypedExpr,
        id: usize,
        len: usize,
        exact: bool,
    },
    ListFields {
        value: TypedExpr,
        members: Vec<(usize, Type, Option<Type>)>,
        element: Option<Type>,
        tail: Type,
        id: usize,
        len: usize,
        exact: bool,
    },
    ConsFields {
        value: TypedExpr,
        members: Vec<ConsPatternMember>,
        output: Vec<Type>,
        id: usize,
    },
    MapField {
        value: TypedExpr,
        key: TypedExpr,
        domain: Type,
        id: usize,
    },
    MapFields {
        value: TypedExpr,
        key: TypedExpr,
        members: Vec<(usize, MapFieldAccess)>,
        output: Type,
        id: usize,
    },
    Variant {
        value: TypedExpr,
        member: usize,
        id: usize,
    },
    Variants {
        value: TypedExpr,
        members: Vec<(usize, Type)>,
        output: Type,
        id: usize,
    },
    TupleFields {
        value: TypedExpr,
        members: Vec<(usize, Vec<Type>)>,
        output: Vec<Type>,
        id: usize,
    },
}

impl MatchCheck {
    pub fn expressions(&self) -> impl Iterator<Item = &TypedExpr> {
        let (value, key) = match self {
            Self::Predicate(value)
            | Self::AvailableModule(value)
            | Self::ListPrefix { value, .. }
            | Self::ListFields { value, .. }
            | Self::ConsFields { value, .. }
            | Self::TupleFields { value, .. }
            | Self::BitDecode { value, .. }
            | Self::Variant { value, .. }
            | Self::Variants { value, .. } => (value, None),
            Self::MapField { value, key, .. } | Self::MapFields { value, key, .. } => {
                (value, Some(key))
            }
            Self::BitExtent { value, width, .. } => (value, width.expression()),
        };
        std::iter::once(value)
            .chain(key)
            .chain(self.size_bindings().iter().map(|(_, value)| value))
    }

    pub fn size_bindings(&self) -> &[(u32, TypedExpr)] {
        match self {
            Self::BitExtent {
                width: BitWidth::Sized { bindings, .. },
                ..
            } => bindings,
            _ => &[],
        }
    }
}

pub struct ConsPatternMember {
    pub index: usize,
    pub layout: Type,
    pub heads: Vec<Type>,
    pub tail: Type,
}

pub enum MapFieldAccess {
    Map {
        domain: Type,
        storage: Type,
        field: Type,
    },
    Struct(Vec<(String, StructFieldAccess)>),
}

impl MapFieldAccess {
    pub(in crate::analysis) fn result_fields(&self, types: &mut Vec<Type>) {
        match self {
            Self::Map { field, .. } => types.push(*field),
            Self::Struct(entries) => types.extend(entries.iter().map(|(_, field)| field.ty())),
        }
    }
}

pub enum StructFieldAccess {
    Module(String),
    Field { index: usize, ty: Type },
}

impl StructFieldAccess {
    pub(super) fn ty(&self) -> Type {
        match self {
            Self::Module(_) => Type::ATOM,
            Self::Field { ty, .. } => *ty,
        }
    }
}

#[derive(Clone, Copy)]
pub enum BitPosition {
    Constant(usize),
    SegmentEnd(usize),
}

pub enum BitDecoder {
    Float {
        end: BitPosition,
        order: BitOrder,
    },
    Unicode {
        encoding: BitEncoding,
        order: BitOrder,
    },
}

pub enum BitWidth {
    Constant(usize),
    Sized {
        value: Box<TypedExpr>,
        unit: usize,
        bindings: Vec<(u32, TypedExpr)>,
    },
    Remaining(usize),
}

impl BitWidth {
    pub(in crate::analysis) fn expression(&self) -> Option<&TypedExpr> {
        match self {
            Self::Sized { value, .. } => Some(value),
            Self::Constant(_) | Self::Remaining(_) => None,
        }
    }
}

pub enum MatchFailure {
    Receive,
    Case,
    SourceCase,
    Function(FunctionId, Option<Type>, Option<Box<FunctionClauseMfa>>),
    Assignment(Option<Span>),
    WithElse(Option<Box<WithFailureFrames>>),
    /// Types returned unchanged by the final fallback of an unguarded
    /// with generator. Used for contracts only, never for dispatch.
    WithPassthrough(Box<[Type]>),
    TryElse,
    TryCatch,
    Comprehension,
    BinaryFrame,
    Unreachable,
    /// Arithmetic on an operand that was not a number raises ArithmeticError
    /// (analysis/partial_arithmetic.rs).
    Arithmetic(Box<ArithmeticFailure>),
}

pub struct FunctionClauseMfa {
    pub id: FunctionId,
    pub formatted: String,
    pub attempts: Option<FunctionClauseAttempts>,
}

pub struct FunctionClauseAttempts {
    pub public: bool,
    pub total: usize,
    pub clauses: Vec<AttemptedClause>,
}

const CLAUSE_REPORT_LIMIT: usize = 10;

pub struct AttemptedClause {
    pub head: ClauseHead,
    pub checks: ClauseChecks,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ClausePatternChecks {
    Scalar,
    Independent,
    SingletonListRepeat,
    Prefix,
}

pub enum ClauseChecks {
    Rejected {
        pattern: Option<usize>,
    },
    Lowered {
        index: usize,
        pattern_ends: Vec<usize>,
        pattern_checks: ClausePatternChecks,
    },
}

pub(super) fn independent_tuple_pattern(pattern: &Pattern, bindings: &mut BTreeSet<u32>) -> bool {
    match &pattern.node {
        PatternNode::Tuple { items } => items
            .iter()
            .all(|item| independent_tuple_pattern(item, bindings)),
        PatternNode::Variable { version } => version.is_none_or(|version| bindings.insert(version)),
        PatternNode::Wildcard | PatternNode::Literal { .. } => true,
        _ => false,
    }
}

#[derive(Clone)]
pub struct WithFailureFrames {
    pub helper: FunctionId,
    pub caller: Option<FunctionId>,
}

impl MatchFailure {
    pub(super) fn records_attempts(&self) -> bool {
        matches!(self, Self::Function(_, _, Some(mfa)) if mfa.attempts.as_ref().is_some_and(|report| report.clauses.len() < CLAUSE_REPORT_LIMIT))
    }

    pub(super) fn record_attempt(&mut self, clause: &Clause, checks: ClauseChecks) {
        if let Self::Function(_, _, Some(mfa)) = self
            && let Some(report) = &mut mfa.attempts
            && report.clauses.len() < CLAUSE_REPORT_LIMIT
        {
            let head = clause
                .head
                .as_ref()
                .expect("named clause report has source heads")
                .clone();
            report.clauses.push(AttemptedClause { head, checks });
        }
    }

    pub fn exception(&self) -> Option<MatchException> {
        Some(match self {
            Self::Case | Self::SourceCase => MatchException::Case,
            Self::Assignment(_) => MatchException::Assignment,
            Self::WithElse(_) => MatchException::With,
            Self::TryElse => MatchException::Try,
            _ => return None,
        })
    }

    pub fn actor_exception(&self) -> Option<MatchException> {
        if matches!(self, Self::WithElse(None)) {
            return None;
        }
        self.exception()
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MatchException {
    Case,
    Assignment,
    With,
    Try,
    Key,
    MapKey,
    MapLookup,
    ExplicitMapKey,
    BadMap,
    BadFunction,
    BadArity,
}

impl MatchException {
    pub fn has_map_context(self) -> bool {
        matches!(self, Self::MapKey | Self::MapLookup | Self::ExplicitMapKey)
    }

    pub(in crate::analysis) fn explicit_error(tag: &str) -> Option<Self> {
        Some(match tag {
            "badmatch" => Self::Assignment,
            "badmap" => Self::BadMap,
            "badkey" => Self::Key,
            "case_clause" => Self::Case,
            "try_clause" => Self::Try,
            "else_clause" => Self::With,
            "badfun" => Self::BadFunction,
            _ => return None,
        })
    }

    pub fn from_class(class: &str) -> Option<Self> {
        Some(match class {
            "CaseClauseError" => Self::Case,
            "MatchError" => Self::Assignment,
            "WithClauseError" => Self::With,
            "TryClauseError" => Self::Try,
            "KeyError" => Self::Key,
            "BadMapError" => Self::BadMap,
            "BadFunctionError" => Self::BadFunction,
            "BadArityError" => Self::BadArity,
            _ => return None,
        })
    }

    pub fn class(self) -> &'static str {
        match self {
            Self::Case => "CaseClauseError",
            Self::Assignment => "MatchError",
            Self::With => "WithClauseError",
            Self::Try => "TryClauseError",
            Self::Key | Self::MapKey | Self::MapLookup | Self::ExplicitMapKey => "KeyError",
            Self::BadMap => "BadMapError",
            Self::BadFunction => "BadFunctionError",
            Self::BadArity => "BadArityError",
        }
    }

    pub fn binding_capability(self) -> Capability {
        match self {
            Self::Case => Capability::RESCUE_CASE_CLAUSE_ERROR,
            Self::Assignment => Capability::RESCUE_MATCH_ERROR,
            Self::With => Capability::RESCUE_WITH_CLAUSE_ERROR,
            Self::Try => Capability::RESCUE_TRY_CLAUSE_ERROR,
            Self::Key | Self::MapKey | Self::MapLookup | Self::ExplicitMapKey => {
                Capability::RESCUE_KEY_ERROR
            }
            Self::BadMap => Capability::RESCUE_BAD_MAP_ERROR,
            Self::BadFunction => Capability::RESCUE_BAD_FUNCTION_ERROR,
            Self::BadArity => Capability::RESCUE_BAD_ARITY_ERROR,
        }
    }

    pub fn erlang_tag(self) -> &'static str {
        match self {
            Self::Case => "case_clause",
            Self::Assignment => "badmatch",
            Self::Try => "try_clause",
            Self::With => "else_clause",
            Self::Key | Self::MapKey | Self::MapLookup | Self::ExplicitMapKey => "badkey",
            Self::BadMap => "badmap",
            Self::BadFunction => "badfun",
            Self::BadArity => "badarity",
        }
    }

    pub fn description(self) -> Option<&'static str> {
        Some(match self {
            Self::Case => "no case clause matching:",
            Self::Assignment => "no match of right hand side value:",
            Self::With => "no with clause matching:",
            Self::Try => "no try clause matching:",
            Self::Key
            | Self::MapKey
            | Self::MapLookup
            | Self::ExplicitMapKey
            | Self::BadMap
            | Self::BadFunction
            | Self::BadArity => {
                return None;
            }
        })
    }
}
