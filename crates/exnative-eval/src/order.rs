//! Erlang's term order: number < atom < reference < fun < port < pid <
//! tuple < map < [] < list < bitstring. Arithmetic comparison (`<`, `==`)
//! takes an integer and a float of the same value as equal; exact
//! comparison (`=:=`, and the order of a map's keys) puts the integer
//! first and tells `0.0` from `-0.0`.

use std::cmp::Ordering;
use std::rc::Rc;

use crate::bigint::Big;
use crate::value::Value;

/// `==`, `<` and the like.
pub fn compare(left: &Value, right: &Value) -> Ordering {
    order(left, right, false)
}

/// `=:=`, and the order of a map's keys.
pub fn compare_exact(left: &Value, right: &Value) -> Ordering {
    order(left, right, true)
}

pub fn equal(left: &Value, right: &Value) -> bool {
    compare(left, right) == Ordering::Equal
}

pub fn exactly_equal(left: &Value, right: &Value) -> bool {
    compare_exact(left, right) == Ordering::Equal
}

/// The class of a value in term order.
fn rank(value: &Value) -> u8 {
    match value {
        Value::Int(_) | Value::Big(_) | Value::Float(_) => 0,
        Value::Atom(_) => 1,
        Value::PatternRef(_) => 2,
        Value::Fun(_) => 3,
        Value::Tuple(_) => 6,
        Value::Map(_) => 7,
        Value::List { items, tail: None } if items.is_empty() => 8,
        Value::List { .. } => 9,
        Value::Binary(_) | Value::Bits(_) => 10,
    }
}

fn order(left: &Value, right: &Value, exact: bool) -> Ordering {
    if let Some(ordering) = numbers(left, right, exact) {
        return ordering;
    }
    match (left, right) {
        (Value::Atom(a), Value::Atom(b)) => a.as_bytes().cmp(b.as_bytes()),
        (Value::Binary(a), Value::Binary(b)) => a.cmp(b),
        (Value::Binary(_) | Value::Bits(_), Value::Binary(_) | Value::Bits(_)) => {
            match (left.as_bits(), right.as_bits()) {
                (Some(a), Some(b)) => crate::bits::compare(&a, &b),
                _ => Ordering::Equal,
            }
        }
        (Value::Tuple(a), Value::Tuple(b)) => {
            a.len().cmp(&b.len()).then_with(|| elements(a, b, exact))
        }
        (Value::Map(a), Value::Map(b)) => a.len().cmp(&b.len()).then_with(|| {
            let keys = a
                .iter()
                .zip(b)
                .map(|((x, _), (y, _))| compare_exact(x, y))
                .find(|ordering| ordering.is_ne())
                .unwrap_or(Ordering::Equal);
            keys.then_with(|| {
                a.iter()
                    .zip(b)
                    .map(|((_, x), (_, y))| order(x, y, exact))
                    .find(|ordering| ordering.is_ne())
                    .unwrap_or(Ordering::Equal)
            })
        }),
        (
            Value::List {
                items: a,
                tail: a_tail,
            },
            Value::List {
                items: b,
                tail: b_tail,
            },
        ) => lists(a, a_tail.as_deref(), b, b_tail.as_deref(), exact),
        (Value::PatternRef(a), Value::PatternRef(b)) => a.identity.cmp(&b.identity),
        (Value::Fun(a), Value::Fun(b)) => a
            .arity()
            .cmp(&b.arity())
            .then_with(|| Rc::as_ptr(a).cmp(&Rc::as_ptr(b))),
        _ => rank(left).cmp(&rank(right)),
    }
}

fn elements(a: &[Value], b: &[Value], exact: bool) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(x, y)| order(x, y, exact))
        .find(|ordering| ordering.is_ne())
        .unwrap_or(Ordering::Equal)
}

/// Two lists cell by cell: the first cells that differ decide. A list
/// that runs out of cells first ends in its tail, `[]` for a proper list,
/// which compares with the cells the other has left; two that run out
/// together compare their tails.
fn lists(
    a: &[Value],
    a_tail: Option<&Value>,
    b: &[Value],
    b_tail: Option<&Value>,
    exact: bool,
) -> Ordering {
    for (x, y) in a.iter().zip(b) {
        let ordering = order(x, y, exact);
        if ordering.is_ne() {
            return ordering;
        }
    }
    let shared = a.len().min(b.len());
    let (a_rest, b_rest) = (&a[shared..], &b[shared..]);
    let cells = |items: &[Value], tail: Option<&Value>| Value::List {
        items: items.to_vec(),
        tail: tail.map(|tail| Box::new(tail.clone())),
    };
    match (a_tail, b_tail) {
        _ if !a_rest.is_empty() => match b_tail {
            // `[]` comes before any list with a cell.
            None => Ordering::Greater,
            Some(tail) => order(&cells(a_rest, a_tail), tail, exact),
        },
        _ if !b_rest.is_empty() => match a_tail {
            None => Ordering::Less,
            Some(tail) => order(tail, &cells(b_rest, b_tail), exact),
        },
        (None, None) => Ordering::Equal,
        (Some(a_tail), None) => order(a_tail, &Value::list(Vec::new()), exact),
        (None, Some(b_tail)) => order(&Value::list(Vec::new()), b_tail, exact),
        (Some(a_tail), Some(b_tail)) => order(a_tail, b_tail, exact),
    }
}

