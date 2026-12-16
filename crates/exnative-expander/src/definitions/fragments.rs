//! Evaluate unquoted fragments when a module stores a definition.
//! Keep the syntax and metadata of the rest of the form intact.

use exnative_syntax::term::Term;

use crate::attributes;
use crate::kernel_macros;
use crate::meta::{atom, list, triple};
use crate::quote::brace;
use crate::state::Env;
use crate::{Expanded, unsupported};

/// Code building a definition from the module's values. A nested quote
/// retains its own unquotes for the function or macro that executes it.
pub(super) fn template(form: &Term) -> Expanded<Term> {
    if let Some((head @ Term::Atom(name), meta, args)) = triple(form)
        && let Some(args) = list(args)
    {
        match (name.as_str(), args) {
            ("unquote", [value]) => return Ok(value.clone()),
            ("unquote_splicing", _) => return unsupported("a splice in a definition"),
            ("quote", [_]) => return attributes::quote(form),
            ("quote", [options, body]) => {
                return Ok(brace(vec![
                    head.clone(),
                    attributes::quote(meta)?,
                    Term::list(vec![template(options)?, attributes::quote(body)?]),
                ]));
            }
            _ => {}
        }
    }
    match form {
        Term::Tuple(items) => Ok(brace(items.iter().map(template).collect::<Expanded<_>>()?)),
        Term::List { items, tail: None } => Ok(Term::list(
            items.iter().map(template).collect::<Expanded<_>>()?,
        )),
        _ => attributes::quote(form),
    }
}

/// A module-level comprehension whose body defines a function. Replace
/// only its final expression, leaving iteration, matching, filters and
/// variable scoping to the ordinary expander and evaluator.
pub(super) fn comprehension(form: &Term, e: &Env) -> Expanded<Option<(Term, Box<Env>)>> {
    let Some((head, meta, args)) = triple(form) else {
        return Ok(None);
    };
    let Some((options, generators)) = list(args).and_then(|items| items.split_last()) else {
        return Ok(None);
    };
    let Some([Term::Tuple(pair)]) = list(options) else {
        return Ok(None);
    };
    let [key, body] = pair.as_slice() else {
        return Ok(None);
    };
    // Leave assignments and effects before the definition inside the
    // loop. Each unquote then sees the bindings for just that iteration.
    let (prefix, definition) = match triple(body) {
        Some((op, _, items)) if atom(op) == Some("__block__") => {
            let Some((last, earlier)) = list(items).and_then(|items| items.split_last()) else {
                return Ok(None);
            };
            (earlier, last)
        }
        _ => (&[][..], body),
    };
    let Some((Term::Atom(name), _, def_args)) = triple(definition) else {
        return Ok(None);
    };
    if atom(key) != Some("do") || !kernel_macros::defines_function(name) {
        return Ok(None);
    }
    let env = kernel_macros::capture_definition(name, def_args, e);
    let mut args = generators.to_vec();
    let mut result = template(definition)?;
    if !prefix.is_empty() {
        let mut steps = prefix.to_vec();
        steps.push(result);
        result = Term::call(
            Term::atom("__block__"),
            Term::list(vec![]),
            Term::list(steps),
        );
    }
    args.push(Term::keywords(vec![("do", result)]));
    let value = Term::call(head.clone(), meta.clone(), Term::list(args));
    Ok(Some((value, Box::new(env))))
}

pub(super) fn evaluate(module: &str, e: &Env, expression: &Term) -> Expanded<Vec<Term>> {
    let Ok(value) = attributes::run(module, e, expression) else {
        return unsupported("an unquoted definition fragment the evaluator cannot run");
    };
    match value.to_term() {
        Some(Term::List { items, tail: None }) => Ok(items),
        _ => unsupported("a generated definition containing an unescapable value"),
    }
}
