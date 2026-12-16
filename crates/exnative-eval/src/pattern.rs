//! Patterns: whether a value matches, and what the match binds.
//!
//! A variable in a pattern binds afresh, whatever an earlier run of the
//! same code bound to it, unless the same variable appears earlier in the
//! same pattern, which must then be the same value; `^` reads one bound
//! before. So a match collects its bindings apart and commits them only
//! when the whole pattern matches.

use exnative_syntax::term::Term;

use crate::ast::{atom, list, triple, version};
use crate::eval::Frame;
use crate::order::exactly_equal;
use crate::value::{Bindings, Value, get};
use crate::{Evaluated, unsupported};

impl Frame<'_> {
    /// `pattern = value`.
    pub(crate) fn match_pattern(&mut self, pattern: &Term, value: &Value) -> Evaluated<bool> {
        self.match_all(std::slice::from_ref(pattern), std::slice::from_ref(value))
    }

    /// The patterns of a clause's head against its arguments.
    pub(crate) fn match_all(&mut self, patterns: &[Term], values: &[Value]) -> Evaluated<bool> {
        if patterns.len() != values.len() {
            return Ok(false);
        }
        let mut bound = Bindings::new();
        for (pattern, value) in patterns.iter().zip(values) {
            if !self.matches(pattern, value, &mut bound)? {
                return Ok(false);
            }
        }
        self.bindings.extend(bound);
        Ok(true)
    }

    pub(crate) fn matches(
        &self,
        pattern: &Term,
        value: &Value,
        bound: &mut Bindings,
    ) -> Evaluated<bool> {
        match pattern {
            Term::List { items, tail } => self.match_list(items, tail.as_deref(), value, bound),
            Term::Tuple(items) if items.len() == 2 => match value {
                Value::Tuple(values) if values.len() == 2 => Ok(self
                    .matches(&items[0], &values[0], bound)?
                    && self.matches(&items[1], &values[1], bound)?),
                _ => Ok(false),
            },
            Term::Tuple(_) => self.match_form(pattern, value, bound),
            _ => match Value::from_term(pattern) {
                Some(literal) => Ok(exactly_equal(&literal, value)),
                None => unsupported("a pattern of an integer beyond 64 bits or a bitstring"),
            },
        }
    }

    fn match_form(&self, pattern: &Term, value: &Value, bound: &mut Bindings) -> Evaluated<bool> {
        let Some((Term::Atom(name), meta, args)) = triple(pattern) else {
            return unsupported("a pattern of another shape");
        };
        let Some(args) = list(args) else {
            // A variable.
            if name == "_" {
                return Ok(true);
            }
            let Some(version) = version(meta) else {
                return unsupported(format!(
                    "the variable {name}, which expansion did not number"
                ));
            };
            let key = (name.clone(), version);
            return Ok(match bound.get(&key) {
                Some(earlier) => exactly_equal(earlier, value),
                None => {
                    bound.insert(key, value.clone());
                    true
                }
            });
        };
        match (name.as_str(), args) {
            ("^", [variable]) => {
                let Some((Term::Atom(pinned), meta, _)) = triple(variable) else {
                    return unsupported("a pin of another shape");
                };
                let key = (pinned.clone(), version(meta).unwrap_or(-1));
                match self.bindings.get(&key) {
                    Some(earlier) => Ok(exactly_equal(earlier, value)),
                    None => unsupported(format!("^{pinned}, a variable not bound")),
                }
            }
            ("=", [left, right]) => {
                Ok(self.matches(left, value, bound)? && self.matches(right, value, bound)?)
            }
            ("{}", items) => match value {
                Value::Tuple(values) if values.len() == items.len() => {
                    for (item, value) in items.iter().zip(values) {
                        if !self.matches(item, value, bound)? {
                            return Ok(false);
                        }
                    }
                    Ok(true)
                }
                _ => Ok(false),
            },
            ("%{}", pairs) => {
                let Value::Map(entries) = value else {
                    return Ok(false);
                };
                for pair in pairs {
                    let Term::Tuple(items) = pair else {
                        return unsupported("a map pattern's pair of another shape");
                    };
                    let [key, pattern] = items.as_slice() else {
                        return unsupported("a map pattern's pair of another shape");
                    };
                    let key = self.key(key)?;
                    match get(entries, &key) {
                        Some(found) if self.matches(pattern, found, bound)? => {}
                        _ => return Ok(false),
                    }
                }
                Ok(true)
            }
            ("<<>>", segments) => self.match_bitstring(segments, value, bound),
            ("%", [name, fields]) => {
                let Value::Map(entries) = value else {
                    return Ok(false);
                };
                let Some(tag @ Value::Atom(_)) = get(entries, &Value::atom("__struct__")) else {
                    return Ok(false);
                };
                Ok(self.matches(name, tag, bound)? && self.matches(fields, value, bound)?)
            }
            (name, _) => unsupported(format!(
                "a pattern {name}, which the evaluator does not match yet"
            )),
        }
    }

    /// A map pattern's key: a literal, or a variable pinned.
    fn key(&self, key: &Term) -> Evaluated<Value> {
        if let Some((name, _, args)) = triple(key)
            && atom(name) == Some("^")
            && let Some([variable]) = list(args)
            && let Some((Term::Atom(pinned), var_meta, _)) = triple(variable)
        {
            return match self
                .bindings
                .get(&(pinned.clone(), version(var_meta).unwrap_or(-1)))
            {
                Some(value) => Ok(value.clone()),
                None => unsupported(format!("^{pinned}, a variable not bound")),
            };
        }
        match Value::from_term(key) {
            Some(value) => Ok(value),
            None => unsupported("a map pattern's key that is not a literal"),
        }
    }

    /// A list pattern, its last item `head | tail` for one that need not end
    /// in `[]`.
    fn match_list(
        &self,
        items: &[Term],
        tail: Option<&Term>,
        value: &Value,
        bound: &mut Bindings,
    ) -> Evaluated<bool> {
        let (heads, rest): (Vec<&Term>, Option<&Term>) = match (items.split_last(), tail) {
            (_, Some(tail)) => (items.iter().collect(), Some(tail)),
            (Some((last, before)), None) => match triple(last) {
                Some((name, _, args)) if atom(name) == Some("|") => match list(args) {
                    Some([left, right]) => {
                        let mut heads: Vec<&Term> = before.iter().collect();
                        heads.push(left);
                        (heads, Some(right))
                    }
                    _ => return unsupported("a | of other than two operands"),
                },
                _ => (items.iter().collect(), None),
            },
            (None, None) => (Vec::new(), None),
        };
        let Value::List {
            items: values,
            tail: value_tail,
        } = value
        else {
            return Ok(false);
        };
        if values.len() < heads.len() {
            return Ok(false);
        }
        for (pattern, value) in heads.iter().zip(values) {
            if !self.matches(pattern, value, bound)? {
                return Ok(false);
            }
        }
        let remaining = &values[heads.len()..];
        match rest {
            Some(rest) => {
                let remainder = if remaining.is_empty() {
                    value_tail
                        .as_deref()
                        .cloned()
                        .unwrap_or_else(|| Value::list(Vec::new()))
                } else {
                    Value::List {
                        items: remaining.to_vec(),
                        tail: value_tail.clone(),
                    }
                };
                self.matches(rest, &remainder, bound)
            }
            None => Ok(remaining.is_empty() && value_tail.is_none()),
        }
    }
}
