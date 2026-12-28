//! `for`: generators and filters, then the body, collected into a list, a
//! map or a binary (`into`, which expansion writes out as `[]` when the
//! comprehension's value is used), without repeats (`uniq`), or folded
//! (`reduce`).
//!
//! A generator takes a list, or a map as `{key, value}` pairs in the order
//! Erlang keeps its keys. A singleton needs no ordering. For larger
//! maps we accept up to 32 keys without atoms or floats. Erlang orders
//! atoms by when they were made and every integer before every float, and
//! a larger map by hash, none of which the evaluator can follow, so such
//! a map stops it. So do the enumerables of `Enumerable`'s other
//! implementations, which come with the standard library.

use exnative_syntax::term::Term;

use crate::ast::{arrow, atom, head, keyword, list, triple};
use crate::eval::Frame;
use crate::order::exactly_equal;
use crate::value::{Bindings, Value, get, in_term_order, put};
use crate::{Evaluated, error, error_with, unsupported};

/// Where the body's values go.
enum Collected {
    /// Nowhere: the comprehension's value is not used.
    Nothing,
    List(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Binary(Vec<u8>),
    /// The accumulator of `reduce`.
    Reduced(Value),
}

// A generator whose head requires the literal :behaviour key cannot
// observe other attributes, including a BEAM-generated module version.
// Never substitute this projection for the whole __info__ result.
fn behaviour_receiver<'a>(pattern: &Term, source: &'a Term) -> Option<&'a Term> {
    let Term::Tuple(pair) = pattern else {
        return None;
    };
    let [key, _] = pair.as_slice() else {
        return None;
    };
    let (head, _, args) = triple(source)?;
    let [query] = list(args)? else { return None };
    let (dot, _, operands) = triple(head)?;
    let [receiver, function] = list(operands)? else {
        return None;
    };
    (atom(key) == Some("behaviour")
        && atom(query) == Some("attributes")
        && atom(dot) == Some(".")
        && atom(function) == Some("__info__"))
    .then_some(receiver)
}

