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
