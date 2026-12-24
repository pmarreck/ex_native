//! Higher-order `Enum` and `Map` builtins for compile-time evaluation.

use crate::comprehensions::elements_in;
use crate::eval::Frame;
use crate::{Evaluated, Value, unsupported};

impl Frame<'_> {
    pub(super) fn enum_map(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        elements_in(input.clone(), self.program.deterministic_map_order())?
            .map(|item| self.apply(callback.clone(), vec![item]))
            .collect::<Evaluated<_>>()
            .map(Value::list)
    }

    pub(super) fn enum_map_intersperse(
        &self,
        input: &Value,
        separator: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        let mut out = Vec::new();
        for (idx, item) in
            elements_in(input.clone(), self.program.deterministic_map_order())?.enumerate()
        {
            if idx > 0 {
                out.push(separator.clone());
            }
            out.push(self.apply(callback.clone(), vec![item])?);
        }
        Ok(Value::list(out))
    }

    pub(super) fn enum_find_value(
        &self,
        input: &Value,
        default: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let val = self.apply(callback.clone(), vec![item])?;
            if !matches!(&val, Value::Atom(a) if a == "false" || a == "nil") {
                return Ok(val);
            }
        }
        Ok(default.clone())
    }

    pub(super) fn enum_take(&self, input: &Value, count: i64) -> Evaluated<Value> {
        let items: Vec<Value> =
            elements_in(input.clone(), self.program.deterministic_map_order())?.collect();
        let taken = if count >= 0 {
            items.into_iter().take(count as usize).collect()
        } else {
            let n = count.unsigned_abs() as usize;
            let start = items.len().saturating_sub(n);
            items.into_iter().skip(start).collect()
        };
        Ok(Value::list(taken))
    }

    pub(super) fn enum_drop(&self, input: &Value, count: i64) -> Evaluated<Value> {
        let items: Vec<Value> =
            elements_in(input.clone(), self.program.deterministic_map_order())?.collect();
        let kept = if count >= 0 {
            items.into_iter().skip(count as usize).collect()
        } else {
            let n = count.unsigned_abs() as usize;
            let keep = items.len().saturating_sub(n);
            items.into_iter().take(keep).collect()
        };
        Ok(Value::list(kept))
    }

    pub(super) fn enum_at(&self, input: &Value, index: i64, default: &Value) -> Evaluated<Value> {
        let items: Vec<Value> =
            elements_in(input.clone(), self.program.deterministic_map_order())?.collect();
        let resolved = if index >= 0 {
            usize::try_from(index).ok()
        } else {
            items.len().checked_sub(index.unsigned_abs() as usize)
        };
        Ok(resolved
            .and_then(|idx| items.into_iter().nth(idx))
            .unwrap_or_else(|| default.clone()))
    }

    pub(super) fn enum_map_reduce(
        &self,
        input: &Value,
        acc: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        let mut current = acc.clone();
        let mut out = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let pair = self.apply(callback.clone(), vec![item, current])?;
            let Value::Tuple(mut parts) = pair else {
                return unsupported("Enum.map_reduce/3 callback returning a non-pair");
            };
            if parts.len() != 2 {
                return unsupported("Enum.map_reduce/3 callback returning a non-pair");
            }
            current = parts.pop().unwrap();
            out.push(parts.pop().unwrap());
        }
        Ok(Value::tuple(vec![Value::list(out), current]))
    }

    pub(super) fn enum_flat_map_reduce(
        &self,
        input: &Value,
        acc: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        let mut current = acc.clone();
        let mut out = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let pair = self.apply(callback.clone(), vec![item, current])?;
            let Value::Tuple(mut parts) = pair else {
                return unsupported("Enum.flat_map_reduce/3 callback returning a non-pair");
            };
            if parts.len() != 2 {
                return unsupported("Enum.flat_map_reduce/3 callback returning a non-pair");
            }
            current = parts.pop().unwrap();
            let head = parts.pop().unwrap();
            if matches!(&head, Value::Atom(a) if a == "halt") {
                break;
            }
            out.extend(elements_in(head, self.program.deterministic_map_order())?);
        }
        Ok(Value::tuple(vec![Value::list(out), current]))
    }

    pub(super) fn enum_map_join(
        &self,
        input: &Value,
        sep: &[u8],
        callback: &Value,
    ) -> Evaluated<Value> {
        let mut out = Vec::new();
        for (idx, item) in
            elements_in(input.clone(), self.program.deterministic_map_order())?.enumerate()
        {
            if idx > 0 {
                out.extend_from_slice(sep);
            }
            let val = self.apply(callback.clone(), vec![item])?;
            match val {
                Value::Binary(b) => out.extend_from_slice(&b),
                Value::Atom(a) if a == "nil" => {}
                Value::Atom(a) => out.extend_from_slice(a.as_bytes()),
                Value::Int(n) => out.extend_from_slice(n.to_string().as_bytes()),
                Value::Big(b) => out.extend_from_slice(b.to_decimal().as_bytes()),
                Value::List { .. } => {
                    if let Value::Binary(b) = super::helpers::chardata_to_string(&val)? {
                        out.extend_from_slice(&b);
                    }
                }
                _ => return unsupported("Enum.map_join callback returned non-String.Chars value"),
            }
        }
        Ok(Value::Binary(out))
    }

    pub(super) fn enum_each(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            self.apply(callback.clone(), vec![item])?;
        }
        Ok(Value::atom("ok"))
    }

    pub(super) fn enum_sort(&self, input: &Value, sorter: Option<&Value>) -> Evaluated<Value> {
        let mut items: Vec<Value> =
            elements_in(input.clone(), self.program.deterministic_map_order())?.collect();
        let desc = matches!(sorter, Some(Value::Atom(a)) if a == "desc");
        if let Some(other) = sorter
            && !matches!(other, Value::Atom(a) if a == "asc" || a == "desc")
        {
            return unsupported("Enum.sort with a custom sorter function");
        }
        items.sort_by(|a, b| {
            let ord = crate::order::compare(a, b);
            if desc { ord.reverse() } else { ord }
        });
        Ok(Value::list(items))
    }

    pub(super) fn enum_sort_by(
        &self,
        input: &Value,
        mapper: &Value,
        sorter: Option<&Value>,
    ) -> Evaluated<Value> {
        let desc = matches!(sorter, Some(Value::Atom(a)) if a == "desc");
        if let Some(other) = sorter
            && !matches!(other, Value::Atom(a) if a == "asc" || a == "desc")
        {
            return unsupported("Enum.sort_by with a custom sorter function");
        }
        let mut keyed: Vec<(Value, Value)> = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let key = self.apply(mapper.clone(), vec![item.clone()])?;
            keyed.push((key, item));
        }
        keyed.sort_by(|(a, _), (b, _)| {
            let ord = crate::order::compare(a, b);
            if desc { ord.reverse() } else { ord }
        });
        Ok(Value::list(keyed.into_iter().map(|(_, v)| v).collect()))
    }

    pub(super) fn enum_uniq_by(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        let mut seen: Vec<Value> = Vec::new();
        let mut out = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let key = self.apply(callback.clone(), vec![item.clone()])?;
            if !seen.iter().any(|s| crate::order::exactly_equal(s, &key)) {
                seen.push(key);
                out.push(item);
            }
        }
        Ok(Value::list(out))
    }

    pub(super) fn enum_reduce(
        &self,
        input: &Value,
        acc: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        let mut current = acc.clone();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            current = self.apply(callback.clone(), vec![item, current])?;
        }
        Ok(current)
    }

    pub(super) fn enum_reduce_while(
        &self,
        input: &Value,
        acc: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        let mut current = acc.clone();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let res = self.apply(callback.clone(), vec![item, current])?;
            let Value::Tuple(mut parts) = res else {
                return unsupported("Enum.reduce_while/3 callback returning a non-pair");
            };
            if parts.len() != 2 {
                return unsupported("Enum.reduce_while/3 callback returning a non-pair");
            }
            let next = parts.pop().unwrap();
            match parts.pop().unwrap() {
                Value::Atom(tag) if tag == "cont" => current = next,
                Value::Atom(tag) if tag == "halt" => return Ok(next),
                _ => {
                    return unsupported("Enum.reduce_while/3 callback tag other than :cont/:halt");
                }
            }
        }
        Ok(current)
    }

    pub(super) fn enum_split_while(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut taking = true;
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            if taking {
                let keep = self.apply(callback.clone(), vec![item.clone()])?;
                if matches!(&keep, Value::Atom(a) if a == "false" || a == "nil") {
                    taking = false;
                    right.push(item);
                } else {
                    left.push(item);
                }
            } else {
                right.push(item);
            }
        }
        Ok(Value::tuple(vec![Value::list(left), Value::list(right)]))
    }

    pub(super) fn enum_split_with(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        let mut yes = Vec::new();
        let mut no = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let val = self.apply(callback.clone(), vec![item.clone()])?;
            if matches!(&val, Value::Atom(a) if a == "false" || a == "nil") {
                no.push(item);
            } else {
                yes.push(item);
            }
        }
        Ok(Value::tuple(vec![Value::list(yes), Value::list(no)]))
    }

    pub(super) fn enum_group_by(
        &self,
        input: &Value,
        key_fun: &Value,
        val_fun: Option<&Value>,
    ) -> Evaluated<Value> {
        let mut groups: Vec<(Value, Vec<Value>)> = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let key = self.apply(key_fun.clone(), vec![item.clone()])?;
            let val = match val_fun {
                Some(fun) => self.apply(fun.clone(), vec![item])?,
                None => item,
            };
            if let Some((_, bucket)) = groups
                .iter_mut()
                .find(|(k, _)| crate::order::exactly_equal(k, &key))
            {
                bucket.push(val);
            } else {
                groups.push((key, vec![val]));
            }
        }
        let entries = groups
            .into_iter()
            .map(|(k, bucket)| (k, Value::list(bucket)))
            .collect();
        Ok(Value::map(entries))
    }

    pub(super) fn enum_all(&self, input: &Value, callback: Option<&Value>) -> Evaluated<Value> {
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let val = match callback {
                Some(fun) => self.apply(fun.clone(), vec![item])?,
                None => item,
            };
            if matches!(&val, Value::Atom(a) if a == "false" || a == "nil") {
                return Ok(Value::boolean(false));
            }
        }
        Ok(Value::boolean(true))
    }

    pub(super) fn enum_any(&self, input: &Value, callback: Option<&Value>) -> Evaluated<Value> {
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let val = match callback {
                Some(fun) => self.apply(fun.clone(), vec![item])?,
                None => item,
            };
            if !matches!(&val, Value::Atom(a) if a == "false" || a == "nil") {
                return Ok(Value::boolean(true));
            }
        }
        Ok(Value::boolean(false))
    }

    pub(super) fn enum_filter(
        &self,
        input: &Value,
        callback: &Value,
        keep_truthy: bool,
    ) -> Evaluated<Value> {
        let mut out = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let val = self.apply(callback.clone(), vec![item.clone()])?;
            let truthy = !matches!(&val, Value::Atom(a) if a == "false" || a == "nil");
            if truthy == keep_truthy {
                out.push(item);
            }
        }
        Ok(Value::list(out))
    }

    pub(super) fn enum_find(
        &self,
        input: &Value,
        default: &Value,
        callback: &Value,
    ) -> Evaluated<Value> {
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let val = self.apply(callback.clone(), vec![item.clone()])?;
            if !matches!(&val, Value::Atom(a) if a == "false" || a == "nil") {
                return Ok(item);
            }
        }
        Ok(default.clone())
    }

    pub(super) fn map_new(&self, input: &Value, callback: &Value) -> Evaluated<Value> {
        let mut map: Vec<(Value, Value)> = Vec::new();
        for item in elements_in(input.clone(), self.program.deterministic_map_order())? {
            let pair = self.apply(callback.clone(), vec![item])?;
            let Value::Tuple(parts) = pair else {
                return unsupported("Map.new/2 callback returning a non-pair");
            };
            let [key, val] = parts.as_slice() else {
                return unsupported("Map.new/2 callback returning a non-pair");
            };
            if let Some(existing) = map
                .iter_mut()
                .find(|(k, _)| crate::order::exactly_equal(k, key))
            {
                existing.1 = val.clone();
            } else {
                map.push((key.clone(), val.clone()));
            }
        }
        Ok(Value::map(map))
    }
}