impl Frame<'_> {
    pub(crate) fn comprehension(&mut self, args: &[Term]) -> Evaluated<Value> {
        let Some((options, qualifiers)) = args.split_last() else {
            return unsupported("a for without options");
        };
        let Some(body) = keyword(options, "do") else {
            return unsupported("a for without do");
        };
        let mut collected = match (keyword(options, "into"), keyword(options, "reduce")) {
            (_, Some(initial)) => Collected::Reduced(self.expr(initial)?),
            (Some(into), None) => match self.expr(into)? {
                Value::List { items, tail: None } => Collected::List(items),
                Value::Map(entries) if get(&entries, &Value::atom("__struct__")).is_none() => {
                    Collected::Map(entries)
                }
                Value::Binary(bytes) => Collected::Binary(bytes),
                _ => return unsupported("collecting into other than a list, a map or a binary"),
            },
            (None, None) => Collected::Nothing,
        };
        let uniq = matches!(keyword(options, "uniq"), Some(Term::Atom(flag)) if flag == "true");
        let mut seen = uniq.then(Vec::new);
        let outer = self.bindings.clone();
        let result = self.qualify(qualifiers, body, &mut collected, &mut seen);
        self.bindings = outer;
        result?;
        Ok(match collected {
            Collected::Nothing => Value::nil(),
            Collected::List(items) => Value::list(items),
            Collected::Map(entries) => Value::Map(entries),
            Collected::Binary(bytes) => Value::Binary(bytes),
            Collected::Reduced(accumulator) => accumulator,
        })
    }

    /// The generators and filters from `qualifiers` on, and then the body
    /// for each binding they make.
    fn qualify(
        &mut self,
        qualifiers: &[Term],
        body: &Term,
        collected: &mut Collected,
        seen: &mut Option<Vec<Value>>,
    ) -> Evaluated<()> {
        let Some((first, rest)) = qualifiers.split_first() else {
            return self.collect(body, collected, seen);
        };
        match triple(first) {
            Some((name, _, args)) if atom(name) == Some("<-") => {
                let Some([left, right]) = list(args) else {
                    return unsupported("a generator of another shape");
                };
                let (patterns, guard) = head(std::slice::from_ref(left));
                let [pattern] = patterns else {
                    return unsupported("a generator of other than one pattern");
                };
                let enumerable = if let Some(receiver) = behaviour_receiver(pattern, right) {
                    let Value::Atom(module) = self.expr(receiver)? else {
                        return unsupported("a remote call whose receiver is not a module");
                    };
                    self.program.behaviour_attributes(&module)?
                } else {
                    self.expr(right)?
                };
                let outer = self.bindings.clone();
                for item in elements_in(enumerable, self.program.deterministic_map_order())? {
                    self.bindings = outer.clone();
                    if self.match_pattern(pattern, &item)? && self.guard(guard)? {
                        self.qualify(rest, body, collected, seen)?;
                    }
                }
                self.bindings = outer;
                Ok(())
            }
            Some((name, _, args)) if atom(name) == Some("<<>>") => {
                let Some([generator]) = list(args) else {
                    return unsupported("a binary generator without one arrow");
                };
                let Some((op, _, pair)) = triple(generator) else {
                    return unsupported("a binary generator without an arrow");
                };
                let Some([left, right]) = list(pair).filter(|_| atom(op) == Some("<-")) else {
                    return unsupported("a binary generator without a pattern and source");
                };
                let Some((name, _, segments)) = triple(left) else {
                    return unsupported("a binary generator without a bitstring pattern");
                };
                let Some(segments) = list(segments).filter(|_| atom(name) == Some("<<>>")) else {
                    return unsupported("a binary generator without segments");
                };
                let input = self.expr(right)?;
                let Some(bits) = input.as_bits() else {
                    return error_with("bad_generator", input);
                };
                let outer = self.bindings.clone();
                let mut from = 0;
                while from < bits.len() {
                    let mut bound = Bindings::new();
                    let Some((end, matched)) =
                        self.match_segments(segments, &bits, from, &mut bound, true)?
                    else {
                        break;
                    };
                    if end == from {
                        return unsupported("a binary generator with a zero-width frame");
                    }
                    if matched {
                        self.bindings.extend(bound);
                        self.qualify(rest, body, collected, seen)?;
                        self.bindings = outer.clone();
                    }
                    from = end;
                }
                Ok(())
            }
            // A filter: neither nil nor false lets the rest run.
            _ => {
                if self.expr(first)?.is_truthy() {
                    self.qualify(rest, body, collected, seen)?;
                }
                Ok(())
            }
        }
    }

    fn collect(
        &mut self,
        body: &Term,
        collected: &mut Collected,
        seen: &mut Option<Vec<Value>>,
    ) -> Evaluated<()> {
        if let Collected::Reduced(accumulator) = collected {
            *accumulator = self.reduce_step(body, accumulator)?;
            return Ok(());
        }
        let value = self.expr(body)?;
        if let Some(seen) = seen {
            if seen.iter().any(|earlier| exactly_equal(earlier, &value)) {
                return Ok(());
            }
            seen.push(value.clone());
        }
        match collected {
            Collected::Nothing | Collected::Reduced(_) => {}
            Collected::List(items) => items.push(value),
            Collected::Map(entries) => match value {
                Value::Tuple(pair) if pair.len() == 2 => {
                    let mut pair = pair.into_iter();
                    let (key, value) = (pair.next(), pair.next());
                    if let (Some(key), Some(value)) = (key, value) {
                        put(entries, key, value);
                    }
                }
                _ => {
                    return unsupported(
                        "collecting into a map what is not a pair, whose error inspects it",
                    );
                }
            },
            Collected::Binary(bytes) => match value {
                Value::Binary(more) => bytes.extend(more),
                _ => return unsupported("collecting into a binary what is not one"),
            },
        }
        Ok(())
    }

    /// One step of `reduce`: the body's clauses on the accumulator, as a
    /// `case`, which raises `{case_clause, accumulator}` when none matches.
    fn reduce_step(&mut self, body: &Term, accumulator: &Value) -> Evaluated<Value> {
        let outer = self.bindings.clone();
        for clause in list(body).unwrap_or_default() {
            let Some((left, clause_body)) = arrow(clause) else {
                return unsupported("a reduce clause of another shape");
            };
            let (patterns, guard) = head(left);
            let [pattern] = patterns else {
                return unsupported("a reduce clause of other than one pattern");
            };
            if self.match_pattern(pattern, accumulator)? && self.guard(guard)? {
                let result = self.expr(clause_body);
                self.bindings = outer;
                return result;
            }
            self.bindings = outer.clone();
        }
        error_with("case_clause", accumulator.clone())
    }
}

