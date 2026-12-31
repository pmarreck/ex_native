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

mod checks;
mod clauses;
mod coverage;
mod fields;
mod lists;
mod projection;
mod segments;
mod static_match;
pub use checks::{
    BitDecoder, BitPosition, BitWidth, ClauseChecks, ClausePatternChecks, ConsPatternMember,
    FunctionClauseAttempts, FunctionClauseMfa, MapFieldAccess, MatchCheck, MatchException,
    MatchFailure, StructFieldAccess, WithFailureFrames,
};
use coverage::{GuardFact, case_guard_result};
mod comprehension;
mod export_capture;
mod table_query;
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

impl TypedExpr {
    /// Whether the body of a clause reads the subject itself rather than a
    /// variable that the clause binds. O(expressions).
    pub(crate) fn reads_case_subject(&self) -> bool {
        match &self.kind {
            ExprKind::CaseValue { .. } => true,
            ExprKind::Case { subjects, .. } => subjects.iter().any(Self::reads_case_subject),
            _ => self.children().any(Self::reads_case_subject),
        }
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

pub(super) fn tuple_head_tag(pattern: &Pattern) -> Option<(usize, &str)> {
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
