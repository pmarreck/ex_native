use super::*;
use crate::diagnostic::Span;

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
