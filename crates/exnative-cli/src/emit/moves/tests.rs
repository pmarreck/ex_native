use super::*;
use crate::diagnostic::Span;

mod columns;

const NOTHING: Vec<usize> = Vec::new();

fn expr(kind: ExprKind) -> TypedExpr {
    TypedExpr {
        id: String::new(),
        span: Span {
            file: String::new(),
            line: 1,
            column: 1,
            end_line: None,
            end_column: None,
        },
        ty: Type::Binary,
        kind,
    }
}

fn read(binding: u32) -> TypedExpr {
    expr(ExprKind::Variable(binding))
}

fn block(items: Vec<TypedExpr>) -> TypedExpr {
    expr(ExprKind::Block(items))
}

fn clause(bindings: &[u32], guards: Vec<TypedExpr>, body: TypedExpr) -> CaseClause {
    let whole = || {
        expr(ExprKind::CaseValue {
            subject: 0,
            steps: Vec::new(),
        })
    };
    CaseClause {
        checks: Vec::new(),
        bindings: bindings.iter().map(|&binding| (binding, whole())).collect(),
        guards,
        body,
    }
}

fn case(subject: TypedExpr, clauses: Vec<CaseClause>) -> TypedExpr {
    expr(ExprKind::Case {
        module_subject: None,
        subjects: vec![subject],
        clauses,
        exhaustive: true,
        failure: MatchFailure::Case,
    })
}

/// The reads of a function with the parameters 0 and 1, in their order in
/// the source, and whether each moves. Then what each clause releases.
fn moves(body: &TypedExpr) -> (Vec<(u32, bool)>, Vec<Vec<usize>>) {
    let parameters = [(0, Type::Binary), (1, Type::Binary)];
    let _scope = FunctionScope::enter(&Shapes::default(), body, &parameters);
    let (mut reads, mut releases) = (Vec::new(), Vec::new());
    body.walk(&mut |expr| match &expr.kind {
        ExprKind::Variable(binding) => reads.push((*binding, is_moved(expr))),
        ExprKind::Case { clauses, .. } => releases.extend(clauses.iter().map(released)),
        _ => {}
    });
    (reads, releases)
}

fn sorted(mut reads: Vec<(u32, bool)>) -> Vec<(u32, bool)> {
    reads.sort_unstable();
    reads
}

#[test]
fn moves_the_last_read_in_order() {
    let (reads, _) = moves(&block(vec![read(0), read(1), read(0)]));
    assert_eq!(reads, [(0, false), (1, true), (0, true)]);
}

#[test]
fn moves_the_last_read_of_each_branch() {
    let branches = || {
        let taken = clause(&[], Vec::new(), read(0));
        case(read(1), vec![taken, clause(&[], Vec::new(), read(0))])
    };
    let (reads, _) = moves(&branches());
    // A case borrows its subject.
    assert_eq!(sorted(reads), [(0, true), (0, true), (1, false)]);
    let (reads, _) = moves(&block(vec![branches(), read(0)]));
    assert_eq!(
        sorted(reads),
        [(0, false), (0, false), (0, true), (1, false)]
    );
}

#[test]
fn keeps_what_may_run_again() {
    let repeated = expr(ExprKind::BooleanNot(Box::new(read(0))));
    assert_eq!(moves(&repeated).0, [(0, false)]);
}

#[test]
fn releases_a_subject_that_only_its_bindings_need() {
    let guarded = |body| clause(&[2], vec![read(2)], body);
    let (reads, releases) = moves(&case(read(0), vec![guarded(read(2))]));
    assert_eq!(sorted(reads), [(0, false), (2, false), (2, true)]);
    assert_eq!(releases, [vec![0]]);
    // The body still needs the subject.
    let body = block(vec![read(2), read(0)]);
    assert_eq!(moves(&case(read(0), vec![guarded(body)])).1, [NOTHING]);
    // Something after the case does.
    let later = block(vec![case(read(0), vec![guarded(read(2))]), read(0)]);
    assert_eq!(moves(&later).1, [NOTHING]);
}

#[test]
fn tells_a_binding_from_a_variable_that_it_hides() {
    let hiding = |subject| case(read(subject), vec![clause(&[0], Vec::new(), read(0))]);
    // The clause cannot name the variable outside, so it does not drop it.
    assert_eq!(moves(&hiding(0)).1, [NOTHING]);
    // That one is still needed after the case, and moves there.
    let (reads, releases) = moves(&block(vec![read(0), hiding(1), read(0)]));
    assert_eq!(reads.first(), Some(&(0, false)));
    assert_eq!(reads.last(), Some(&(0, true)));
    assert_eq!(releases, [vec![0]]);
    // The same for an assignment, which is a scope of its own.
    let mut assignment = hiding(1);
    if let ExprKind::Case { failure, .. } = &mut assignment.kind {
        *failure = MatchFailure::Assignment(None);
    }
    let (reads, _) = moves(&block(vec![read(0), assignment, read(0)]));
    assert_eq!(reads.first(), Some(&(0, false)));
    assert_eq!(reads.last(), Some(&(0, true)));
}

