use super::{Analyzer, BooleanOp, ExprKind, FunctionId, Type, TypedExpr, decode_hex};
use crate::compare::Comparison;
use crate::diagnostic::{Diagnostic, Span};
use crate::shapes::{Shape, Shapes};
use crate::type_predicate::TypePredicate;
use crate::wire::{
    BitEncoding, BitOrder, BitSegment, Clause, ClauseHead, Expr, Function, Implementation, Node,
    NumericBitSize, Pattern, PatternNode,
};
use std::collections::{BTreeMap, BTreeSet};

mod comprehension;
mod export_capture;
mod with;

#[cfg(all(test, feature = "independent"))]
thread_local! {
    pub(crate) static CASE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub struct CaseClause {
    pub checks: Vec<MatchCheck>,
    pub bindings: Vec<(u32, TypedExpr)>,
    pub guards: Vec<TypedExpr>,
    pub body: TypedExpr,
}

fn alias_layout(pattern: &Pattern, ty: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Alias { left, right } => {
            alias_layout(left, ty, shapes) && alias_layout(right, ty, shapes)
        }
        PatternNode::Tuple { items } => {
            matches!(shapes.get(ty), Some(Shape::Tuple(fields)) if fields.len() == items.len())
        }
        PatternNode::Fields { entries } => match shapes.get(ty) {
            Some(Shape::Map(..)) => true,
            Some(Shape::Struct { module, fields, .. }) => {
                entries.iter().all(|(key, value)| match pattern_atom(key) {
                    Some("__struct__") => pattern_atom(value).is_none_or(|tag| tag == module),
                    Some(name) => fields
                        .binary_search_by(|(field, _)| field.as_str().cmp(name))
                        .is_ok(),
                    None => true,
                })
            }
            _ => false,
        },
        PatternNode::List { tail, .. } => {
            shapes.is_flattenable_list(ty) || (tail.is_some() && shapes.is_elixir_list(ty))
        }
        PatternNode::Literal { .. } if pattern_atom(pattern).is_some() => ty.is_atom(),
        PatternNode::Segments { .. } => ty.is_bit_sequence(),
        _ => true,
    }
}

fn alias_tuple_tag(pattern: &Pattern, source: Type, member: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Alias { left, right } => {
            alias_tuple_tag(left, source, member, shapes)
                && alias_tuple_tag(right, source, member, shapes)
        }
        PatternNode::Tuple { items } => items
            .first()
            .and_then(pattern_atom)
            .is_none_or(|tag| shapes.may_have_tuple_tag(source, member, tag)),
        _ => true,
    }
}

fn subject_layout(pattern: &Pattern, ty: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Fields { .. } => TypePredicate::Map.result_for(ty, shapes) == Some(true),
        PatternNode::Alias { left, right } => {
            subject_layout(left, ty, shapes) && subject_layout(right, ty, shapes)
        }
        _ => alias_layout(pattern, ty, shapes),
    }
}

fn case_root_versions(pattern: &Pattern, versions: &mut Vec<u32>) {
    match &pattern.node {
        PatternNode::Variable {
            version: Some(version),
        } => versions.push(*version),
        PatternNode::Alias { left, right } => {
            case_root_versions(left, versions);
            case_root_versions(right, versions);
        }
        _ => {}
    }
}

fn case_pattern_covers(pattern: &Pattern, ty: Type, shapes: &Shapes) -> bool {
    match &pattern.node {
        PatternNode::Variable { .. } | PatternNode::Wildcard => true,
        PatternNode::Fields { entries } => match entries.as_slice() {
            [] => TypePredicate::Map.result_for(ty, shapes) == Some(true),
            [(key, tag)] if pattern_atom(key) == Some("__struct__") => {
                matches!(
                    shapes.get(ty),
                    Some(Shape::Struct { module, .. }) if pattern_atom(tag) == Some(module.as_str())
                )
            }
            _ => false,
        },
        PatternNode::Alias { left, right } => {
            case_pattern_covers(left, ty, shapes) && case_pattern_covers(right, ty, shapes)
        }
        // A tuple of patterns that each take every value of their field takes
        // every tuple of that size, unless a repeated variable demands equal
        // fields.
        PatternNode::Tuple { items } => match shapes.get(ty) {
            Some(Shape::Tuple(fields)) if fields.len() == items.len() => {
                distinct_variables(pattern, &mut BTreeSet::new())
                    && items.iter().zip(fields).all(|(item, &field)| {
                        shapes
                            .alternatives(&field)
                            .iter()
                            .all(|&alternative| case_pattern_covers(item, alternative, shapes))
                    })
            }
            _ => false,
        },
        _ => false,
    }
}

