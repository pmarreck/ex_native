use super::call;
use crate::order::exactly_equal;
use crate::{Evaluated, Stop, Value};

fn raised(result: Evaluated<Value>) -> String {
    match result {
        Err(Stop::Raised {
            reason: Value::Atom(reason),
            ..
        }) => reason,
        other => panic!("not an atom raised: {other:?}"),
    }
}

#[test]
fn arithmetic_keeps_integers_and_raises_as_erlang_does() {
    let ok = |result: Evaluated<Value>| result.expect("evaluates");
    assert!(matches!(
        ok(call("+", vec![Value::Int(2), Value::Int(3)])),
        Value::Int(5)
    ));
    assert!(
        matches!(ok(call("/", vec![Value::Int(7), Value::Int(2)])), Value::Float(x) if x == 3.5)
    );
    assert!(matches!(
        ok(call("rem", vec![Value::Int(-7), Value::Int(2)])),
        Value::Int(-1)
    ));
    assert!(matches!(
        ok(call("div", vec![Value::Int(-7), Value::Int(2)])),
        Value::Int(-3)
    ));
    assert_eq!(
        raised(call("/", vec![Value::Int(1), Value::Int(0)])),
        "badarith"
    );
    assert_eq!(
        raised(call("+", vec![Value::atom("a"), Value::Int(1)])),
        "badarith"
    );
    assert_eq!(
        raised(call(
            "element",
            vec![Value::Int(2), Value::tuple(vec![Value::Int(1)])]
        )),
        "badarg"
    );
    let Ok(Value::Big(product)) = call("*", vec![Value::Int(i64::MAX), Value::Int(2)]) else {
        panic!("an overflow does not promote");
    };
    assert_eq!(product.to_decimal(), "18446744073709551614");
    let back = call("-", vec![Value::Big(product), Value::Int(i64::MAX)]).expect("evaluates");
    assert!(matches!(back, Value::Int(i64::MAX)), "{back:?}");
}

#[test]
fn lists_append_and_subtract_exactly() {
    let list = |items: Vec<i64>| Value::list(items.into_iter().map(Value::Int).collect());
    let appended = call("++", vec![list(vec![1]), Value::Int(2)]).expect("evaluates");
    assert!(matches!(appended, Value::List { ref items, tail: Some(_) } if items.len() == 1));
    let less = call("--", vec![list(vec![1, 2, 1]), list(vec![1])]).expect("evaluates");
    assert!(exactly_equal(&less, &list(vec![2, 1])));
    assert_eq!(raised(call("length", vec![appended])), "badarg");
}

#[test]
fn iolists_flatten_to_binaries_and_reject_the_rest() {
    let bytes = |text: &str| Value::Binary(text.as_bytes().to_vec());
    let nested = Value::list(vec![
        Value::Int(105),
        Value::list(vec![bytes("u"), Value::Int(120)]),
        Value::List {
            items: vec![Value::Int(121)],
            tail: Some(Box::new(bytes("z"))),
        },
    ]);
    let flat = call("list_to_binary", vec![nested]).expect("evaluates");
    assert!(
        matches!(flat, Value::Binary(ref b) if b == b"iuxyz"),
        "{flat:?}"
    );
    let same = call("iolist_to_binary", vec![bytes("ab")]).expect("evaluates");
    assert!(matches!(same, Value::Binary(ref b) if b == b"ab"));
    let wrong = |list| raised(call("list_to_binary", vec![list]));
    assert_eq!(wrong(Value::list(vec![Value::Int(256)])), "badarg");
    assert_eq!(wrong(Value::list(vec![Value::atom("a")])), "badarg");
    assert_eq!(wrong(bytes("ab")), "badarg");
    let improper = Value::List {
        items: vec![Value::Int(97)],
        tail: Some(Box::new(Value::Int(98))),
    };
    assert_eq!(wrong(improper), "badarg");
}

#[test]
fn non_integer_bitwise_arguments_raise_badarith() {
    for op in ["band", "bor", "bxor"] {
        for args in [
            vec![Value::Float(1.0), Value::Int(0)],
            vec![Value::Int(0), Value::atom("nil")],
        ] {
            assert_eq!(raised(call(op, args)), "badarith");
        }
    }
    assert_eq!(raised(call("bnot", vec![Value::Float(1.0)])), "badarith");
}