#[test]
fn finds_bindings_that_nothing_reads() {
    let unread = |body: &TypedExpr| {
        let _scope = FunctionScope::enter(&Shapes::default(), body, &[(0, Type::Binary)]);
        let mut found = Vec::new();
        body.walk(&mut |expr| {
            if let ExprKind::Case { clauses, .. } = &expr.kind {
                for clause in clauses {
                    for binding in &clause.bindings {
                        found.push((binding.0, is_unread(clause, binding)));
                    }
                }
            }
        });
        found
    };
    let body = case(read(0), vec![clause(&[2, 3, 4], vec![read(3)], read(2))]);
    assert_eq!(unread(&body), [(2, false), (3, false), (4, true)]);
    // The clauses of a receive take part.
    let received = expr(ExprKind::ActorReceive {
        matcher: Box::new(body),
        after: None,
        timeout_failure: None,
    });
    assert_eq!(unread(&received), [(2, false), (3, false), (4, true)]);
    // Another variable with the same number has its own reads.
    let nested = clause(&[2], Vec::new(), read(2));
    let body = case(
        read(0),
        vec![clause(&[2], Vec::new(), case(read(0), vec![nested]))],
    );
    assert_eq!(unread(&body), [(2, true), (2, false)]);
    // A parameter counts as well.
    let _scope = FunctionScope::enter(
        &Shapes::default(),
        &read(0),
        &[(0, Type::Binary), (1, Type::Binary)],
    );
    assert!(!is_unread_parameter(0) && is_unread_parameter(1));
    // Any other value stays, as making it may have an effect.
    let mut body = case(read(0), vec![clause(&[2], Vec::new(), read(0))]);
    if let ExprKind::Case { clauses, .. } = &mut body.kind {
        clauses[0].bindings[0].1 = expr(ExprKind::BooleanNot(Box::new(read(0))));
    }
    assert_eq!(unread(&body), [(2, false)]);
}

fn atom(name: &str) -> TypedExpr {
    expr(ExprKind::Atom(name.into()))
}

/// `variable.name`
fn field(binding: u32, name: &str) -> TypedExpr {
    expr(ExprKind::MapField {
        value: Box::new(read(binding)),
        name: name.into(),
        members: Vec::new(),
        missing: None,
        bad_map: None,
    })
}

/// `%{variable | name: value}`
fn update(binding: u32, name: &str, value: TypedExpr) -> TypedExpr {
    expr(ExprKind::MapPut {
        map: Box::new(read(binding)),
        key: Box::new(atom(name)),
        value: Box::new(value),
        map_first: true,
        require_present: true,
    })
}

/// The fields that reads empty, in the order of the source.
fn emptied(body: &TypedExpr) -> Vec<(Place, Field)> {
    let parameters = [(0, Type::Binary), (1, Type::Binary)];
    let _scope = FunctionScope::enter(&Shapes::default(), body, &parameters);
    let mut fields = Vec::new();
    body.walk(&mut |expr| {
        fields.extend(take_vacated(expr).map(|vacated| (vacated.place, vacated.field)));
    });
    fields
}

fn buffer() -> (Place, Field) {
    (Some(0), Field::Name("buffer".into()))
}

#[test]
fn empties_a_field_that_an_update_replaces() {
    let step = update(0, "buffer", field(0, "buffer"));
    assert_eq!(emptied(&step), [buffer()]);
    // Only the last of its reads may do so.
    let twice = update(
        0,
        "buffer",
        block(vec![field(0, "buffer"), field(0, "buffer")]),
    );
    assert_eq!(emptied(&twice), [buffer()]);
    // Another field may still be read in between.
    let other = update(
        0,
        "buffer",
        block(vec![field(0, "buffer"), field(0, "count")]),
    );
    assert_eq!(emptied(&other), [buffer()]);
}

#[test]
fn keeps_a_field_that_something_still_reads() {
    // The update replaces another field.
    assert_eq!(emptied(&update(0, "count", field(0, "buffer"))), []);
    // The old value is needed after the update.
    let later = block(vec![update(0, "buffer", field(0, "buffer")), read(0)]);
    assert_eq!(emptied(&later), []);
    let later = block(vec![
        update(0, "buffer", field(0, "buffer")),
        field(0, "buffer"),
    ]);
    assert_eq!(emptied(&later), []);
    // All of the old value is read before the update takes it.
    let whole = update(0, "buffer", block(vec![field(0, "buffer"), read(0)]));
    assert_eq!(emptied(&whole), []);
    // The read may run again, or in a closure.
    let repeated = expr(ExprKind::BooleanNot(Box::new(field(0, "buffer"))));
    assert_eq!(emptied(&update(0, "buffer", repeated)), []);
}

#[test]
fn keeps_a_field_that_one_branch_still_needs() {
    let branches = |other| {
        let updated = clause(&[], Vec::new(), update(0, "buffer", read(1)));
        block(vec![
            field(0, "buffer"),
            case(read(1), vec![updated, clause(&[], Vec::new(), other)]),
        ])
    };
    assert_eq!(emptied(&branches(read(0))), []);
    assert_eq!(emptied(&branches(update(0, "buffer", read(1)))), [buffer()]);
}
