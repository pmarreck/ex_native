//! Config merges keyword values recursively. Ordinary lists and scalar
//! values replace the previous setting. Keep the order of surviving old
//! entries followed by the entries in the new list.
use exnative_eval::Value;
use std::collections::{BTreeMap, VecDeque};

fn fields(value: &Value) -> Option<Vec<(&str, &Value)>> {
    let Value::List { items, tail: None } = value else {
        return None;
    };
    items
        .iter()
        .map(|item| {
            let Value::Tuple(pair) = item else {
                return None;
            };
            let [Value::Atom(key), value] = pair.as_slice() else {
                return None;
            };
            Some((key.as_str(), value))
        })
        .collect()
}

pub(super) fn merge(old: &Value, new: &Value) -> Value {
    let (Some(left), Some(right)) = (fields(old), fields(new)) else {
        return new.clone();
    };
    // Duplicate keys pair in occurrence order. Discard any old entries
    // left over for a key that appears at least once in the new list.
    let mut replaced: BTreeMap<_, VecDeque<_>> = right
        .iter()
        .map(|(key, _)| (*key, VecDeque::new()))
        .collect();
    let mut result = Vec::new();
    for (key, value) in left {
        if let Some(queue) = replaced.get_mut(key) {
            queue.push_back(value);
        } else {
            result.push(Value::tuple(vec![Value::atom(key), value.clone()]));
        }
    }
    for (key, value) in right {
        let merged = match replaced.get_mut(key).and_then(VecDeque::pop_front) {
            Some(prior) => merge(prior, value),
            None => value.clone(),
        };
        result.push(Value::tuple(vec![Value::atom(key), merged]));
    }
    Value::list(result)
}
