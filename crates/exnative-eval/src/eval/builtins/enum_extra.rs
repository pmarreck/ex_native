//! Additional `Enum` builtins and `:exnative_bif` compile-time dispatch.

use crate::comprehensions::elements_in;
use crate::eval::Frame;
use crate::{Evaluated, Value, unsupported};

impl Frame<'_> {
    pub(super) fn enum_extra(&self, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (function, args) {
            ("reduce", [input, callback]) => Some(self.enum_reduce_two(input, callback)),
            ("reduce", [input, acc, callback]) => Some(self.enum_reduce(input, acc, callback)),
            ("reduce_while", [input, acc, callback]) => {
                Some(self.enum_reduce_while(input, acc, callback))
            }
            ("slice", [input, range]) => Some(self.enum_slice_range(input, range)),
            ("slice", [input, Value::Int(start), Value::Int(amount)]) => {
                Some(self.enum_slice(input, *start, *amount))
            }
            ("split", [input, Value::Int(count)]) => Some(super::helpers::enum_split(
                input,
                *count,
                self.program.deterministic_map_order(),
            )),
            ("split_while", [input, callback]) => Some(self.enum_split_while(input, callback)),
            ("split_with", [input, callback]) => Some(self.enum_split_with(input, callback)),
            ("group_by", [input, key_fun]) => Some(self.enum_group_by(input, key_fun, None)),
            ("group_by", [input, key_fun, val_fun]) => {
                Some(self.enum_group_by(input, key_fun, Some(val_fun)))
            }
            ("into", [input, target]) => Some(super::helpers::enum_into(
                input,
                target,
                self.program.deterministic_map_order(),
            )),
            ("into", [input, target, callback]) => {
                Some(self.enum_into_transform(input, target, callback))
            }
            ("fetch!", [input, Value::Int(index)]) => Some(super::helpers::enum_fetch_bang(
                input,
                *index,
                self.program.deterministic_map_order(),
            )),
            ("unzip", [input]) => Some(self.enum_unzip(input)),
            _ => None,
        }
    }

    pub(super) fn exnative_bif(&self, function: &str, args: &[Value]) -> Option<Evaluated<Value>> {
        match (function, args) {
            ("replace_present_key", [key, value, Value::Map(entries)]) => {
                let mut updated = entries.clone();
                if let Some(slot) = updated
                    .iter_mut()
                    .find(|(k, _)| crate::order::exactly_equal(k, key))
                {
                    slot.1 = value.clone();
                } else {
                    updated.push((key.clone(), value.clone()));
                }
                Some(Ok(Value::map(updated)))
            }
            ("map_update", [map, key, fun, fallback]) => Some(self.apply(
                fallback.clone(),
                vec![map.clone(), key.clone(), fun.clone()],
            )),
            ("keysort_first", [list, fallback]) => {
                Some(self.apply(fallback.clone(), vec![list.clone()]))
            }
            ("argument_error", [_]) => Some(Err(crate::Stop::Raised {
                class: crate::Class::Error,
                reason: Value::atom("badarg"),
                origin: None,
            })),
            _ => None,
        }
    }

    fn enum_reduce_two(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        let mut iter = elements_in(input.clone(), self.program.deterministic_map_order())?;
        let Some(mut current) = iter.next() else {
            return Err(crate::Stop::Raised {
                class: crate::Class::Error,
                reason: Value::map(vec![
                    (Value::atom("__exception__"), Value::boolean(true)),
                    (
                        Value::atom("__struct__"),
                        Value::atom("Elixir.Enum.EmptyError"),
                    ),
                    (
                        Value::atom("message"),
                        Value::Binary(b"empty error".to_vec()),
                    ),
                ]),
                origin: None,
            });
        };
        for item in iter {
            current = self.apply(callback.clone(), vec![item, current])?;
        }
        Ok(current)
    }

    fn enum_into_transform(
        &self,
        input: &Value,
        target: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        let mapped = self.enum_map(input, callback)?;
        super::helpers::enum_into(&mapped, target, self.program.deterministic_map_order())
    }

    fn enum_slice(&self, input: &Value, start: i64, amount: i64) -> Evaluated<Value> {
        if amount <= 0 {
            return Ok(Value::list(Vec::new()));
        }
        let items: Vec<Value> =
            elements_in(input.clone(), self.program.deterministic_map_order())?.collect();
        let len = items.len() as i64;
        let begin = if start < 0 {
            (len + start).max(0) as usize
        } else {
            start.min(len) as usize
        };
        let end = (begin + amount as usize).min(items.len());
        Ok(Value::list(items[begin..end].to_vec()))
    }

    fn enum_slice_range(&self, input: &Value, range: &Value) -> Evaluated<Value> {
        let Value::Map(entries) = range else {
            return unsupported("Enum.slice/2 with non-range");
        };
        let get_int = |k: &str| {
            crate::value::get(entries, &Value::atom(k)).and_then(|v| match v {
                Value::Int(n) => Some(*n),
                _ => None,
            })
        };
        let (Some(first), Some(last), Some(step)) =
            (get_int("first"), get_int("last"), get_int("step"))
        else {
            return unsupported("Enum.slice/2 with invalid range");
        };
        if step <= 0 {
            return unsupported("Enum.slice/2 with non-positive step");
        }
        let items: Vec<Value> =
            elements_in(input.clone(), self.program.deterministic_map_order())?.collect();
        let len = items.len() as i64;
        let f = if first < 0 { len + first } else { first };
        let l = if last < 0 { len + last } else { last };
        if f > l || f >= len || l < 0 {
            return Ok(Value::list(Vec::new()));
        }
        let start = f.max(0) as usize;
        let stop = l.min(len - 1) as usize;
        let out: Vec<Value> = items[start..=stop]
            .iter()
            .step_by(step as usize)
            .cloned()
            .collect();
        Ok(Value::list(out))
    }

    fn enum_unzip(&self, input: &Value) -> Evaluated<Value> {
        let mut left = Vec::new();
        let mut right = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let Value::Tuple(mut pair) = item else {
                return unsupported("Enum.unzip/1 on a non-pair element");
            };
            if pair.len() != 2 {
                return unsupported("Enum.unzip/1 on a non-pair element");
            }
            right.push(pair.pop().unwrap());
            left.push(pair.pop().unwrap());
        }
        Ok(Value::tuple(vec![Value::list(left), Value::list(right)]))
    }
}
