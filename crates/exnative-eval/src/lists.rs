//! The functions of `:lists` the evaluator runs natively, on the
//! arguments they take. Erlang raises for others in ways that differ
//! function by function (`badarg`, `function_clause`, `case_clause`), so
//! arguments of the wrong shape stop the evaluator rather than guess.
//!
//! Where Erlang's documentation says elements "compare equal", as the key
//! functions do, equality is arithmetic (`1 == 1.0`); where it says they
//! match, as `member` and `delete` do, it is exact.

use std::cmp::Ordering;

use crate::erlang;
use crate::eval::Frame;
use crate::order::{compare, equal, exactly_equal};
use crate::value::{Value, cons};
use crate::{Evaluated, unsupported};

fn items(value: &Value) -> Option<&[Value]> {
    match value {
        Value::List { items, tail: None } => Some(items),
        _ => None,
    }
}

fn index(value: &Value) -> Option<usize> {
    match value {
        Value::Int(index) => usize::try_from(*index).ok(),
        _ => None,
    }
}

/// The `n`th element of a tuple, counted from 1.
fn element(tuple: &Value, n: usize) -> Option<&Value> {
    match tuple {
        Value::Tuple(items) if n >= 1 => items.get(n - 1),
        _ => None,
    }
}

impl Frame<'_> {
    /// `:lists.function(args)`.
    pub(crate) fn lists(&self, function: &str, args: Vec<Value>) -> Evaluated<Value> {
        match self.lists_call(function, &args)? {
            Some(value) => Ok(value),
            None => unsupported(format!(
                ":lists.{function}/{} on arguments the evaluator does not take",
                args.len()
            )),
        }
    }

    /// A boolean a predicate returns, or `None` for anything else.
    fn holds(&self, predicate: &Value, item: &Value) -> Evaluated<Option<bool>> {
        Ok(self
            .apply(predicate.clone(), vec![item.clone()])?
            .as_boolean())
    }

    fn lists_call(&self, function: &str, args: &[Value]) -> Evaluated<Option<Value>> {
        let list = |items: Vec<Value>| Ok(Some(Value::list(items)));
        Ok(Some(match (function, args) {
            ("reverse", [l]) => match items(l) {
                Some(l) => Value::list(l.iter().rev().cloned().collect()),
                None => return Ok(None),
            },
            ("reverse", [l, tail]) => match items(l) {
                Some(l) => cons(l.iter().rev().cloned().collect(), tail.clone()),
                None => return Ok(None),
            },
            ("member", [x, l]) => match items(l) {
                Some(l) => Value::boolean(l.iter().any(|item| exactly_equal(item, x))),
                None => return Ok(None),
            },
            ("delete", [x, l]) => match items(l) {
                Some(l) => {
                    let mut kept = l.to_vec();
                    if let Some(at) = kept.iter().position(|item| exactly_equal(item, x)) {
                        kept.remove(at);
                    }
                    Value::list(kept)
                }
                None => return Ok(None),
            },
            ("keyfind" | "keymember" | "keydelete" | "keytake", [key, n, l]) => {
                let (Some(n), Some(l)) = (index(n), items(l)) else {
                    return Ok(None);
                };
                let found = l
                    .iter()
                    .position(|tuple| element(tuple, n).is_some_and(|item| equal(item, key)));
                match (function, found) {
                    ("keyfind", Some(at)) => l[at].clone(),
                    ("keymember", found) => Value::boolean(found.is_some()),
                    ("keydelete", found) => {
                        let mut kept = l.to_vec();
                        if let Some(at) = found {
                            kept.remove(at);
                        }
                        Value::list(kept)
                    }
                    ("keytake", Some(at)) => {
                        let mut kept = l.to_vec();
                        let taken = kept.remove(at);
                        Value::tuple(vec![Value::atom("value"), taken, Value::list(kept)])
                    }
                    _ => Value::boolean(false),
                }
            }
            ("keyreplace" | "keystore", [key, n, l, new]) => {
                let (Some(n), Some(l)) = (index(n), items(l)) else {
                    return Ok(None);
                };
                if !matches!(new, Value::Tuple(_)) {
                    return Ok(None);
                }
                let mut kept = l.to_vec();
                match kept
                    .iter()
                    .position(|tuple| element(tuple, n).is_some_and(|item| equal(item, key)))
                {
                    Some(at) => kept[at] = new.clone(),
                    None if function == "keystore" => kept.push(new.clone()),
                    None => {}
                }
                Value::list(kept)
            }
            ("append", [a, b]) => return Ok(erlang::call("++", vec![a.clone(), b.clone()]).ok()),
            ("append", [lists]) => {
                let Some(lists) = items(lists) else {
                    return Ok(None);
                };
                let mut all = Vec::new();
                for l in lists {
                    let Some(l) = items(l) else {
                        return Ok(None);
                    };
                    all.extend_from_slice(l);
                }
                Value::list(all)
            }
            ("flatten", [l]) => {
                let mut flat = Vec::new();
                if !flatten(l, &mut flat) {
                    return Ok(None);
                }
                Value::list(flat)
            }
            ("foldl" | "foldr", [f, acc, l]) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                let mut acc = acc.clone();
                let ordered: Box<dyn Iterator<Item = &Value>> = if function == "foldl" {
                    Box::new(l.iter())
                } else {
                    Box::new(l.iter().rev())
                };
                for item in ordered {
                    acc = self.apply(f.clone(), vec![item.clone(), acc])?;
                }
                acc
            }
            ("map" | "flatmap", [f, l]) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                let mut mapped = Vec::with_capacity(l.len());
                for item in l {
                    let result = self.apply(f.clone(), vec![item.clone()])?;
                    if function == "flatmap" {
                        let Some(more) = items(&result) else {
                            return Ok(None);
                        };
                        mapped.extend_from_slice(more);
                    } else {
                        mapped.push(result);
                    }
                }
                Value::list(mapped)
            }
            (
                "filter" | "partition" | "takewhile" | "dropwhile" | "splitwith" | "any" | "all",
                [f, l],
            ) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                let mut verdicts = Vec::with_capacity(l.len());
                for item in l {
                    // Each predicate decides as far as the function reads.
                    let Some(verdict) = self.holds(f, item)? else {
                        return Ok(None);
                    };
                    verdicts.push(verdict);
                    let stop = match function {
                        "takewhile" | "dropwhile" | "splitwith" => !verdict,
                        "any" => verdict,
                        "all" => !verdict,
                        _ => false,
                    };
                    if stop {
                        break;
                    }
                }
                let held = |at: usize| verdicts.get(at).copied();
                let prefix = verdicts.iter().take_while(|verdict| **verdict).count();
                match function {
                    "filter" => Value::list(
                        l.iter()
                            .enumerate()
                            .filter(|(at, _)| held(*at) == Some(true))
                            .map(|(_, item)| item.clone())
                            .collect(),
                    ),
                    "partition" => {
                        let (yes, no): (Vec<_>, Vec<_>) = l
                            .iter()
                            .enumerate()
                            .partition(|(at, _)| held(*at) == Some(true));
                        Value::tuple(vec![
                            Value::list(yes.into_iter().map(|(_, item)| item.clone()).collect()),
                            Value::list(no.into_iter().map(|(_, item)| item.clone()).collect()),
                        ])
                    }
                    "takewhile" => Value::list(l[..prefix].to_vec()),
                    "dropwhile" => Value::list(l[prefix..].to_vec()),
                    "splitwith" => Value::tuple(vec![
                        Value::list(l[..prefix].to_vec()),
                        Value::list(l[prefix..].to_vec()),
                    ]),
                    "any" => Value::boolean(verdicts.contains(&true)),
                    _ => Value::boolean(!verdicts.contains(&false)),
                }
            }
            ("foreach", [f, l]) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                for item in l {
                    self.apply(f.clone(), vec![item.clone()])?;
                }
                Value::atom("ok")
            }
            ("mapfoldl", [f, acc, l]) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                let (mut mapped, mut acc) = (Vec::with_capacity(l.len()), acc.clone());
                for item in l {
                    match self.apply(f.clone(), vec![item.clone(), acc])? {
                        Value::Tuple(pair) if pair.len() == 2 => {
                            let mut pair = pair.into_iter();
                            mapped.extend(pair.next());
                            acc = pair.next().unwrap_or_else(Value::nil);
                        }
                        _ => return Ok(None),
                    }
                }
                Value::tuple(vec![Value::list(mapped), acc])
            }
            // Stable sorts in term order; usort keeps the first of elements
            // that compare equal.
            ("sort", [l]) => match items(l) {
                Some(l) => {
                    let mut sorted = l.to_vec();
                    sorted.sort_by(compare);
                    Value::list(sorted)
                }
                None => return Ok(None),
            },
            ("usort", [l]) => match items(l) {
                Some(l) => {
                    let mut sorted = l.to_vec();
                    sorted.sort_by(compare);
                    sorted.dedup_by(|later, earlier| equal(later, earlier));
                    Value::list(sorted)
                }
                None => return Ok(None),
            },
            ("keysort", [n, l]) => {
                let (Some(n), Some(l)) = (index(n), items(l)) else {
                    return Ok(None);
                };
                if l.iter().any(|tuple| element(tuple, n).is_none()) {
                    return Ok(None);
                }
                let mut sorted = l.to_vec();
                sorted.sort_by(|a, b| match (element(a, n), element(b, n)) {
                    (Some(a), Some(b)) => compare(a, b),
                    _ => Ordering::Equal,
                });
                Value::list(sorted)
            }
            ("uniq", [l]) => match items(l) {
                Some(l) => {
                    let mut kept: Vec<Value> = Vec::new();
                    for item in l {
                        if !kept.iter().any(|earlier| exactly_equal(earlier, item)) {
                            kept.push(item.clone());
                        }
                    }
                    Value::list(kept)
                }
                None => return Ok(None),
            },
            ("seq", [Value::Int(from), Value::Int(to)]) if *to >= from - 1 => {
                return list((*from..=*to).map(Value::Int).collect());
            }
            ("seq", [Value::Int(from), Value::Int(to), Value::Int(step)]) if *step != 0 => {
                let count = (to - from) / step + 1;
                if count < 0 {
                    return Ok(None);
                }
                return list((0..count).map(|k| Value::Int(from + k * step)).collect());
            }
            ("nth", [n, l]) => match (index(n), items(l)) {
                (Some(n), Some(l)) if n >= 1 && n <= l.len() => l[n - 1].clone(),
                _ => return Ok(None),
            },
            ("nthtail", [n, l]) => match (index(n), items(l)) {
                (Some(n), Some(l)) if n <= l.len() => Value::list(l[n..].to_vec()),
                _ => return Ok(None),
            },
            ("last", [l]) => match items(l).and_then(<[Value]>::last) {
                Some(last) => last.clone(),
                None => return Ok(None),
            },
            ("droplast", [l]) => match items(l) {
                Some([rest @ .., _]) => Value::list(rest.to_vec()),
                _ => return Ok(None),
            },
            ("sum", [l]) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                let mut sum = Value::Int(0);
                for item in l {
                    sum = erlang::call("+", vec![sum, item.clone()])?;
                }
                sum
            }
            ("max" | "min", [l]) => {
                let Some(first) = items(l).and_then(<[Value]>::first) else {
                    return Ok(None);
                };
                let mut best = first;
                for item in items(l).unwrap_or_default() {
                    let ordering = compare(item, best);
                    if (function == "max" && ordering == Ordering::Greater)
                        || (function == "min" && ordering == Ordering::Less)
                    {
                        best = item;
                    }
                }
                best.clone()
            }
            ("zip", [a, b]) => match (items(a), items(b)) {
                (Some(a), Some(b)) if a.len() == b.len() => Value::list(
                    a.iter()
                        .zip(b)
                        .map(|(x, y)| Value::tuple(vec![x.clone(), y.clone()]))
                        .collect(),
                ),
                _ => return Ok(None),
            },
            ("unzip", [l]) => {
                let Some(l) = items(l) else {
                    return Ok(None);
                };
                let (mut firsts, mut seconds) = (Vec::new(), Vec::new());
                for pair in l {
                    let Value::Tuple(pair) = pair else {
                        return Ok(None);
                    };
                    let [first, second] = pair.as_slice() else {
                        return Ok(None);
                    };
                    firsts.push(first.clone());
                    seconds.push(second.clone());
                }
                Value::tuple(vec![Value::list(firsts), Value::list(seconds)])
            }
            ("split", [n, l]) => match (index(n), items(l)) {
                (Some(n), Some(l)) if n <= l.len() => Value::tuple(vec![
                    Value::list(l[..n].to_vec()),
                    Value::list(l[n..].to_vec()),
                ]),
                _ => return Ok(None),
            },
            ("sublist", [l, n]) => match (items(l), index(n)) {
                (Some(l), Some(n)) => Value::list(l[..n.min(l.len())].to_vec()),
                _ => return Ok(None),
            },
            ("duplicate", [n, x]) => match index(n) {
                Some(n) => Value::list(vec![x.clone(); n]),
                None => return Ok(None),
            },
            ("prefix" | "suffix", [a, b]) => match (items(a), items(b)) {
                (Some(a), Some(b)) if a.len() <= b.len() => {
                    let part = if function == "prefix" {
                        &b[..a.len()]
                    } else {
                        &b[b.len() - a.len()..]
                    };
                    Value::boolean(a.iter().zip(part).all(|(x, y)| exactly_equal(x, y)))
                }
                (Some(_), Some(_)) => Value::boolean(false),
                _ => return Ok(None),
            },
            ("subtract", [a, b]) => return Ok(erlang::call("--", vec![a.clone(), b.clone()]).ok()),
            ("enumerate", [l]) => match items(l) {
                Some(l) => Value::list(
                    l.iter()
                        .enumerate()
                        .map(|(at, item)| {
                            Value::tuple(vec![Value::Int(at as i64 + 1), item.clone()])
                        })
                        .collect(),
                ),
                None => return Ok(None),
            },
            _ => {
                return unsupported(format!(
                    ":lists.{function}/{}, which the evaluator does not run yet",
                    args.len()
                ));
            }
        }))
    }
}

/// The elements of a deep list, in order; false for one that is not
/// proper.
fn flatten(value: &Value, into: &mut Vec<Value>) -> bool {
    let Some(l) = items(value) else {
        return false;
    };
    for item in l {
        if matches!(item, Value::List { .. }) {
            if !flatten(item, into) {
                return false;
            }
        } else {
            into.push(item.clone());
        }
    }
    true
}
