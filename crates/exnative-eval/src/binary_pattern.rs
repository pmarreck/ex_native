//! Compile-time :binary patterns. Scan a reversed trie from right to left
//! so each position records the longest match starting there. A forward
//! pass can then choose disjoint matches without retrying shorter prefixes.

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Evaluated, Value, error};

#[derive(Debug, Default)]
struct State {
    edges: BTreeMap<u8, usize>,
    fallback: usize,
    longest: usize,
}

#[derive(Debug)]
pub struct Pattern {
    pub(crate) identity: u64,
    tag: &'static str,
    states: Vec<State>,
}

fn badarg<T>() -> Evaluated<T> {
    error(Value::atom("badarg"))
}

pub(crate) fn compile(input: &Value) -> Evaluated<Value> {
    let pattern = Pattern::new(input)?;
    Ok(Value::tuple(vec![
        Value::atom(pattern.tag),
        Value::PatternRef(Rc::new(pattern)),
    ]))
}

pub(crate) fn matches(subject: &Value, input: &Value) -> Evaluated<Value> {
    let Value::Binary(bytes) = subject else {
        return badarg();
    };
    if let Value::Tuple(parts) = input {
        let [Value::Atom(tag), Value::PatternRef(pattern)] = parts.as_slice() else {
            return badarg();
        };
        if tag != pattern.tag {
            return badarg();
        }
        return Ok(pattern.find(bytes));
    }
    Ok(Pattern::new(input)?.find(bytes))
}

impl Pattern {
    fn new(input: &Value) -> Evaluated<Self> {
        let needles = match input {
            Value::Binary(_) => std::slice::from_ref(input),
            Value::List { items, tail: None } if !items.is_empty() => items.as_slice(),
            _ => return badarg(),
        };
        let mut states = vec![State::default()];
        for needle in needles {
            let Value::Binary(bytes) = needle else {
                return badarg();
            };
            if bytes.is_empty() {
                return badarg();
            }
            let mut at = 0;
            for &byte in bytes.iter().rev() {
                let next = states.len();
                at = *states[at].edges.entry(byte).or_insert(next);
                if at == next {
                    states.push(State::default());
                }
            }
            states[at].longest = bytes.len();
        }
        // Breadth first: the fallback of each child is always shallower,
        // so its own longest suffix has already been computed.
        let mut queue: VecDeque<_> = states[0].edges.values().map(|&child| (child, 0)).collect();
        while let Some((parent, fallback)) = queue.pop_front() {
            states[parent].fallback = fallback;
            states[parent].longest = states[parent].longest.max(states[fallback].longest);
            for (&byte, &child) in &states[parent].edges {
                queue.push_back((child, advance(&states, fallback, byte)));
            }
        }
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        let Ok(identity) =
            NEXT_ID.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        else {
            return error(Value::atom("system_limit"));
        };
        Ok(Self {
            identity,
            tag: if needles.len() == 1 { "bm" } else { "ac" },
            states,
        })
    }

    fn find(&self, bytes: &[u8]) -> Value {
        let mut lengths = vec![0; bytes.len()];
        let mut state = 0;
        for (offset, &byte) in bytes.iter().enumerate().rev() {
            state = advance(&self.states, state, byte);
            lengths[offset] = self.states[state].longest;
        }
        let mut found = Vec::new();
        let mut offset = 0;
        while offset < lengths.len() {
            let length = lengths[offset];
            if length != 0 {
                found.push(Value::tuple(vec![
                    Value::Int(offset as i64),
                    Value::Int(length as i64),
                ]));
            }
            offset += length.max(1);
        }
        Value::list(found)
    }
}

fn advance(states: &[State], mut state: usize, byte: u8) -> usize {
    loop {
        if let Some(&next) = states[state].edges.get(&byte) {
            return next;
        }
        if state == 0 {
            return 0;
        }
        state = states[state].fallback;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::order::exactly_equal;

    #[test]
    fn a_reference_cannot_escape_through_inspect() {
        let compiled = compile(&Value::Binary(vec![b':'])).unwrap();
        let result = crate::kernel::call("inspect", vec![Value::list(vec![compiled])]);
        assert!(matches!(result, Err(crate::Stop::Unsupported(_))));
    }

    // A leading one encodes length. All words through three bytes as
    // needles and six bytes as subjects, including empty subjects.
    fn word(n: u32) -> Vec<u8> {
        (0..n.ilog2()).map(|i| ((n >> i) & 1) as u8).collect()
    }

    #[test]
    fn overlapping_pairs_match_leftmost_longest_in_either_order() {
        for a in 2..16 {
            for b in 2..16 {
                let pair = [word(a), word(b)];
                let input = Value::list(pair.iter().cloned().map(Value::Binary).collect());
                let compiled = compile(&input).unwrap();
                assert!(compiled.to_term().is_none());
                for n in 1..128 {
                    let bytes = word(n);
                    let mut at = 0;
                    let mut expected = Vec::new();
                    while at < bytes.len() {
                        let length = pair
                            .iter()
                            .filter(|p| bytes[at..].starts_with(p))
                            .map(Vec::len)
                            .max();
                        if let Some(length) = length {
                            expected.push(Value::tuple(vec![
                                Value::Int(at as i64),
                                Value::Int(length as i64),
                            ]));
                            at += length;
                        } else {
                            at += 1;
                        }
                    }
                    let got = matches(&Value::Binary(bytes), &compiled).unwrap();
                    assert!(exactly_equal(&got, &Value::list(expected)), "{a} {b} {n}");
                }
            }
        }
    }
}
