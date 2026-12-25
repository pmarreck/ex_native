use super::*;
use crate::analysis::TailMechanism;
use crate::diagnostic::Span;
use std::collections::BTreeMap;

fn expr(ty: Type, kind: ExprKind) -> TypedExpr {
    TypedExpr {
        id: String::new(),
        span: Span {
            file: String::new(),
            line: 1,
            column: 1,
            end_line: None,
            end_column: None,
        },
        ty,
        kind,
    }
}

fn read(binding: u32) -> TypedExpr {
    expr(Type::Binary, ExprKind::Variable(binding))
}

fn call(name: &str) -> TypedExpr {
    let target = FunctionId::new("Elixir.Sample", name, 0);
    expr(Type::Binary, ExprKind::Call(target, Vec::new()))
}

fn block(items: Vec<TypedExpr>) -> TypedExpr {
    expr(items.last().unwrap().ty, ExprKind::Block(items))
}

fn choice(bodies: Vec<TypedExpr>) -> TypedExpr {
    let clauses = bodies.into_iter().map(|body| (read(9), body)).collect();
    expr(Type::Binary, ExprKind::Cond(clauses))
}

fn unreachable() -> TypedExpr {
    expr(Type::Binary, ExprKind::Unreachable)
}

/// What is left of an expression, with `!` for an atom in place of a value.
fn shape(expr: &TypedExpr) -> String {
    let all = |items: Vec<&TypedExpr>| items.into_iter().map(shape).collect::<Vec<_>>().join(" ");
    match &expr.kind {
        ExprKind::Atom(name) => name.clone(),
        ExprKind::Variable(binding) => format!("v{binding}"),
        ExprKind::Call(target, _) => target.to_string().replace("Elixir.Sample.", ""),
        ExprKind::Block(items) => format!("({})", all(items.iter().collect())),
        ExprKind::Cond(clauses) => {
            format!("[{}]", all(clauses.iter().map(|(_, body)| body).collect()))
        }
        ExprKind::Discard(value) => format!("!{}", shape(value)),
        ExprKind::Unreachable => "never".into(),
        ExprKind::TailCall { .. } => "again".into(),
        _ => unimplemented!(),
    }
}

/// The bodies of a program with the entry `main` after the step.
fn left(functions: Vec<(&str, TypedExpr)>) -> Vec<String> {
    let id = |name: &str| FunctionId::new("Elixir.Sample", name, 0);
    let mut bodies: BTreeMap<_, _> = functions
        .into_iter()
        .map(|(name, body)| (id(name), body))
        .collect();
    leave_out_of(bodies.iter_mut(), &id("main"));
    bodies.values().map(shape).collect()
}

#[test]
fn only_the_last_value_of_a_block_stays() {
    let body = block(vec![
        call("one"),
        choice(vec![
            call("two"),
            read(1),
            block(vec![call("three"), read(2)]),
        ]),
        choice(vec![call("four"), read(3)]),
    ]);
    assert_eq!(
        left(vec![("help", body)]),
        ["(!one/0 [!two/0 nil (!three/0 nil)] [four/0 v3])"]
    );
}

#[test]
fn branches_without_values_agree_on_an_atom() {
    let mut body = block(vec![choice(vec![call("one"), read(1)]), read(2)]);
    statements(&mut body);
    let ExprKind::Block(items) = &body.kind else {
        unreachable!()
    };
    assert!(items[0].ty.is_atom() && body.ty.is_binary());
}

#[test]
fn a_call_that_never_returns_keeps_its_place() {
    // It is the last call, although `never` follows it.
    let body = block(vec![call("one"), call("raise"), unreachable()]);
    assert_eq!(left(vec![("help", body)]), ["(!one/0 raise/0 never)"]);
    // Nothing is left to discard where all branches leave.
    let body = block(vec![choice(vec![unreachable()]), read(1)]);
    assert_eq!(left(vec![("help", body)]), ["([never] v1)"]);
}

#[test]
fn nothing_takes_the_result_of_the_entry() {
    let main = || choice(vec![call("help"), read(1)]);
    assert_eq!(
        left(vec![("help", read(1)), ("main", main())]),
        ["v1", "[!help/0 nil]"]
    );
    // A function that calls it can use the result, and so can the entry
    // itself, whose last call has to stay the last one.
    assert_eq!(
        left(vec![("help", call("main")), ("main", main())]),
        ["main/0", "[help/0 v1]"]
    );
    assert_eq!(
        left(vec![("main", choice(vec![call("main"), read(1)]))]),
        ["[main/0 v1]"]
    );
    let again = ExprKind::TailCall {
        target: FunctionId::new("Elixir.Sample", "main", 0),
        args: Vec::new(),
        mechanism: TailMechanism::Loop(Vec::new()),
    };
    let body = choice(vec![expr(Type::Binary, again), read(1)]);
    assert_eq!(left(vec![("main", body)]), ["[again v1]"]);
}
