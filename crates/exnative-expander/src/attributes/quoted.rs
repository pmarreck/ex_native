//! Escape terms into quoted code for attributes and Macro.escape.
use super::{Env, Expanded, Term, Value, attr_value, list, meta, unsupported};
use exnative_eval::order::compare;

pub(crate) fn quote_term(value: &Term, env: Option<&Env>, unquote: bool) -> Expanded<Term> {
    if let Some(captured) = attr_value::escape_ext_fun(value) {
        return Ok(captured);
    }
    let node = |name: &str, args: Vec<Term>| {
        Term::call(Term::atom(name), Term::list(vec![]), Term::list(args))
    };
    if unquote
        && let Some((head @ Term::Atom(name), at, args)) = meta::triple(value)
        && let Some(args) = list(args)
    {
        match (name.as_str(), args) {
            ("unquote", [expr]) => return Ok(expr.clone()),
            ("unquote_splicing", [_]) => return unsupported("a splice in Macro.escape/2"),
            // A nested quote owns its body's unquotes. Its options still
            // belong to the current quote.
            ("quote", [_]) => return quote_term(value, env, false),
            ("quote", [opts, body]) => {
                return Ok(node(
                    "{}",
                    vec![
                        head.clone(),
                        quote_term(at, env, false)?,
                        Term::list(vec![
                            quote_term(opts, env, true)?,
                            quote_term(body, env, false)?,
                        ]),
                    ],
                ));
            }
            _ => {}
        }
    }
    Ok(match value {
        Term::Tuple(items) if items.len() == 2 => Term::tuple(vec![
            quote_term(&items[0], env, unquote)?,
            quote_term(&items[1], env, unquote)?,
        ]),
        Term::Tuple(items) => node(
            "{}",
            items
                .iter()
                .map(|item| quote_term(item, env, unquote))
                .collect::<Expanded<_>>()?,
        ),
        Term::BitBinary { bytes, bits } => {
            let size = i64::from(*bits);
            let total = (bytes.len() - 1) * 8 + usize::from(*bits);
            let bit = |at: usize| (bytes[at / 8] >> (7 - at % 8)) & 1;
            let leading =
                (0..usize::from(*bits)).fold(0i64, |acc, at| (acc << 1) | i64::from(bit(at)));
            let rest: Vec<u8> = (0..bytes.len() - 1)
                .map(|byte| {
                    (0..8).fold(0u8, |acc, at| {
                        (acc << 1) | bit(usize::from(*bits) + byte * 8 + at)
                    })
                })
                .collect();
            debug_assert_eq!(usize::from(*bits) + rest.len() * 8, total);
            let segment = |value: Term, spec: Term| node("::", vec![value, spec]);
            node(
                "<<>>",
                vec![
                    segment(Term::int(leading), node("size", vec![Term::int(size)])),
                    segment(
                        Term::Binary(rest),
                        Term::Tuple(vec![
                            Term::atom("binary"),
                            Term::list(vec![]),
                            Term::atom("nil"),
                        ]),
                    ),
                ],
            )
        }
        Term::Map(entries) => {
            if let Some(Term::Atom(module)) = entries
                .iter()
                .find_map(|(key, value)| (meta::atom(key) == Some("__struct__")).then_some(value))
                && module != "Elixir.Range"
            {
                let ordinary = matches!(
                    module.as_str(),
                    "Elixir.MapSet"
                        | "Elixir.URI"
                        | "Elixir.Version"
                        | "Elixir.Date"
                        | "Elixir.Time"
                        | "Elixir.NaiveDateTime"
                        | "Elixir.DateTime"
                        | "Elixir.Duration"
                ) || env.is_some_and(|e| {
                    matches!(e.loaded.get(module), Some(Some(exports)) if !exports
                        .iter()
                        .any(|(name, arity)| name == "__escape__" && *arity == 1))
                        || (e.module.as_deref() == Some(module.as_str())
                            && !e
                                .defined
                                .borrow()
                                .contains_key(&("__escape__".to_owned(), 1)))
                });
                if !ordinary {
                    return unsupported(
                        "an attribute whose value is a struct, which may escape itself",
                    );
                }
            }
            let mut pairs = entries
                .iter()
                .map(|(key, value)| {
                    let pair = Value::tuple(vec![held(key)?, held(value)?]);
                    Ok((pair, key, value))
                })
                .collect::<Expanded<Vec<_>>>()?;
            pairs.sort_by(|(a, ..), (b, ..)| compare(a, b));
            let pairs = pairs
                .into_iter()
                .map(|(_, key, value)| {
                    Ok(Term::tuple(vec![
                        quote_term(key, env, unquote)?,
                        quote_term(value, env, unquote)?,
                    ]))
                })
                .collect::<Expanded<Vec<_>>>()?;
            node("%{}", pairs)
        }
        Term::List { items, tail } => {
            let mut quoted = items
                .iter()
                .map(|item| quote_term(item, env, unquote))
                .collect::<Expanded<Vec<_>>>()?;
            if let Some(tail) = tail {
                let last = quoted.pop().unwrap_or_else(|| Term::list(vec![]));
                quoted.push(node("|", vec![last, quote_term(tail, env, unquote)?]));
            }
            Term::list(quoted)
        }
        other => other.clone(),
    })
}

/// A term the escape compares, as the evaluator holds it.
fn held(term: &Term) -> Expanded<Value> {
    Value::from_term(term)
        .ok_or_else(|| crate::Stop::Unsupported("a term the evaluator cannot hold".into()))
}