/// Protocol selection inspects the type, without running an enumeration.
/// Even an improper list or a function of the wrong arity has an implementation.
pub(crate) fn enumerable_impl(value: &Value) -> Evaluated<Value> {
    let name = match value {
        Value::List { .. } => "Elixir.Enumerable.List",
        Value::Fun(_) => "Elixir.Enumerable.Function",
        Value::Map(entries) => match get(entries, &Value::atom("__struct__")) {
            Some(Value::Atom(name)) => match name.as_str() {
                "Elixir.Range" => "Elixir.Enumerable.Range",
                "Elixir.MapSet" => "Elixir.Enumerable.MapSet",
                _ => return unsupported(format!("Enumerable implementation for {name}")),
            },
            _ => "Elixir.Enumerable.Map",
        },
        Value::Atom(_)
        | Value::Int(_)
        | Value::Big(_)
        | Value::Float(_)
        | Value::Binary(_)
        | Value::Bits(_)
        | Value::PatternRef(_)
        | Value::Tuple(_) => "nil",
    };
    Ok(Value::atom(name))
}

/// What a generator takes from an enumerable, in order.
pub(crate) fn elements(enumerable: Value) -> Evaluated<Box<dyn Iterator<Item = Value>>> {
    elements_in(enumerable, false)
}

pub(crate) fn elements_in(
    enumerable: Value,
    allow_any_map: bool,
) -> Evaluated<Box<dyn Iterator<Item = Value>>> {
    match enumerable {
        Value::List { items, tail: None } => Ok(Box::new(items.into_iter())),
        Value::List { .. } => {
            unsupported("a generator over an improper list, whose error names Enum's internals")
        }
        Value::Map(entries) if matches!(get(&entries, &Value::atom("__struct__")), Some(Value::Atom(name)) if name == "Elixir.Range") => {
            range(&entries)
        }
        Value::Map(entries) if get(&entries, &Value::atom("__struct__")).is_some() => {
            unsupported("a generator over a struct, which Enumerable's implementations take")
        }
        Value::Map(entries) => {
            if !allow_any_map && let Err(why) = in_term_order(&entries) {
                return unsupported(format!("a generator over {why}"));
            }
            Ok(Box::new(
                entries
                    .into_iter()
                    .map(|(key, value)| Value::tuple(vec![key, value])),
            ))
        }
        Value::Fun(_) => {
            unsupported("a generator over a function, which Enumerable's implementation takes")
        }
        value => error(Value::map(vec![
            (
                Value::atom("__struct__"),
                Value::atom("Elixir.Protocol.UndefinedError"),
            ),
            (Value::atom("__exception__"), Value::boolean(true)),
            (Value::atom("protocol"), Value::atom("Elixir.Enumerable")),
            (Value::atom("value"), value),
            (Value::atom("description"), Value::Binary(Vec::new())),
        ])),
    }
}

/// Advance one element at a time, including across the machine integer
/// boundary. A step pointing away from the endpoint gives an empty range.
fn range(entries: &[(Value, Value)]) -> Evaluated<Box<dyn Iterator<Item = Value>>> {
    let field = |name| get(entries, &Value::atom(name)).and_then(Value::as_big);
    let (Some(mut current), Some(last), Some(step)) =
        (field("first"), field("last"), field("step"))
    else {
        return unsupported("a range without integer endpoints and step");
    };
    if step.to_i64() == Some(0) {
        return unsupported("a range with step zero");
    }
    let beyond = if step.is_negative() {
        std::cmp::Ordering::Less
    } else {
        std::cmp::Ordering::Greater
    };
    Ok(Box::new(std::iter::from_fn(move || {
        let order = current.compare(&last);
        if order == beyond {
            return None;
        }
        let next = current.add(&step);
        Some(Value::integer(std::mem::replace(&mut current, next)))
    })))
}
