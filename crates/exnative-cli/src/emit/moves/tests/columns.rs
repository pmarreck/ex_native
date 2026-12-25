use super::*;
use crate::analysis::{MatchCheck, MatchStep};
use crate::emit::moves::reads_column;

fn value(steps: Vec<MatchStep>) -> TypedExpr {
    expr(ExprKind::CaseValue { subject: 0, steps })
}

fn column(id: usize, field: usize) -> TypedExpr {
    value(vec![MatchStep::TupleFields(id), MatchStep::Field(field)])
}

/// A clause that takes a subject of three fields apart, and binds them all
/// from the first variable on.
fn tuple_clause(id: usize, first: u32, body: TypedExpr) -> CaseClause {
    let mut clause = clause(&[], Vec::new(), body);
    clause.checks.push(MatchCheck::TupleFields {
        value: value(Vec::new()),
        members: Vec::new(),
        output: vec![Type::Binary; 3],
        id,
    });
    clause.bindings = (0..3)
        .map(|field| (first + field as u32, column(id, field)))
        .collect();
    clause
}

/// The fields that each check of the function copies, in source order.
fn copied(body: &TypedExpr) -> Vec<Vec<usize>> {
    let parameters = [(0, Type::Binary), (1, Type::Binary)];
    let _scope = FunctionScope::enter(&Shapes::default(), body, &parameters);
    let mut found = Vec::new();
    body.walk(&mut |expr| {
        if let ExprKind::Case { clauses, .. } = &expr.kind {
            for check in clauses.iter().flat_map(|clause| &clause.checks) {
                found.push((0..3).filter(|&field| reads_column(check, field)).collect());
            }
        }
    });
    found
}

#[test]
fn only_the_fields_that_a_clause_reads_are_copied() {
    let clauses = vec![
        tuple_clause(0, 2, block(vec![read(2), read(4)])),
        tuple_clause(0, 2, read(3)),
        tuple_clause(0, 2, read(1)),
    ];
    let body = case(read(0), clauses);
    assert_eq!(copied(&body), [vec![0, 2], vec![1], vec![]]);
}

#[test]
fn guards_and_later_checks_read_fields_too() {
    let mut guarded = tuple_clause(0, 2, read(1));
    guarded.guards.push(read(3));
    guarded.checks.push(MatchCheck::Predicate(column(0, 2)));
    let body = case(read(0), vec![guarded]);
    // The predicate makes no tuple, so nothing limits it.
    assert_eq!(copied(&body), [vec![1, 2], vec![0, 1, 2]]);
}

#[test]
fn a_nested_clause_can_use_the_same_number() {
    let inner = case(read(1), vec![tuple_clause(0, 5, read(7))]);
    let outer = tuple_clause(0, 2, block(vec![inner, read(2), column(0, 1)]));
    let body = case(read(0), vec![outer]);
    assert_eq!(copied(&body), [vec![0, 1], vec![2]]);
}

#[test]
fn a_tuple_that_is_read_as_a_whole_keeps_all_fields() {
    let whole = value(vec![MatchStep::TupleFields(0)]);
    let body = case(read(0), vec![tuple_clause(0, 2, whole)]);
    assert_eq!(copied(&body), [vec![0, 1, 2]]);
    // So does one in a function that the pass did not see.
    let ExprKind::Case { clauses, .. } = &body.kind else {
        unreachable!()
    };
    assert!((0..3).all(|field| reads_column(&clauses[0].checks[0], field)));
}