/// Whether no variable occurs twice in a tuple pattern, so that it puts no
/// equality constraint between its fields.
fn distinct_variables(pattern: &Pattern, seen: &mut BTreeSet<u32>) -> bool {
    match &pattern.node {
        PatternNode::Variable {
            version: Some(version),
        } => seen.insert(*version),
        PatternNode::Tuple { items } => items.iter().all(|item| distinct_variables(item, seen)),
        PatternNode::Alias { left, right } => {
            distinct_variables(left, seen) && distinct_variables(right, seen)
        }
        _ => true,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardFact {
    Boolean(bool),
    Invalid,
    Unknown,
}

impl GuardFact {
    fn may_succeed(self) -> bool {
        matches!(self, Self::Boolean(true) | Self::Unknown)
    }
}

// An invalid operand fails the enclosing guard, including under negation.
// An unknown operand does not provide enough information to exclude a layout.
fn case_guard_result(guard: &Expr, versions: &[u32], ty: Type, shapes: &Shapes) -> GuardFact {
    if let Node::Atom { value, .. } = &guard.node {
        return match value.as_str() {
            "true" => GuardFact::Boolean(true),
            "false" => GuardFact::Boolean(false),
            _ => GuardFact::Unknown,
        };
    }
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &guard.node
    else {
        return GuardFact::Unknown;
    };
    if !matches!(module.as_str(), "erlang" | "Kernel") {
        return GuardFact::Unknown;
    }
    match args.as_slice() {
        [operand] if name == "not" => match case_guard_result(operand, versions, ty, shapes) {
            GuardFact::Boolean(result) => GuardFact::Boolean(!result),
            other => other,
        },
        [left, right]
            if matches!(
                (module.as_str(), name.as_str()),
                ("Kernel", "and") | ("erlang", "andalso")
            ) =>
        {
            match case_guard_result(left, versions, ty, shapes) {
                GuardFact::Boolean(true) => case_guard_result(right, versions, ty, shapes),
                other => other,
            }
        }
        [left, right]
            if matches!(
                (module.as_str(), name.as_str()),
                ("Kernel", "or") | ("erlang", "orelse")
            ) =>
        {
            match case_guard_result(left, versions, ty, shapes) {
                GuardFact::Boolean(false) => case_guard_result(right, versions, ty, shapes),
                other => other,
            }
        }
        [first, second] if name == "is_map_key" => {
            let map = if module == "erlang" { second } else { first };
            if matches!(map.node, Node::Variable { version } if versions.contains(&version))
                && TypePredicate::Map.result_for(ty, shapes) == Some(false)
            {
                GuardFact::Invalid
            } else {
                GuardFact::Unknown
            }
        }
        [function, arity] if name == "is_function" => {
            let Node::Integer { decimal } = &arity.node else {
                return GuardFact::Unknown;
            };
            let Ok(arity) = decimal.parse::<i64>() else {
                return GuardFact::Unknown;
            };
            let Ok(arity) = usize::try_from(arity) else {
                return GuardFact::Invalid;
            };
            if matches!(function.node, Node::Variable { version } if versions.contains(&version)) {
                GuardFact::Boolean(shapes.function_arity(ty) == Some(arity))
            } else {
                GuardFact::Unknown
            }
        }
        [left, right] => {
            use crate::compare::Comparison::*;
            let Some(comparison) = crate::compare::Comparison::from_call(name) else {
                return GuardFact::Unknown;
            };
            let left = guard_integer(left, versions, ty, shapes);
            let right = guard_integer(right, versions, ty, shapes);
            let (left, right) = match (left, right) {
                (Ok(Some(left)), Ok(Some(right))) => (left, right),
                (Err(()), _) | (_, Err(())) => return GuardFact::Invalid,
                _ => return GuardFact::Unknown,
            };
            GuardFact::Boolean(match comparison {
                Equal | ExactEqual => left == right,
                NotEqual | ExactNotEqual => left != right,
                Less => left < right,
                LessEqual => left <= right,
                Greater => left > right,
                GreaterEqual => left >= right,
            })
        }
        [
            Expr {
                node: Node::Variable { version },
                ..
            },
        ] if versions.contains(version) => TypePredicate::from_call(name)
            .and_then(|predicate| predicate.result_for(ty, shapes))
            .map_or(GuardFact::Unknown, GuardFact::Boolean),
        _ => GuardFact::Unknown,
    }
}

fn guard_integer(
    expression: &Expr,
    versions: &[u32],
    ty: Type,
    shapes: &Shapes,
) -> Result<Option<i64>, ()> {
    if let Node::Integer { decimal } = &expression.node {
        return Ok(decimal.parse().ok());
    }
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &expression.node
    else {
        return Ok(None);
    };
    if !matches!(module.as_str(), "erlang" | "Kernel")
        || !matches!(
            name.as_str(),
            "tuple_size" | "map_size" | "bit_size" | "byte_size" | "length"
        )
    {
        return Ok(None);
    }
    let [
        Expr {
            node: Node::Variable { version },
            ..
        },
    ] = args.as_slice()
    else {
        return Ok(None);
    };
    if !versions.contains(version) {
        return Ok(None);
    }
    match (name.as_str(), shapes.get(ty)) {
        ("length", Some(Shape::List(None))) => Ok(Some(0)),
        ("length", _)
            if shapes
                .alternatives(&ty)
                .iter()
                .any(|&member| shapes.is_flattenable_list(member)) =>
        {
            Ok(None)
        }
        ("tuple_size", Some(Shape::Tuple(fields))) => Ok(i64::try_from(fields.len()).ok()),
        ("map_size", Some(Shape::Struct { fields, .. })) => {
            Ok(i64::try_from(fields.len() + 1).ok())
        }
        ("map_size", Some(Shape::Map(None, _))) => Ok(Some(0)),
        ("map_size", Some(Shape::Map(..))) | ("tuple_size", Some(Shape::Union(_))) => Ok(None),
        ("map_size", Some(Shape::Union(members)))
            if members
                .iter()
                .any(|&member| TypePredicate::Map.result_for(member, shapes) == Some(true)) =>
        {
            Ok(None)
        }
        ("bit_size" | "byte_size", _)
            if shapes
                .alternatives(&ty)
                .iter()
                .any(|ty| ty.is_bit_sequence()) =>
        {
            Ok(None)
        }
        _ => Err(()),
    }
}

/// The atoms a clause takes from its subject when it takes only atoms: a
/// literal atom pattern without guards, or a variable pattern whose guard
/// compares it with atoms, such as the `x when x in [false, nil]` clause
/// that `||` expands to.
fn clause_atoms(clause: &Clause, subject: Option<u32>) -> Option<BTreeSet<String>> {
    let [pattern] = clause.patterns.as_slice() else {
        return None;
    };
    if let Some(atom) = pattern_atom(pattern) {
        return clause
            .guards
            .is_empty()
            .then(|| BTreeSet::from([atom.to_owned()]));
    }
    let PatternNode::Variable { version } = &pattern.node else {
        return None;
    };
    let versions: Vec<u32> = version.iter().copied().chain(subject).collect();
    let [guard] = clause.guards.as_slice() else {
        return None;
    };
    guard_atoms(guard, &versions)
}

fn guard_atoms(guard: &Expr, versions: &[u32]) -> Option<BTreeSet<String>> {
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &guard.node
    else {
        return None;
    };
    match (module.as_str(), name.as_str(), args.as_slice()) {
        ("erlang", "orelse", [left, right]) | ("Kernel", "or", [left, right]) => {
            let mut atoms = guard_atoms(left, versions)?;
            atoms.extend(guard_atoms(right, versions)?);
            Some(atoms)
        }
        ("erlang", "=:=" | "==", [left, right]) | ("Kernel", "===" | "==", [left, right]) => {
            match (&left.node, &right.node) {
                (Node::Variable { version }, Node::Atom { value, .. })
                | (Node::Atom { value, .. }, Node::Variable { version })
                    if versions.contains(version) =>
                {
                    Some(BTreeSet::from([value.clone()]))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn pattern_atom(pattern: &Pattern) -> Option<&str> {
    let PatternNode::Literal { value } = &pattern.node else {
        return None;
    };
    let Node::Atom { value, .. } = &value.node else {
        return None;
    };
    Some(value)
}

fn tuple_head_tag(pattern: &Pattern) -> Option<(usize, &str)> {
    let PatternNode::Tuple { items } = &pattern.node else {
        return None;
    };
    Some((items.len(), pattern_atom(items.first()?)?))
}

pub(super) fn tuple_tags_in_heads<'a>(
    functions: impl Iterator<Item = &'a Function>,
) -> BTreeMap<usize, BTreeSet<String>> {
    let mut tags = BTreeMap::<usize, BTreeSet<String>>::new();
    for function in functions {
        let Some(Implementation::Clauses { clauses, .. }) = &function.implementation else {
            continue;
        };
        for argument in clauses.iter().flat_map(|clause| &clause.patterns) {
            if let Some((arity, tag)) = tuple_head_tag(argument) {
                tags.entry(arity).or_default().insert(tag.to_owned());
            }
        }
    }
    tags
}

impl Analyzer<'_> {
    pub(super) fn refine_call_tuple_arguments(
        &mut self,
        target: &FunctionId,
        args: &mut [TypedExpr],
    ) {
        let Some(&function) = self.definitions.get(target) else {
            return;
        };
        let Some(Implementation::Clauses { captures, clauses }) = &function.implementation else {
            return;
        };
        // A literal at this call can select a tuple head without tagging
        // tuples that flow through unrelated recursive library code.
        for (index, argument) in args.iter_mut().skip(captures.len()).enumerate() {
            let ExprKind::Tuple(fields) = &argument.kind else {
                continue;
            };
            let Some(tag) = fields.first().and_then(|field| self.literal_module(field)) else {
                continue;
            };
            if clauses.iter().any(|clause| {
                clause.patterns.get(index).and_then(tuple_head_tag)
                    == Some((fields.len(), tag.as_str()))
            }) {
                argument.ty = self
                    .shapes
                    .tagged_tuple(fields.iter().map(|field| field.ty).collect(), &tag);
            }
        }
    }
}

pub enum MatchCheck {
    Predicate(TypedExpr),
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
    pub(super) fn result_fields(&self, types: &mut Vec<Type>) {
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
    fn ty(&self) -> Type {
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
    pub(super) fn expression(&self) -> Option<&TypedExpr> {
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
    TryElse,
    TryCatch,
    Comprehension,
    BinaryFrame,
    Unreachable,
    /// Arithmetic on an operand that was not a number raises ArithmeticError
    /// (analysis/partial_arithmetic.rs).
    Arithmetic(Box<super::partial_arithmetic::ArithmeticFailure>),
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

fn independent_tuple_pattern(pattern: &Pattern, bindings: &mut BTreeSet<u32>) -> bool {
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
    fn records_attempts(&self) -> bool {
        matches!(self, Self::Function(_, _, Some(mfa)) if mfa.attempts.as_ref().is_some_and(|report| report.clauses.len() < CLAUSE_REPORT_LIMIT))
    }

    fn record_attempt(&mut self, clause: &Clause, checks: ClauseChecks) {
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

    pub(super) fn explicit_error(tag: &str) -> Option<Self> {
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

    pub fn binding_capability(self) -> &'static str {
        match self {
            Self::Case => "rescue-case-clause-error",
            Self::Assignment => "rescue-match-error",
            Self::With => "rescue-with-clause-error",
            Self::Try => "rescue-try-clause-error",
            Self::Key | Self::MapKey | Self::MapLookup | Self::ExplicitMapKey => "rescue-key-error",
            Self::BadMap => "rescue-bad-map-error",
            Self::BadFunction => "rescue-bad-function-error",
            Self::BadArity => "rescue-bad-arity-error",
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

#[derive(Clone)]
pub enum MatchStep {
    Field(usize),
    TupleFields(usize),
    ListItem {
        prefix: usize,
        index: usize,
    },
    ListField {
        prefix: usize,
        index: usize,
    },
    ListTail {
        prefix: usize,
    },
    MapValue(usize),
    OwnedMapValue(usize),
    StructModule(String),
    Variant(usize),
    Variants(usize),
    Bits {
        start: BitPosition,
        end: BitPosition,
        order: BitOrder,
        signed: bool,
        wide: bool,
    },
    Slice {
        start: BitPosition,
        end: BitPosition,
        ty: Type,
    },
    Decoded {
        id: usize,
        ty: Type,
    },
}

#[derive(Clone)]
struct Subject {
    index: usize,
    ty: Type,
    steps: Vec<MatchStep>,
}

impl Subject {
    fn expression(&self, id: &str, span: &Span) -> TypedExpr {
        TypedExpr {
            id: id.to_owned(),
            span: span.clone(),
            ty: self.ty,
            kind: ExprKind::CaseValue {
                subject: self.index,
                steps: self.steps.clone(),
            },
        }
    }
}

#[derive(Default)]
struct PatternPlan {
    receive: bool,
    checks: Vec<MatchCheck>,
    bindings: BTreeMap<u32, (Subject, Span)>,
    next_slot: usize,
}

/// The function a pattern belongs to and the bindings in scope around it,
/// which every pattern helper threads through.
#[derive(Clone, Copy)]
pub(super) struct PatternScope<'a> {
    pub(super) caller: &'a FunctionId,
    pub(super) outer: &'a [(u32, Type)],
}

impl Analyzer<'_> {
    pub(super) fn case(
        &mut self,
        subject: &Expr,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
    ) -> Result<(Type, ExprKind), Diagnostic> {
        #[cfg(all(test, feature = "independent"))]
        CASE_VISITS.set(CASE_VISITS.get() + 1);
        let mut lowered = self.expression(subject, caller, outer)?;
        if let Some(result) = self.capture_export(subject, &mut lowered, clauses, caller, outer)? {
            return Ok(result);
        }
        let export = export_capture::checked(subject, &lowered);
        self.match_with_export(
            vec![lowered],
            clauses,
            caller,
            outer,
            MatchFailure::SourceCase,
            export,
        )
    }

    /// Whether a guard is true for every value its inputs' types allow:
    /// `true`, a type test that every alternative passes, or a conjunction
    /// of such guards, as Erlang writes `is_atom(M), is_list(A)`.
    fn statically_true(&self, guard: &TypedExpr) -> bool {
        match &guard.kind {
            ExprKind::Atom(atom) => atom == "true",
            ExprKind::TypePredicate(predicate, input)
                if matches!(input.kind, ExprKind::Variable(_)) =>
            {
                self.shapes
                    .alternatives(&input.ty)
                    .iter()
                    .all(|&ty| predicate.result_for(ty, &self.shapes) == Some(true))
            }
            ExprKind::ShortBoolean(BooleanOp::And, left, right) => {
                self.statically_true(left) && self.statically_true(right)
            }
            _ => false,
        }
    }

    pub(super) fn match_clauses(
        &mut self,
        subjects: Vec<TypedExpr>,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
        failure: MatchFailure,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.match_with_export(subjects, clauses, caller, outer, failure, None)
    }

    fn match_with_export(
        &mut self,
        subjects: Vec<TypedExpr>,
        clauses: &[Clause],
        caller: &FunctionId,
        outer: &[(u32, Type)],
        mut failure: MatchFailure,
        export: Option<(u32, String, usize)>,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let pair_subjects = self.pair_subjects(&subjects);
        let roots: Vec<_> = subjects
            .iter()
            .enumerate()
            .map(|(index, subject)| Subject {
                index,
                ty: subject.ty,
                steps: Vec::new(),
            })
            .collect();
        let mut lowered = Vec::new();
        let mut exhaustive = false;
        let mut remaining = match (&failure, roots.as_slice()) {
            (MatchFailure::Case | MatchFailure::SourceCase, [subject]) => {
                Some(self.shapes.alternatives(&subject.ty).to_vec())
            }
            _ => None,
        };
        // When the subject's atom alternative can only be certain atoms,
        // clauses that take all of them leave later clauses no atoms.
        let known_atoms = remaining
            .is_some()
            .then(|| self.known_atoms(&subjects[0]))
            .flatten();
        let subject_version = match subjects.first().map(|subject| &subject.kind) {
            Some(ExprKind::Variable(version)) => Some(*version),
            _ => None,
        };
        let mut covered_atoms = BTreeSet::new();
        match &failure {
            MatchFailure::Case | MatchFailure::SourceCase => {
                self.record_capability("ordered-case", "case")
            }
            MatchFailure::Function(id, _, _) => {
                self.record_capability("function-clauses", &id.to_string())
            }
            MatchFailure::Assignment(_) | MatchFailure::WithElse(_) => {
                self.record_capability("with", "with")
            }
            MatchFailure::TryElse => self.record_capability("try-else", "try else"),
            MatchFailure::TryCatch => self.record_capability("try-catch", "try catch"),
            MatchFailure::Comprehension => self.record_capability("for-list", "for"),
            MatchFailure::BinaryFrame => self.record_capability("for-binary", "binary frame"),
            MatchFailure::Unreachable | MatchFailure::Receive | MatchFailure::Arithmetic(_) => {}
        }
        'clauses: for clause in clauses {
            if let (Some(known), Some(remaining)) = (&known_atoms, &mut remaining)
                && known.is_subset(&covered_atoms)
            {
                remaining.retain(|&ty| !ty.is_atom());
            }
            if let Some(known) = &known_atoms
                && let Some(atoms) = clause_atoms(clause, subject_version)
            {
                if known.is_disjoint(&atoms) {
                    continue;
                }
                covered_atoms.extend(atoms);
            }
            if clause.patterns.len() != roots.len() {
                return Err(self.reject(
                    "EXN-INTERNAL",
                    "incorrect number of clause patterns",
                    &clause.body.span,
                ));
            }
            let mut plan = PatternPlan {
                receive: matches!(failure, MatchFailure::Receive) && self.actor_message.is_some(),
                ..PatternPlan::default()
            };
            let tracing = failure.records_attempts();
            if tracing
                && let Some(head) = &clause.head
                && (head.patterns.len() != clause.patterns.len()
                    || head.guards.len() != clause.guards.len())
            {
                return Err(self.reject(
                    "EXN-INTERNAL",
                    "source clause head differs from its patterns or guards",
                    &clause.body.span,
                ));
            }
            let scalar_patterns = tracing
                && clause.patterns.iter().all(|pattern| {
                    matches!(
                        pattern.node,
                        PatternNode::Wildcard
                            | PatternNode::Variable { .. }
                            | PatternNode::Literal { .. }
                    )
                });
            let mut pattern_ends = Vec::new();
            let mut root_versions = Vec::new();
            if remaining.is_some() {
                case_root_versions(&clause.patterns[0], &mut root_versions);
                if let ExprKind::Variable(version) = subjects[0].kind {
                    root_versions.push(version);
                }
            }
            for ((pattern, subject), value) in clause.patterns.iter().zip(&roots).zip(&subjects) {
                let narrowed = if let Some(remaining) = &remaining {
                    let Some(narrowed) =
                        self.narrow_subject(subject, &mut plan, &pattern.span, |ty, shapes| {
                            remaining
                                .iter()
                                .any(|member| member.canonical_key() == ty.canonical_key())
                                && subject_layout(pattern, ty, shapes)
                                && (clause.guards.is_empty()
                                    || clause.guards.iter().any(|guard| {
                                        case_guard_result(guard, &root_versions, ty, shapes)
                                            .may_succeed()
                                    }))
                        })
                    else {
                        continue 'clauses;
                    };
                    if narrowed.ty.canonical_key() != subject.ty.canonical_key()
                        && let ExprKind::Variable(version) = value.kind
                    {
                        plan.bindings
                            .insert(version, (narrowed.clone(), pattern.span.clone()));
                    }
                    narrowed
                } else {
                    subject.clone()
                };
                let matched = if let Some(expected) = pattern_atom(pattern)
                    && let Some(actual) = self.literal_module(value)
                {
                    expected == actual
                } else {
                    self.pattern(
                        pattern,
                        &narrowed,
                        &mut plan,
                        PatternScope { caller, outer },
                    )?
                };
                if !matched {
                    failure.record_attempt(
                        clause,
                        ClauseChecks::Rejected {
                            pattern: scalar_patterns.then_some(pattern_ends.len()),
                        },
                    );
                    continue 'clauses;
                }
                if tracing {
                    pattern_ends.push(plan.checks.len());
                }
            }
            if let Some(index) = self.mismatched_pair_subject(&pair_subjects, &plan.checks) {
                failure.record_attempt(
                    clause,
                    ClauseChecks::Rejected {
                        pattern: Some(index),
                    },
                );
                continue;
            }
            if !self.refine_guard(&clause.guards, &mut plan) {
                failure.record_attempt(clause, ClauseChecks::Rejected { pattern: None });
                continue;
            }
            // Whole-value bindings inherit a receiver or selector from the
            // subject. Restrict these aliases to the matching clause.
            let originals = self.stack.last_mut().and_then(|frame| {
                if pair_subjects.is_empty()
                    && frame.receivers.is_empty()
                    && frame.read_parameters.is_empty()
                {
                    return None;
                }
                let previous = (frame.receivers.clone(), frame.read_parameters.clone());
                for (version, (subject, _)) in &plan.bindings {
                    frame.receivers.remove(version);
                    frame.read_parameters.remove(*version);
                    if subject.steps.is_empty()
                        && let Some(TypedExpr {
                            kind: ExprKind::Variable(source),
                            ..
                        }) = subjects.get(subject.index)
                    {
                        if let Some(module) = previous.0.get(source) {
                            frame.receivers.insert(*version, module.clone());
                        }
                        frame.read_parameters.bind(*version, &previous.1, *source);
                    } else if let Some(sources) = pair_subjects.get(&subject.index) {
                        frame.read_parameters.project_pairs(
                            *version,
                            subject.index,
                            &subject.steps,
                            &plan.checks,
                            sources,
                        );
                    }
                }
                Some(previous)
            });
            let scope = plan.scope(outer);
            let mut guards = self.collection_items(&clause.guards, caller, &scope)?;
            // A guard alternative that the subject types make true always
            // passes, so the clause matches whenever its patterns do, and
            // later clauses can only run when the patterns fail.
            if guards.iter().any(|guard| self.statically_true(guard)) {
                guards.clear();
            }
            if let MatchFailure::Function(id, _, _) = &failure {
                // The call frame has already resolved patterned receiver
                // aliases. A wider speculative hint would erase these facts
                // when joined with the actual base-clause result.
                let mut hints = std::borrow::Cow::Borrowed(scope.as_slice());
                if let Some(frame) = self.stack.last()
                    && !frame.receivers.is_empty()
                {
                    for (version, ty) in hints.to_mut() {
                        if ty.is_atom()
                            && let Some(name) = frame.receivers.get(version)
                        {
                            *ty = self.shapes.atom(name);
                        }
                    }
                }
                if let Some(hint) = self.return_hint(&clause.body, &caller.module, &hints) {
                    self.seed_return(id, hint);
                }
            }
            let granted = export.as_ref().filter(|proof| {
                matches!(clause.patterns.as_slice(), [p] if pattern_atom(p) == Some("true"))
                    && self
                        .stack
                        .last_mut()
                        .is_some_and(|frame| frame.exports.insert((*proof).clone()))
            });
            if matches!(failure, MatchFailure::TryCatch) {
                self.caught_bindings
                    .bind_class(&clause.patterns[0], &subjects[0]);
            }
            let body = self.expression(&clause.body, caller, &scope);
            if let Some(proof) = granted {
                self.stack
                    .last_mut()
                    .expect("active function")
                    .exports
                    .remove(proof);
            }
            let body = body?;
            if let (Some(frame), Some((receivers, parameters))) = (self.stack.last_mut(), originals)
            {
                frame.receivers = receivers;
                frame.read_parameters = parameters;
            }
            if let MatchFailure::Function(id, _, _) = &failure
                && !body.diverges()
            {
                self.seed_return(id, body.ty);
            }
            exhaustive = plan.checks.is_empty() && guards.is_empty();
            if let Some(remaining) = &mut remaining {
                let shapes = &self.shapes;
                remaining.retain(|&ty| {
                    let covers = case_pattern_covers(&clause.patterns[0], ty, shapes)
                        && (clause.guards.is_empty()
                            || clause.guards.iter().any(|guard| {
                                case_guard_result(guard, &root_versions, ty, shapes)
                                    == GuardFact::Boolean(true)
                            }));
                    !covers
                });
                exhaustive |= remaining.is_empty();
            }
            if tracing {
                let pattern_checks = if scalar_patterns {
                    ClausePatternChecks::Scalar
                } else if pattern_ends.last().copied() == Some(plan.checks.len())
                    && plan.bindings.values().all(|(value, _)| {
                        value
                            .steps
                            .iter()
                            .all(|step| matches!(step, MatchStep::Field(_)))
                    })
                    && {
                        let mut bindings = BTreeSet::new();
                        clause
                            .patterns
                            .iter()
                            .all(|pattern| independent_tuple_pattern(pattern, &mut bindings))
                    }
                {
                    ClausePatternChecks::Independent
                } else if plan.singleton_list_repeat(&clause.patterns, &roots, &pattern_ends) {
                    ClausePatternChecks::SingletonListRepeat
                } else {
                    ClausePatternChecks::Prefix
                };
                failure.record_attempt(
                    clause,
                    ClauseChecks::Lowered {
                        index: lowered.len(),
                        pattern_ends,
                        pattern_checks,
                    },
                );
            }
            lowered.push(plan.clause(guards, body));
            if exhaustive {
                break;
            }
        }
        Ok(self.case_expression(subjects, lowered, exhaustive, failure))
    }

    pub(super) fn case_expression(
        &mut self,
        subjects: Vec<TypedExpr>,
        lowered: Vec<CaseClause>,
        exhaustive: bool,
        failure: MatchFailure,
    ) -> (Type, ExprKind) {
        self.case_with_receiver(subjects, lowered, exhaustive, failure, None)
    }

    pub(super) fn module_dispatch(
        &mut self,
        subjects: Vec<TypedExpr>,
        clauses: Vec<CaseClause>,
    ) -> (Type, ExprKind) {
        self.case_with_receiver(subjects, clauses, true, MatchFailure::Unreachable, Some(0))
    }

    pub(super) fn case_with_receiver(
        &mut self,
        subjects: Vec<TypedExpr>,
        lowered: Vec<CaseClause>,
        exhaustive: bool,
        failure: MatchFailure,
        module_subject: Option<usize>,
    ) -> (Type, ExprKind) {
        let returns: Vec<_> = lowered
            .iter()
            .filter(|clause| !clause.body.diverges())
            .map(|clause| (clause.body.ty, clause.body.first_tuple_atom()))
            .collect();
        let ty = if returns.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union_with_tags(returns)
        };
        (
            ty,
            ExprKind::Case {
                module_subject,
                subjects,
                clauses: lowered,
                exhaustive,
                failure,
            },
        )
    }

    fn pattern(
        &mut self,
        pattern: &Pattern,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        let PatternScope { caller, outer } = scope;
        let span = &pattern.span;
        match &pattern.node {
            PatternNode::AtomOnly { pattern } => {
                let Some(atom) = self.narrow_subject(subject, plan, span, |ty, _| ty.is_atom())
                else {
                    return Ok(false);
                };
                return self.pattern(pattern, &atom, plan, scope);
            }
            PatternNode::Alias { left, right } => {
                let Some(subject) = self.narrow_subject(subject, plan, span, |ty, shapes| {
                    // Both sides bind the same term. Narrow its tuple alternatives
                    // before binding a variable on either side of the alias.
                    alias_layout(pattern, ty, shapes)
                        && alias_tuple_tag(pattern, subject.ty, ty, shapes)
                }) else {
                    return Ok(false);
                };
                return Ok(self.pattern(left, &subject, plan, scope)?
                    && self.pattern(right, &subject, plan, scope)?);
            }
            PatternNode::Wildcard => {}
            PatternNode::Variable {
                version: Some(version),
            } => {
                if let Some((previous, _)) = plan.bindings.get(version) {
                    if !self.shapes.may_match_exactly(previous.ty, subject.ty) {
                        return Ok(false);
                    }
                    let expected = previous.expression("repeated pattern variable", span);
                    plan.exact(subject, expected, span);
                } else {
                    plan.bindings
                        .insert(*version, (subject.clone(), span.clone()));
                }
            }
            PatternNode::Pin {
                version: Some(version),
            } => {
                let expected = self.pin(*version, outer, span)?;
                if !self.shapes.may_match_exactly(expected.ty, subject.ty) {
                    return Ok(false);
                }
                plan.exact(subject, expected, span);
            }
            PatternNode::Literal { value } => {
                let literal = self.expression(value, caller, outer)?;
                // The current analysis pass may have seen only a subset of
                // incoming atom values. Retain the runtime literal test for
                // every compatible layout, including a broader later pass.
                if !self.shapes.alternatives(&subject.ty).iter().any(|&member| {
                    self.shapes
                        .alternatives(&literal.ty)
                        .iter()
                        .any(|&value| self.shapes.same_repr(member, value))
                }) {
                    return Ok(false);
                }
                plan.exact(subject, literal, span);
            }
            PatternNode::Tuple { items } => {
                let Some((fields, tag_proven)) =
                    self.tuple_items(subject, plan, span, items, outer)
                else {
                    return Ok(false);
                };
                for (index, (item, field)) in items.iter().zip(fields).enumerate() {
                    if index == 0 && tag_proven {
                        continue;
                    }
                    if !self.pattern(item, &field, plan, scope)? {
                        return Ok(false);
                    }
                }
            }
            PatternNode::Segments { segments } => {
                return self.bit_pattern(segments, span, subject, plan, scope);
            }
            PatternNode::List { items, tail } => {
                // A recursive list's items have no fixed count to match, but
                // [head | tail] reads its first items and the rest of it.
                if !items.is_empty()
                    && tail.is_none()
                    && self
                        .shapes
                        .alternatives(&subject.ty)
                        .iter()
                        .any(|&ty| matches!(self.shapes.get(ty), Some(Shape::RecursiveList(_))))
                {
                    return Err(self.reject(
                        "EXN-PATTERN",
                        "matching a fixed number of recursive list items requires a finite child layout; match [head | tail] instead",
                        span,
                    ));
                }
                return self.list_pattern(items, tail.as_deref(), span, subject, plan, scope);
            }
            PatternNode::Variable { version: None } | PatternNode::Pin { version: None } => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "pattern binding has no visible version",
                    span,
                ));
            }
            PatternNode::Fields { entries } => {
                return self.field_pattern(entries, span, subject, plan, scope);
            }
            PatternNode::Unsupported { description } => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    format!("{description} has no native lowering in this milestone"),
                    span,
                ));
            }
        }
        Ok(true)
    }

    fn tuple_items(
        &mut self,
        subject: &Subject,
        plan: &mut PatternPlan,
        span: &Span,
        items: &[Pattern],
        outer: &[(u32, Type)],
    ) -> Option<(Vec<Subject>, bool)> {
        let arity = items.len();
        let tag = items.first().and_then(pattern_atom);
        // Discard incompatible tuple alternatives before joining their fields.
        // A reference pin cannot select the payload of an atom-tagged message.
        let pinned: Vec<_> = items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let PatternNode::Pin {
                    version: Some(version),
                } = &item.node
                else {
                    return None;
                };
                outer
                    .iter()
                    .find_map(|(key, ty)| (key == version).then_some((index, *ty)))
            })
            .collect();
        let accepts = |ty, shapes: &Shapes| {
            matches!(shapes.get(ty), Some(Shape::Tuple(fields)) if fields.len() == arity
                && items.iter().zip(fields).all(|(pattern, field)| {
                    // Filter incompatible alternatives before joining sibling
                    // fields. For example, a pattern for {exception, stack}
                    // cannot take its stack from {reason, call_context}.
                    shapes.alternatives(field).iter().any(|&ty| {
                        alias_layout(pattern, ty, shapes) && alias_tuple_tag(pattern, *field, ty, shapes)
                    })
                })
                && pinned.iter().all(|&(index, expected)| shapes.may_match_exactly(expected, fields[index])))
                && tag.is_none_or(|tag| shapes.may_have_tuple_tag(subject.ty, ty, tag))
        };
        let members: Vec<_> = self
            .shapes
            .alternatives(&subject.ty)
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, ty)| accepts(ty, &self.shapes))
            .filter_map(|(index, ty)| {
                let Some(Shape::Tuple(fields)) = self.shapes.get(ty) else {
                    return None;
                };
                Some((index, fields.clone()))
            })
            .collect();
        let tag_proven = tag.is_some_and(|tag| {
            let alternatives = self.shapes.alternatives(&subject.ty);
            members.iter().all(|(index, _)| {
                self.shapes
                    .tuple_tags_covered(subject.ty, alternatives[*index], &[tag])
            })
        });
        let (steps, fields) = match members.as_slice() {
            [] => return None,
            [(_, fields)] => {
                let narrowed = self
                    .narrow_subject(subject, plan, span, accepts)
                    .expect("one matching tuple representation");
                (narrowed.steps, fields.clone())
            }
            _ => {
                let output: Vec<_> = (0..arity)
                    .map(|field| {
                        let body = self
                            .shapes
                            .union(members.iter().map(|(_, types)| types[field]));
                        if plan.receive
                            && subject.steps.is_empty()
                            && pinned.is_empty()
                            && tag.is_none()
                        {
                            self.shapes.message_field(arity, field, body)
                        } else {
                            body
                        }
                    })
                    .collect();
                let id = plan.slot();
                plan.checks.push(MatchCheck::TupleFields {
                    value: subject.expression("tuple-pattern-subject", span),
                    members,
                    output: output.clone(),
                    id,
                });
                self.record_capability("tuple-pattern-union", "tuple projection");
                (vec![MatchStep::TupleFields(id)], output)
            }
        };
        Some((
            fields
                .into_iter()
                .enumerate()
                .map(|(index, ty)| {
                    let mut steps = steps.clone();
                    steps.push(MatchStep::Field(index));
                    Subject {
                        index: subject.index,
                        ty,
                        steps,
                    }
                })
                .collect(),
            tag_proven,
        ))
    }

    fn narrow_subject(
        &mut self,
        subject: &Subject,
        plan: &mut PatternPlan,
        span: &Span,
        accepts: impl Fn(Type, &Shapes) -> bool,
    ) -> Option<Subject> {
        let Some(Shape::Union(members)) = self.shapes.get(subject.ty) else {
            return accepts(subject.ty, &self.shapes).then(|| subject.clone());
        };
        let eligible: Vec<_> = members
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, ty)| accepts(*ty, &self.shapes))
            .collect();
        if eligible.is_empty() {
            return None;
        }
        if eligible.len() == members.len() {
            return Some(subject.clone());
        }
        let id = plan.slot();
        let value = subject.expression("pattern-variant", span);
        let (ty, step) = match eligible.as_slice() {
            [(member, ty)] => {
                plan.checks.push(MatchCheck::Variant {
                    value,
                    member: *member,
                    id,
                });
                (*ty, MatchStep::Variant(id))
            }
            _ => {
                let output = self
                    .shapes
                    .restrict_union(subject.ty, eligible.iter().map(|(_, ty)| *ty).collect());
                plan.checks.push(MatchCheck::Variants {
                    value,
                    members: eligible,
                    output,
                    id,
                });
                (output, MatchStep::Variants(id))
            }
        };
        Some(Subject {
            index: subject.index,
            ty,
            steps: vec![step],
        })
    }

    pub(super) fn narrow_list_item(
        &mut self,
        item: TypedExpr,
        layout: Type,
        checks: &mut Vec<MatchCheck>,
        next_slot: &mut usize,
    ) -> TypedExpr {
        if layout.canonical_key() == item.ty.canonical_key() {
            return item;
        }
        let ExprKind::CaseValue { subject, steps } = item.kind else {
            unreachable!("a list prefix item comes from the matched list");
        };
        let field = Subject {
            index: subject,
            ty: item.ty,
            steps,
        };
        let mut plan = PatternPlan {
            next_slot: *next_slot,
            ..PatternPlan::default()
        };
        let narrowed = self
            .narrow_subject(&field, &mut plan, &item.span, |candidate, shapes| {
                shapes.overlaps(layout, candidate)
            })
            .expect("list facts agree with their storage type");
        *next_slot = plan.next_slot;
        checks.extend(plan.checks);
        narrowed.expression(&item.id, &item.span)
    }

    fn refine_guard(&mut self, guards: &[Expr], plan: &mut PatternPlan) -> bool {
        let Some(first) = guards.first() else {
            return true;
        };
        let versions: Vec<_> = plan.bindings.keys().copied().collect();
        for version in versions {
            let (subject, span) = plan.bindings[&version].clone();
            let Some(narrowed) = self.narrow_subject(&subject, plan, &first.span, |ty, shapes| {
                guards
                    .iter()
                    .any(|guard| guard_may_succeed(guard, version, ty, shapes))
            }) else {
                return false;
            };
            plan.bindings.insert(version, (narrowed, span));
        }
        true
    }

    fn pin(
        &self,
        version: u32,
        outer: &[(u32, Type)],
        span: &Span,
    ) -> Result<TypedExpr, Diagnostic> {
        let ty = outer
            .iter()
            .find_map(|(key, ty)| (*key == version).then_some(*ty))
            .ok_or_else(|| self.reject("EXN-PATTERN", "pin requires a visible binding", span))?;
        Ok(TypedExpr {
            id: format!("pin.{version}"),
            span: span.clone(),
            ty,
            kind: ExprKind::Variable(version),
        })
    }

    fn field_pattern(
        &mut self,
        entries: &[(Pattern, Pattern)],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        if entries.is_empty() {
            return Ok(self
                .narrow_subject(subject, plan, span, |ty, shapes| {
                    matches!(shapes.get(ty), Some(Shape::Map(..) | Shape::Struct { .. }))
                })
                .is_some());
        }
        match self.shapes.get(subject.ty).cloned() {
            Some(Shape::Map(Some((domain, value_type)), None)) => {
                for (key, expected) in entries {
                    let key = self.map_pattern_key(key, scope)?;
                    if !self.shapes.map_key_layouts_overlap(domain, key.ty) {
                        return Ok(false);
                    }
                    let id = plan.slot();
                    plan.checks.push(MatchCheck::MapField {
                        value: subject.expression("map-pattern-subject", span),
                        key,
                        domain,
                        id,
                    });
                    let field = Subject {
                        index: subject.index,
                        ty: value_type,
                        steps: vec![MatchStep::MapValue(id)],
                    };
                    if !self.pattern(expected, &field, plan, scope)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Some(Shape::Struct { module, fields, .. })
                if entries
                    .iter()
                    .all(|(key, _)| static_field_key(key).is_some()) =>
            {
                for (key, expected) in entries {
                    let key = static_field_key(key).expect("checked literal struct field keys");
                    let mut field = subject.clone();
                    if key == "__struct__" {
                        if let Some(tag) = pattern_atom(expected) {
                            if tag != module {
                                return Ok(false);
                            }
                            continue;
                        }
                        field.ty = Type::ATOM;
                        field.steps.push(MatchStep::StructModule(module.clone()));
                    } else {
                        let Ok(index) =
                            fields.binary_search_by(|(field, _)| field.as_str().cmp(key))
                        else {
                            return Ok(false);
                        };
                        field.ty = fields[index].1;
                        field.steps.push(MatchStep::Field(index));
                    }
                    if !self.pattern(expected, &field, plan, scope)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Some(Shape::Union(_) | Shape::Struct { .. } | Shape::Map(_, Some(_))) => {
                self.field_variants(entries, span, subject, plan, scope)
            }
            _ => Ok(false),
        }
    }

    fn map_pattern_key(
        &mut self,
        key: &Pattern,
        scope: PatternScope<'_>,
    ) -> Result<TypedExpr, Diagnostic> {
        let PatternScope { caller, outer } = scope;
        let key = match &key.node {
            PatternNode::Pin {
                version: Some(version),
            } => self.pin(*version, outer, &key.span)?,
            PatternNode::Literal { value } => self.expression(value, caller, outer)?,
            PatternNode::Tuple { items } => {
                let items = items
                    .iter()
                    .map(|item| self.map_pattern_key(item, scope))
                    .collect::<Result<Vec<_>, _>>()?;
                TypedExpr {
                    id: "map-pattern-tuple-key".into(),
                    span: key.span.clone(),
                    ty: self
                        .shapes
                        .tuple(items.iter().map(|item| item.ty).collect()),
                    kind: ExprKind::Tuple(items),
                }
            }
            PatternNode::List { items, tail } => {
                let items = items
                    .iter()
                    .map(|item| self.map_pattern_key(item, scope))
                    .collect::<Result<Vec<_>, _>>()?;
                let tail = tail
                    .as_ref()
                    .map(|tail| self.map_pattern_key(tail, scope).map(Box::new))
                    .transpose()?;
                let (ty, kind) = self.list_literal(items, tail)?;
                TypedExpr {
                    id: "map-pattern-list-key".into(),
                    span: key.span.clone(),
                    ty,
                    kind,
                }
            }
            _ => {
                return Err(self.reject(
                    "EXN-PATTERN",
                    "map pattern key requires a literal, tuple, list, or pin",
                    &key.span,
                ));
            }
        };
        self.require_map_key(key.ty, "map pattern keys", &key.span)?;
        Ok(key)
    }

    pub(super) fn map_field_access(&self, map: Type, key: &TypedExpr) -> Option<MapFieldAccess> {
        let literal = match &key.kind {
            ExprKind::Atom(atom) => Some(atom.as_str()),
            _ => None,
        };
        match self.shapes.get(map) {
            Some(Shape::Map(Some((domain, storage)), literals))
                if self.shapes.map_key_layouts_overlap(*domain, key.ty) =>
            {
                let field = match (literals, literal) {
                    (Some(literals), Some(atom)) => *literals.get(atom)?,
                    _ => *storage,
                };
                Some(MapFieldAccess::Map {
                    domain: *domain,
                    storage: *storage,
                    field,
                })
            }
            Some(Shape::Struct { module, fields, .. })
                if self.shapes.overlaps(Type::ATOM, key.ty) =>
            {
                let entries: Vec<_> = fields
                    .iter()
                    .enumerate()
                    .map(|(index, (field, ty))| {
                        (field.clone(), StructFieldAccess::Field { index, ty: *ty })
                    })
                    .chain([(
                        "__struct__".into(),
                        StructFieldAccess::Module(module.clone()),
                    )])
                    .filter(|(name, _)| literal.is_none_or(|key| *name == key))
                    .collect();
                (!entries.is_empty()).then_some(MapFieldAccess::Struct(entries))
            }
            _ => None,
        }
    }

    fn field_variants(
        &mut self,
        entries: &[(Pattern, Pattern)],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        for (key, expected) in entries {
            let key = self.map_pattern_key(key, scope)?;
            let mut members = Vec::new();
            let mut result = Vec::new();
            for (member, &ty) in self.shapes.alternatives(&subject.ty).iter().enumerate() {
                if let Some(access) = self.map_field_access(ty, &key) {
                    access.result_fields(&mut result);
                    members.push((member, access));
                }
            }
            if members.is_empty() {
                return Ok(false);
            }
            let output = self.shapes.union(result);
            let id = plan.slot();
            plan.checks.push(MatchCheck::MapFields {
                value: subject.expression("map-pattern-subject", span),
                key,
                members,
                output,
                id,
            });
            let field = Subject {
                index: subject.index,
                ty: output,
                steps: vec![MatchStep::OwnedMapValue(id)],
            };
            if !self.pattern(expected, &field, plan, scope)? {
                return Ok(false);
            }
        }
        self.record_capability("map-pattern-projection", "map or struct field projection");
        Ok(true)
    }

    fn list_pattern(
        &mut self,
        items: &[Pattern],
        tail: Option<&Pattern>,
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        if let Some(tail) = tail
            && !items.is_empty()
            && self.shapes.alternatives(&subject.ty).iter().any(|&member| {
                matches!(
                    self.shapes.get(member),
                    Some(
                        Shape::ImproperCons { .. }
                            | Shape::ImproperList { .. }
                            | Shape::RecursiveList(_)
                    )
                )
            })
        {
            return self.cons_pattern(items, tail, span, subject, plan, scope);
        }
        let members: Vec<_> = self
            .shapes
            .alternatives(&subject.ty)
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(index, ty)| {
                let element = if items.is_empty()
                    && matches!(self.shapes.get(ty), Some(Shape::RecursiveList(_)))
                {
                    None
                } else {
                    self.shapes.list_element(ty)?
                };
                (items.is_empty() || element.is_some()).then_some((index, ty, element))
            })
            .collect();
        let project_fields = members.len() > 1;
        let prefix = plan.slot();
        let mut field_layouts = None;
        let (element, tail_type) = match members.as_slice() {
            [] => return Ok(false),
            [(_, ty, element)] => {
                let narrowed = self
                    .narrow_subject(subject, plan, span, |candidate, shapes| {
                        shapes.same_repr(candidate, *ty)
                    })
                    .expect("one matching list representation");
                plan.checks.push(MatchCheck::ListPrefix {
                    value: narrowed.expression("list-pattern-prefix", span),
                    id: prefix,
                    len: items.len(),
                    exact: tail.is_none(),
                });
                let tail_type =
                    if let Some(Shape::ListPrefix { element, facts }) = self.shapes.get(*ty) {
                        let (element, facts) = (*element, facts.clone());
                        let Some(fields) = (0..items.len())
                            .map(|index| facts.field(index))
                            .collect::<Option<Vec<_>>>()
                        else {
                            return Ok(false);
                        };
                        field_layouts = Some(fields);
                        self.shapes.list_layout(element, facts.after(items.len()))
                    } else {
                        *ty
                    };
                (*element, tail_type)
            }
            _ => {
                let element = (!items.is_empty()).then(|| {
                    self.shapes
                        .union(members.iter().filter_map(|(_, _, ty)| *ty))
                });
                let tail_type = self.shapes.union(members.iter().map(|(_, ty, _)| *ty));
                plan.checks.push(MatchCheck::ListFields {
                    value: subject.expression("list-pattern-prefix", span),
                    members,
                    element,
                    tail: tail_type,
                    id: prefix,
                    len: items.len(),
                    exact: tail.is_none(),
                });
                self.record_capability("list-pattern-union", "list prefix projection");
                (element, tail_type)
            }
        };
        if let Some(ty) = element {
            for (index, item) in items.iter().enumerate() {
                let step = if project_fields {
                    MatchStep::ListField { prefix, index }
                } else {
                    MatchStep::ListItem { prefix, index }
                };
                let mut field = Subject {
                    index: subject.index,
                    ty,
                    steps: vec![step],
                };
                if let Some(fields) = &field_layouts {
                    let layout = fields[index];
                    field = self
                        .narrow_subject(&field, plan, span, |candidate, shapes| {
                            shapes.overlaps(layout, candidate)
                        })
                        .expect("list facts agree with their storage type");
                }
                if !self.pattern(item, &field, plan, scope)? {
                    return Ok(false);
                }
            }
        }
        if let Some(tail) = tail {
            let rest = Subject {
                index: subject.index,
                ty: tail_type,
                steps: vec![MatchStep::ListTail { prefix }],
            };
            return self.pattern(tail, &rest, plan, scope);
        }
        Ok(true)
    }

    fn cons_pattern(
        &mut self,
        items: &[Pattern],
        tail_pattern: &Pattern,
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        let count = items.len();
        let alternatives = self.shapes.alternatives(&subject.ty).to_vec();
        let mut members = Vec::new();
        for (index, layout) in alternatives.into_iter().enumerate() {
            let (heads, tail) = if let Some(element) = self.shapes.list_element(layout).flatten() {
                let tail = if let Some(Shape::ListPrefix { facts, .. }) = self.shapes.get(layout) {
                    let remaining = facts.after(count);
                    if facts.field(count - 1).is_none() {
                        continue;
                    }
                    self.shapes.list_layout(element, remaining)
                } else {
                    layout
                };
                (vec![element; count], tail)
            } else if let Some(Shape::ImproperList { item, terminal }) = self.shapes.get(layout) {
                let items = vec![*item; count];
                let tail = self.shapes.union([layout, *terminal]);
                (items, tail)
            } else if let Some(&Shape::RecursiveList(leaf)) = self.shapes.get(layout) {
                // Each item is a leaf or a nested list of the same layout.
                let item = self.shapes.union([leaf, layout]);
                (vec![item; count], layout)
            } else {
                let mut tail = layout;
                let mut heads = Vec::new();
                while heads.len() < count {
                    let Some(Shape::ImproperCons { head, tail: next }) = self.shapes.get(tail)
                    else {
                        break;
                    };
                    heads.push(*head);
                    tail = *next;
                }
                if heads.len() != count {
                    continue;
                }
                (heads, tail)
            };
            members.push(ConsPatternMember {
                index,
                layout,
                heads,
                tail,
            });
        }
        if members.is_empty() {
            return Ok(false);
        }

        let mut output: Vec<_> = (0..count)
            .map(|index| {
                self.shapes
                    .union(members.iter().map(|member| member.heads[index]))
            })
            .collect();
        output.push(self.shapes.union(members.iter().map(|member| member.tail)));
        let id = plan.slot();
        plan.checks.push(MatchCheck::ConsFields {
            value: subject.expression("cons-pattern-prefix", span),
            members,
            output: output.clone(),
            id,
        });

        for (index, (pattern, ty)) in items.iter().chain([tail_pattern]).zip(output).enumerate() {
            let field = Subject {
                index: subject.index,
                ty,
                steps: vec![MatchStep::TupleFields(id), MatchStep::Field(index)],
            };
            if !self.pattern(pattern, &field, plan, scope)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn bit_pattern(
        &mut self,
        segments: &[BitSegment],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<bool, Diagnostic> {
        self.bit_segments(segments, span, subject, plan, scope, false)
            .map(|end| end.is_some())
    }

    fn bit_segments(
        &mut self,
        segments: &[BitSegment],
        span: &Span,
        subject: &Subject,
        plan: &mut PatternPlan,
        scope: PatternScope<'_>,
        measure: bool,
    ) -> Result<Option<BitPosition>, Diagnostic> {
        let Some(subject) = self.narrow_subject(subject, plan, span, |ty, _| ty.is_bit_sequence())
        else {
            return Ok(None);
        };
        let check_each = measure
            || segments.iter().any(|segment| {
                matches!(
                    segment,
                    BitSegment::Slice { .. }
                        | BitSegment::Float { .. }
                        | BitSegment::Unicode { .. }
                        | BitSegment::Integer {
                            size: NumericBitSize::Variable { .. },
                            ..
                        }
                )
            });
        let check_index = plan.checks.len();
        let mut offset = BitPosition::Constant(0);
        for segment in segments {
            let start = offset;
            let (field, ty, step) = match segment {
                BitSegment::Integer {
                    span,
                    size,
                    order,
                    signed,
                    pattern,
                } => {
                    let Some(width) = self.numeric_bit_width(size, plan, scope)? else {
                        return Ok(None);
                    };
                    if matches!(size, NumericBitSize::Variable { .. }) {
                        self.record_capability(
                            "variable-integer-segments",
                            "variable-width integer match",
                        );
                    }
                    let wide = !matches!(width, BitWidth::Constant(bits) if bits < 64 || (bits == 64 && *signed));
                    offset = self.bit_extent(&subject, plan, span, start, width, check_each)?;
                    (
                        pattern,
                        Type::Integer,
                        MatchStep::Bits {
                            start,
                            end: offset,
                            order: *order,
                            signed: *signed,
                            wide,
                        },
                    )
                }
                BitSegment::Float {
                    span,
                    size,
                    order,
                    pattern,
                } => {
                    let Some(width) = self.numeric_bit_width(size, plan, scope)? else {
                        return Ok(None);
                    };
                    offset = self.bit_extent(&subject, plan, span, start, width, true)?;
                    if measure {
                        continue;
                    }
                    let id = plan.slot();
                    plan.checks.push(MatchCheck::BitDecode {
                        value: subject.expression("bit-pattern-subject", span),
                        start,
                        decoder: BitDecoder::Float {
                            end: offset,
                            order: *order,
                        },
                        id,
                    });
                    self.record_capability("decoded-bit-segments", "float bit field");
                    (
                        pattern,
                        Type::Float,
                        MatchStep::Decoded {
                            id,
                            ty: Type::Float,
                        },
                    )
                }
                BitSegment::Unicode {
                    span,
                    encoding,
                    order,
                    pattern,
                } => {
                    let id = plan.slot();
                    plan.checks.push(MatchCheck::BitDecode {
                        value: subject.expression("bit-pattern-subject", span),
                        start,
                        decoder: BitDecoder::Unicode {
                            encoding: *encoding,
                            order: *order,
                        },
                        id,
                    });
                    offset = BitPosition::SegmentEnd(id);
                    self.record_capability("decoded-bit-segments", "Unicode bit field");
                    (
                        pattern,
                        Type::Integer,
                        MatchStep::Decoded {
                            id,
                            ty: Type::Integer,
                        },
                    )
                }
                BitSegment::LiteralBinary { span, hex } => {
                    let bytes = decode_hex(hex).ok_or_else(|| {
                        self.reject("EXN-INTERNAL", "invalid binary segment from frontend", span)
                    })?;
                    offset = self.bit_extent(
                        &subject,
                        plan,
                        span,
                        start,
                        BitWidth::Constant(bytes.len() * 8),
                        check_each,
                    )?;
                    if !measure {
                        plan.checks.push(MatchCheck::Predicate(TypedExpr {
                            id: "bit-pattern-binary".into(),
                            span: span.clone(),
                            ty: Type::ATOM,
                            kind: ExprKind::BitLiteralCheck {
                                value: Box::new(subject.expression("bit-pattern-subject", span)),
                                offset: start,
                                bytes,
                            },
                        }));
                    }
                    continue;
                }
                BitSegment::Slice {
                    span,
                    size,
                    unit,
                    pattern,
                } => {
                    if *unit == 0 {
                        return Err(self.reject(
                            "EXN-INTERNAL",
                            "bit segment unit must be positive",
                            span,
                        ));
                    }
                    let width = if let Some(size) = size {
                        let Some(width) = self.bit_width(size, *unit, plan, scope)? else {
                            return Ok(None);
                        };
                        width
                    } else {
                        BitWidth::Remaining(*unit)
                    };
                    let ty = match width {
                        BitWidth::Constant(bits) if bits % 8 == 0 => Type::Binary,
                        BitWidth::Constant(_) => Type::Bitstring,
                        _ if unit % 8 == 0 => Type::Binary,
                        _ => self.shapes.union([Type::Binary, Type::Bitstring]),
                    };
                    offset = self.bit_extent(&subject, plan, span, start, width, true)?;
                    if ty.is_binary() {
                        self.record_capability("binary-slices", "sized binary segments and tails");
                    } else {
                        self.record_capability(
                            "bitstring-slices",
                            "sized bitstring segments and tails",
                        );
                    }
                    (
                        pattern,
                        ty,
                        MatchStep::Slice {
                            start,
                            end: offset,
                            ty,
                        },
                    )
                }
                BitSegment::Unsupported { span, description } => {
                    return Err(self.reject(
                        "EXN-PATTERN",
                        format!("{description} has no native lowering in this milestone"),
                        span,
                    ));
                }
            };
            let mut steps = subject.steps.clone();
            steps.push(step);
            let field_subject = Subject {
                index: subject.index,
                ty,
                steps,
            };
            if measure {
                if let PatternNode::Variable {
                    version: Some(version),
                } = &field.node
                {
                    plan.bindings
                        .entry(*version)
                        .or_insert_with(|| (field_subject, field.span.clone()));
                }
            } else if !self.pattern(field, &field_subject, plan, scope)? {
                return Ok(None);
            }
        }
        self.record_capability("bit-segments", "binary or bitstring pattern");
        if measure {
            return Ok(Some(offset));
        }
        let length_index = if check_each {
            plan.checks.len()
        } else {
            check_index
        };
        plan.checks.insert(
            length_index,
            MatchCheck::Predicate(TypedExpr {
                id: "bit-pattern-length".into(),
                span: span.clone(),
                ty: Type::ATOM,
                kind: ExprKind::BitLengthCheck {
                    value: Box::new(subject.expression("bit-pattern-subject", span)),
                    width: offset,
                },
            }),
        );
        Ok(Some(offset))
    }

    fn bit_width(
        &mut self,
        size: &Expr,
        unit: usize,
        plan: &PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<Option<BitWidth>, Diagnostic> {
        let PatternScope { caller, outer } = scope;
        let value = match &size.node {
            Node::Integer { decimal } => {
                return Ok(decimal
                    .parse::<usize>()
                    .ok()
                    .and_then(|size| size.checked_mul(unit))
                    .map(BitWidth::Constant));
            }
            Node::Variable { version } => match plan.bindings.get(version) {
                Some((subject, _)) => subject.expression(&size.id, &size.span),
                None => self.expression(size, caller, outer)?,
            },
            _ => self.expression(size, caller, &plan.scope(outer))?,
        };
        if !self
            .shapes
            .alternatives(&value.ty)
            .iter()
            .any(|ty| ty.is_integer())
        {
            return Ok(None);
        }
        let mut bindings = BTreeMap::new();
        value.walk(&mut |expr| {
            if let ExprKind::Variable(version) = expr.kind
                && let Some((subject, _)) = plan.bindings.get(&version)
            {
                bindings
                    .entry(version)
                    .or_insert_with(|| subject.expression(&expr.id, &expr.span));
            }
        });
        Ok(Some(BitWidth::Sized {
            value: Box::new(value),
            unit,
            bindings: bindings.into_iter().collect(),
        }))
    }

    fn numeric_bit_width(
        &mut self,
        size: &NumericBitSize,
        plan: &PatternPlan,
        scope: PatternScope<'_>,
    ) -> Result<Option<BitWidth>, Diagnostic> {
        match size {
            NumericBitSize::Fixed { width } => Ok(Some(BitWidth::Constant(*width))),
            NumericBitSize::Variable { value, unit } => self.bit_width(value, *unit, plan, scope),
        }
    }

    fn bit_extent(
        &self,
        subject: &Subject,
        plan: &mut PatternPlan,
        span: &Span,
        start: BitPosition,
        width: BitWidth,
        check_each: bool,
    ) -> Result<BitPosition, Diagnostic> {
        let fixed_end =
            if let (BitPosition::Constant(start), BitWidth::Constant(width)) = (start, &width) {
                let end = start.checked_add(*width).map(BitPosition::Constant);
                if !check_each && end.is_none() {
                    return Err(self.reject(
                        "EXN-PATTERN",
                        "bit segment widths exceed the native size range",
                        span,
                    ));
                }
                end
            } else {
                None
            };
        if !check_each && let Some(end) = fixed_end {
            return Ok(end);
        }
        // Adjacent fixed fields on one subject need a single prefix bound.
        // Intervening literal, guard, or decoder checks stop this fusion.
        // Their order and failure behavior therefore remain unchanged.
        if let (BitPosition::Constant(start), Some(BitPosition::Constant(end))) = (start, fixed_end)
            && subject.steps.is_empty()
            && let Some(MatchCheck::BitExtent {
                value,
                start: BitPosition::Constant(previous_start),
                width: BitWidth::Constant(previous_width),
                ..
            }) = plan.checks.last_mut()
            && matches!(&value.kind, ExprKind::CaseValue { subject: previous, steps } if *previous == subject.index && steps.is_empty())
            && previous_start.checked_add(*previous_width) == Some(start)
        {
            *previous_width = end - *previous_start;
            return Ok(BitPosition::Constant(end));
        }
        let id = plan.slot();
        plan.checks.push(MatchCheck::BitExtent {
            value: subject.expression("bit-pattern-subject", span),
            start,
            width,
            id,
        });
        // Keep constant offsets in extraction even when an ordered length
        // check is required. This exposes fixed-width native loads to LLVM.
        Ok(fixed_end.unwrap_or(BitPosition::SegmentEnd(id)))
    }
}

fn guard_may_succeed(guard: &Expr, version: u32, ty: Type, shapes: &Shapes) -> bool {
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &guard.node
    else {
        return true;
    };
    if !matches!(module.as_str(), "erlang" | "Kernel") {
        return true;
    }
    let fact = case_guard_result(guard, &[version], ty, shapes);
    if fact != GuardFact::Unknown {
        return fact.may_succeed();
    }
    match args.as_slice() {
        [left, right]
            if matches!(
                (module.as_str(), name.as_str()),
                ("Kernel", "and") | ("erlang", "andalso")
            ) =>
        {
            guard_may_succeed(left, version, ty, shapes)
                && guard_may_succeed(right, version, ty, shapes)
        }
        [left, right]
            if matches!(
                (module.as_str(), name.as_str()),
                ("Kernel", "or") | ("erlang", "orelse")
            ) =>
        {
            guard_may_succeed(left, version, ty, shapes)
                || guard_may_succeed(right, version, ty, shapes)
        }
        _ => true,
    }
}

fn static_field_key(pattern: &Pattern) -> Option<&str> {
    match &pattern.node {
        PatternNode::Literal {
            value:
                Expr {
                    node: Node::Atom { value, .. },
                    ..
                },
        } => Some(value),
        _ => None,
    }
}

impl PatternPlan {
    // A later plain variable can supply the binding when the singleton list
    // fails. Require both sources to use the same layout and avoid projections
    // or narrowing checks that would depend on the successful list match.
    fn singleton_list_repeat(
        &self,
        patterns: &[Pattern],
        roots: &[Subject],
        pattern_ends: &[usize],
    ) -> bool {
        let ([list, repeated], [_, second]) = (patterns, roots) else {
            return false;
        };
        let PatternNode::List { items, tail: None } = &list.node else {
            return false;
        };
        let [
            Pattern {
                node:
                    PatternNode::Variable {
                        version: Some(version),
                    },
                ..
            },
        ] = items.as_slice()
        else {
            return false;
        };
        let [
            MatchCheck::ListPrefix {
                value,
                id,
                len: 1,
                exact: true,
            },
            MatchCheck::Predicate(_),
        ] = self.checks.as_slice()
        else {
            return false;
        };
        let Some((head, _)) = self.bindings.get(version) else {
            return false;
        };
        pattern_ends == [1, 2]
            && self.bindings.len() == 1
            && matches!(repeated.node, PatternNode::Variable { version: Some(other) } if other == *version)
            && matches!(&value.kind, ExprKind::CaseValue { subject: 0, steps } if steps.is_empty())
            && matches!(&head.steps[..], [MatchStep::ListItem { prefix, index: 0 }] if prefix == id)
            && head.index == 0
            && head.ty.canonical_key() == second.ty.canonical_key()
    }

    fn scope(&self, outer: &[(u32, Type)]) -> Vec<(u32, Type)> {
        outer
            .iter()
            .filter(|(version, _)| !self.bindings.contains_key(version))
            .copied()
            .chain(
                self.bindings
                    .iter()
                    .map(|(version, (subject, _))| (*version, subject.ty)),
            )
            .collect()
    }

    fn clause(self, guards: Vec<TypedExpr>, body: TypedExpr) -> CaseClause {
        let bindings = self
            .bindings
            .into_iter()
            .map(|(version, (subject, span))| {
                let id = format!("{}.binding.{version}", body.id);
                (version, subject.expression(&id, &span))
            })
            .collect();
        CaseClause {
            checks: self.checks,
            bindings,
            guards,
            body,
        }
    }

    fn slot(&mut self) -> usize {
        let slot = self.next_slot;
        self.next_slot += 1;
        slot
    }

    fn exact(&mut self, subject: &Subject, expected: TypedExpr, span: &Span) {
        let id = expected.id.clone();
        self.checks.push(MatchCheck::Predicate(TypedExpr {
            id: format!("{id}.match"),
            span: span.clone(),
            ty: Type::ATOM,
            kind: ExprKind::Compare(
                Comparison::ExactEqual,
                Box::new(subject.expression(&format!("{id}.subject"), span)),
                Box::new(expected),
            ),
        }));
    }
}