fn floats(a: f64, b: f64, exact: bool) -> Ordering {
    match a.partial_cmp(&b) {
        // Only an exact comparison tells -0.0 from 0.0.
        Some(Ordering::Equal) if exact => a.is_sign_positive().cmp(&b.is_sign_positive()),
        Some(ordering) => ordering,
        None => Ordering::Equal,
    }
}

/// Two numbers, or `None` when either is not one.
fn numbers(left: &Value, right: &Value, exact: bool) -> Option<Ordering> {
    Some(match (left, right) {
        (Value::Int(a), Value::Int(b)) => a.cmp(b),
        (Value::Float(a), Value::Float(b)) => floats(*a, *b, exact),
        (Value::Float(a), integer) => mixed(&integer.as_big()?, *a, exact).reverse(),
        (integer, Value::Float(b)) => mixed(&integer.as_big()?, *b, exact),
        _ => left.as_big()?.compare(&right.as_big()?),
    })
}

/// An integer against a float, compared exactly, whatever their sizes;
/// exactly, an integer comes first when they are the same number.
fn mixed(int: &Big, float: f64, exact: bool) -> Ordering {
    let floor = float.floor();
    let Some(below) = Big::from_integral_f64(floor) else {
        return Ordering::Equal;
    };
    let ordering = match int.compare(&below) {
        // The integer is the float's floor, below a float with a fraction.
        Ordering::Equal if float != floor => Ordering::Less,
        ordering => ordering,
    };
    match ordering {
        Ordering::Equal if exact => Ordering::Less,
        ordering => ordering,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: Vec<Value>) -> Value {
        Value::list(items)
    }

    #[test]
    fn classes_compare_in_erlang_s_order() {
        let ascending = [
            Value::Int(5),
            Value::atom("a"),
            Value::tuple(vec![]),
            Value::map(vec![]),
            list(vec![]),
            list(vec![Value::Int(1)]),
            Value::Binary(Vec::new()),
        ];
        for pair in ascending.windows(2) {
            assert_eq!(compare(&pair[0], &pair[1]), Ordering::Less, "{pair:?}");
            assert_eq!(compare(&pair[1], &pair[0]), Ordering::Greater, "{pair:?}");
        }
    }

    #[test]
    fn lists_compare_cell_by_cell_and_end_in_their_tails() {
        let one_two = list(vec![Value::Int(1), Value::Int(2)]);
        assert_eq!(compare(&one_two, &one_two.clone()), Ordering::Equal);
        assert_eq!(
            compare(&one_two, &list(vec![Value::Int(1)])),
            Ordering::Greater
        );
        assert_eq!(
            compare(&list(vec![]), &list(vec![Value::Int(1)])),
            Ordering::Less
        );
        // [1 | 2] against [1, 2]: the tail 2 against the list [2].
        let improper = Value::List {
            items: vec![Value::Int(1)],
            tail: Some(Box::new(Value::Int(2))),
        };
        assert_eq!(compare(&improper, &one_two), Ordering::Less);
        assert_eq!(compare(&improper, &improper.clone()), Ordering::Equal);
    }

    #[test]
    fn integers_and_floats_differ_only_exactly() {
        assert!(equal(&Value::Int(1), &Value::Float(1.0)));
        assert!(!exactly_equal(&Value::Int(1), &Value::Float(1.0)));
        assert_eq!(
            compare_exact(&Value::Int(1), &Value::Float(1.0)),
            Ordering::Less
        );
        assert_eq!(compare(&Value::Int(1), &Value::Float(1.5)), Ordering::Less);
        assert_eq!(
            compare(&Value::Int(-1), &Value::Float(-1.5)),
            Ordering::Greater
        );
        assert!(equal(&Value::Float(0.0), &Value::Float(-0.0)));
        assert!(!exactly_equal(&Value::Float(0.0), &Value::Float(-0.0)));
    }
}
