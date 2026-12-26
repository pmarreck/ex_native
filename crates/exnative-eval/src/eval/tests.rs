//! Forms that need no expansion, evaluated from parsed source.

use exnative_syntax::parse::{Options, string_to_quoted};

use super::*;
use crate::Class;
use crate::order::exactly_equal;

/// Evaluates source that needs no expansion: literals and remote calls.
fn eval(source: &str) -> Evaluated<Value> {
    let options = Options {
        columns: false,
        token_metadata: false,
    };
    let quoted = string_to_quoted(source, "test.ex", options).expect("parses");
    let program = Program::new();
    Frame::new(&program, "Elixir.Test", Bindings::new()).expr(&quoted)
}

#[test]
fn short_circuit_operators_run_the_right_side_only_when_needed() {
    // The right sides would stop the evaluator, were they run.
    let decided =
        eval("{:erlang.andalso(false, :erlang.nope()), :erlang.orelse(true, :erlang.nope())}")
            .expect("evaluates");
    let expected = Value::tuple(vec![Value::boolean(false), Value::boolean(true)]);
    assert!(exactly_equal(&decided, &expected), "{decided:?}");
    let undecided =
        eval("{:erlang.andalso(true, :right), :erlang.orelse(false, 7)}").expect("evaluates");
    let expected = Value::tuple(vec![Value::atom("right"), Value::Int(7)]);
    assert!(exactly_equal(&undecided, &expected), "{undecided:?}");
}

/// No case can show which maps a generator declines: a module that
/// stops is only unsupported.
#[test]
fn a_generator_declines_maps_erlang_orders_apart_from_term_order() {
    let ordered = eval("for _ <- %{2 => :b, 1 => :a}, into: [], do: 0").expect("evaluates");
    assert!(exactly_equal(
        &ordered,
        &Value::list(vec![Value::Int(0), Value::Int(0)])
    ));
    for singleton in ["%{a: 1}", "%{1.0 => 1}", "%{{1, :a} => 1}"] {
        let source = format!("for _ <- {singleton}, into: [], do: 0");
        let actual = eval(&source).expect("a singleton has one possible traversal");
        assert!(exactly_equal(&actual, &Value::list(vec![Value::Int(0)])));
    }
    for declined in [
        "%{a: 1, b: 2}",
        "%{1.0 => 1, 2 => 2}",
        "%{{1, :a} => 1, {1, :b} => 2}",
    ] {
        let source = format!("for _ <- {declined}, into: [], do: 0");
        let Err(Stop::Unsupported(why)) = eval(&source) else {
            panic!("{declined} is not declined");
        };
        assert!(why.contains("atoms or floats"), "{why}");
    }
}

/// No case records badarity: its reason holds the function.
#[test]
fn a_function_called_with_other_than_its_arity_raises_badarity() {
    let Err(Stop::Raised { class, reason, .. }) = eval("(fn -> 1 end).(2)") else {
        panic!("does not raise");
    };
    assert_eq!(class, Class::Error);
    let Value::Tuple(items) = &reason else {
        panic!("not a tuple: {reason:?}");
    };
    let [tag, Value::Tuple(called)] = items.as_slice() else {
        panic!("not {{badarity, {{fun, args}}}}: {reason:?}");
    };
    assert!(exactly_equal(tag, &Value::atom("badarity")));
    assert!(matches!(called.as_slice(), [Value::Fun(fun), args]
        if fun.arity() == 0 && exactly_equal(args, &Value::list(vec![Value::Int(2)]))));
}

#[test]
fn a_short_circuit_operator_raises_badarg_for_a_left_side_not_boolean() {
    let Err(Stop::Raised { class, reason, .. }) = eval(":erlang.orelse(1, true)") else {
        panic!("does not raise");
    };
    assert_eq!(class, Class::Error);
    let expected = Value::tuple(vec![Value::atom("badarg"), Value::Int(1)]);
    assert!(exactly_equal(&reason, &expected), "{reason:?}");
}

#[test]
fn codepoints_preserve_invalid_bytes_and_split_combining_marks() {
    let program = Program::new();
    let frame = Frame::new(&program, "Elixir.Test", Bindings::new());
    let bytes = vec![255, 195, 169, b'a', 204, 129, 226, 129];
    let result = frame
        .call(
            "Elixir.String",
            "codepoints",
            vec![Value::Binary(bytes)],
            false,
        )
        .unwrap();
    let expected = Value::list(vec![
        Value::Binary(vec![255]),
        Value::Binary(vec![195, 169]),
        Value::Binary(vec![b'a']),
        Value::Binary(vec![204, 129]),
        Value::Binary(vec![226]),
        Value::Binary(vec![129]),
    ]);
    assert!(exactly_equal(&result, &expected));
}

#[test]
fn apply_checks_the_argument_list_and_uses_normal_dispatch() {
    let value = eval(":erlang.apply(:erlang, :abs, [:erlang.-(7)])").unwrap();
    assert!(exactly_equal(&value, &Value::Int(7)));
    for expr in [
        ":erlang.apply(1, :abs, [:erlang.-(7)])",
        ":erlang.apply(:erlang, 1, [:erlang.-(7)])",
        ":erlang.apply(:erlang, :abs, [:erlang.-(7) | :tail])",
        ":erlang.apply(:not_a_function, :not_a_list)",
    ] {
        assert!(
            matches!(eval(expr), Err(Stop::Raised { reason, .. }) if exactly_equal(&reason, &Value::atom("badarg"))),
            "{expr}"
        );
    }
}
