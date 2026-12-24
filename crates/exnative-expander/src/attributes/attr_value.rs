//! Round-trip encoding of external function captures (`&Module.fun/arity`)
//! inside module attribute values so attributes like `@number_validators`
//! or `@options_schema` can hold named external captures without allowing
//! arbitrary closures.

use std::rc::Rc;

use exnative_eval::Value;
use exnative_eval::value::Fun;
use exnative_syntax::term::{Integer, Term};

const EXT_FUN_TAG: &str = "__exn_ext_fun__";

pub(crate) fn value_to_term(value: &Value) -> Option<Term> {
    if let Some(term) = value.to_term() {
        return Some(term);
    }
    match value {
        Value::Fun(fun) => match fun.as_ref() {
            Fun::Named {
                module,
                function,
                arity,
                local: false,
            } => Some(Term::Tuple(vec![
                Term::atom(EXT_FUN_TAG),
                Term::atom(module),
                Term::atom(function),
                Term::int(*arity as i64),
            ])),
            _ => None,
        },
        Value::Tuple(items) => Some(Term::Tuple(
            items
                .iter()
                .map(value_to_term)
                .collect::<Option<Vec<_>>>()?,
        )),
        Value::List { items, tail } => Some(Term::List {
            items: items
                .iter()
                .map(value_to_term)
                .collect::<Option<Vec<_>>>()?,
            tail: match tail {
                Some(t) => Some(Box::new(value_to_term(t)?)),
                None => None,
            },
        }),
        Value::Map(entries) => Some(Term::Map(
            entries
                .iter()
                .map(|(k, v)| Some((value_to_term(k)?, value_to_term(v)?)))
                .collect::<Option<Vec<_>>>()?,
        )),
        _ => value.to_term(),
    }
}

pub(crate) fn term_to_value(term: &Term) -> Option<Value> {
    match term {
        Term::Tuple(parts)
            if let [
                Term::Atom(tag),
                Term::Atom(module),
                Term::Atom(function),
                Term::Integer(Integer::Small(arity)),
            ] = parts.as_slice()
                && tag == EXT_FUN_TAG =>
        {
            let arity = usize::try_from(*arity).ok()?;
            Some(Value::Fun(Rc::new(Fun::Named {
                module: module.clone(),
                function: function.clone(),
                arity,
                local: false,
            })))
        }
        Term::Tuple(items) => Some(Value::Tuple(
            items
                .iter()
                .map(term_to_value)
                .collect::<Option<Vec<_>>>()?,
        )),
        Term::List { items, tail } => Some(Value::List {
            items: items
                .iter()
                .map(term_to_value)
                .collect::<Option<Vec<_>>>()?,
            tail: match tail {
                Some(t) => Some(Box::new(term_to_value(t)?)),
                None => None,
            },
        }),
        Term::Map(entries) => Some(Value::map(
            entries
                .iter()
                .map(|(k, v)| Some((term_to_value(k)?, term_to_value(v)?)))
                .collect::<Option<Vec<_>>>()?,
        )),
        _ => Value::from_term(term),
    }
}

pub(crate) fn escape_ext_fun(term: &Term) -> Option<Term> {
    let Term::Tuple(parts) = term else {
        return None;
    };
    let [
        Term::Atom(tag),
        Term::Atom(module),
        Term::Atom(function),
        arity @ Term::Integer(_),
    ] = parts.as_slice()
    else {
        return None;
    };
    if tag != EXT_FUN_TAG {
        return None;
    }
    let empty = || Term::list(vec![]);
    let dot = Term::call(
        Term::atom("."),
        empty(),
        Term::list(vec![Term::atom(module), Term::atom(function)]),
    );
    let call = Term::call(dot, empty(), empty());
    let slash = Term::call(
        Term::atom("/"),
        empty(),
        Term::list(vec![call, arity.clone()]),
    );
    Some(Term::call(
        Term::atom("&"),
        empty(),
        Term::list(vec![slash]),
    ))
}
