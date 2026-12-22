//! Translate expanded try expressions. Catch clauses are dispatched by
//! exception kind, but still match both the kind and the reason.
use super::{Lowering, expression, location, module_name, patterns, variable};
use crate::diagnostic::Span;
use crate::wire::{Clause, Node, RescueClause};
use exnative_expander::meta::{atom, get, list, triple};
use exnative_syntax::term::Term;

pub(super) fn arrow<'a>(
    form: &'a Term,
    span: &Span,
) -> Result<(&'a [Term], &'a Term, Span), String> {
    let Some((op, meta, args)) = triple(form) else {
        return Err("invalid handler".into());
    };
    let Some([heads, body]) = list(args) else {
        return Err("invalid handler body".into());
    };
    if atom(op) != Some("->") {
        return Err("invalid handler arrow".into());
    }
    Ok((
        list(heads).ok_or("invalid handler head")?,
        body,
        location(meta, span),
    ))
}

fn rescue(form: &Term, id: &str, span: &Span, refs: &mut Lowering) -> Result<RescueClause, String> {
    let ([head], body, origin) = arrow(form, span)? else {
        return Err("invalid rescue".into());
    };
    let (binding, classes) = match triple(head) {
        Some((op, _, args)) if atom(op) == Some("in") => {
            let Some([var, names]) = list(args) else {
                return Err("invalid rescue classes".into());
            };
            let names = list(names)
                .ok_or("invalid rescue list")?
                .iter()
                .map(|name| {
                    atom(name)
                        .map(|s| module_name(s).to_owned())
                        .ok_or("invalid rescue class")
                })
                .collect::<Result<Vec<_>, _>>()?;
            (var, Some(names))
        }
        _ => (head, None),
    };
    let version = if triple(binding).and_then(|(name, _, _)| atom(name)) == Some("_") {
        None
    } else {
        let v = variable(binding).ok_or("invalid rescue binding")?;
        refs.bind(v);
        Some(v)
    };
    Ok(RescueClause {
        classes,
        version,
        body: expression(body, format!("{id}.body"), &origin, refs)?,
    })
}

pub(super) fn lower(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let [options] = args else {
        return Err("invalid try".into());
    };
    let body = Box::new(expression(
        get(options, "do").ok_or("missing try body")?,
        format!("{id}.do"),
        span,
        refs,
    )?);
    let cleanup = get(options, "after")
        .map(|after| expression(after, format!("{id}.after"), span, refs).map(Box::new))
        .transpose()?;
    let clauses = |key| {
        get(options, key)
            .map(|terms| list(terms).ok_or("invalid try clauses"))
            .transpose()
    };
    let success = clauses("else")?
        .map(|forms| patterns::cases(forms, &format!("{id}.else"), span, refs))
        .transpose()?;
    let rescues = clauses("rescue")?
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, form)| rescue(form, &format!("{id}.rescue.{i}"), span, refs))
        .collect::<Result<_, _>>()?;
    let (mut catches, mut exits, mut errors) = (vec![], vec![], vec![]);
    for (i, form) in clauses("catch")?.unwrap_or_default().iter().enumerate() {
        let (heads, body, origin) = arrow(form, span)?;
        let (args, guard) = match heads {
            [single] if triple(single).and_then(|(op, _, _)| atom(op)) == Some("when") => {
                let (guard, args) = triple(single)
                    .and_then(|(_, _, parts)| list(parts))
                    .and_then(|parts| parts.split_last())
                    .ok_or("invalid catch guard")?;
                (args, Some(guard))
            }
            _ => (heads, None),
        };
        let implicit;
        let args = match args {
            [reason] => {
                implicit = [Term::atom("throw"), reason.clone()];
                &implicit[..]
            }
            [_, _] => args,
            _ => return Err("invalid catch arguments".into()),
        };
        for (kind, target) in [
            ("throw", &mut catches),
            ("exit", &mut exits),
            ("error", &mut errors),
        ] {
            if atom(&args[0]).is_some_and(|k| k != kind) {
                continue;
            }
            let id = format!("{id}.catch.{i}.{kind}");
            let patterns = patterns::patterns(args, &format!("{id}.pattern"), &origin, refs)?;
            let guards = guard
                .map(|g| expression(g, format!("{id}.guard.0"), &origin, refs))
                .transpose()?
                .into_iter()
                .collect();
            target.push(Clause {
                patterns,
                guards,
                body: expression(body, format!("{id}.body"), &origin, refs)?,
                head: None,
            });
        }
    }
    Ok(Node::Try {
        body,
        success,
        cleanup,
        rescues,
        catches,
        exits,
        errors,
    })
}

/// Recognize the wrappers produced by Kernel.raise/1 and /2. An explicit
/// error/3 with other arguments must remain a call: evaluating those
/// arguments might have effects or supply different stack information.
pub(super) fn raised(args: &[Term]) -> Option<(Term, bool)> {
    let (exception, error_info) = match args {
        [exception] => (exception, false),
        [exception, none, options] if atom(none) == Some("none") => {
            let [_] = list(options)? else { return None };
            let (map, _, fields) = triple(get(options, "error_info")?)?;
            let [_] = list(fields)? else { return None };
            if atom(map) != Some("%{}") || atom(get(fields, "module")?) != Some("Elixir.Exception")
            {
                return None;
            }
            (exception, true)
        }
        _ => return None,
    };
    let (target, _, params) = triple(exception)?;
    let (dot, _, pair) = triple(target)?;
    let [module, name] = list(pair)? else {
        return None;
    };
    let [arg] = list(params)? else { return None };
    if atom(dot) != Some(".") {
        return None;
    }
    let term = match (atom(module)?, atom(name)?) {
        ("Elixir.RuntimeError", "exception") => match list(arg) {
            Some([]) => Term::Binary(b"runtime error".to_vec()),
            Some([_]) => get(arg, "message").cloned()?,
            None => arg.clone(),
            _ => return None,
        },
        // The helper distinguishes a module owner from a string or an
        // existing exception after the argument type becomes known.
        ("Elixir.Kernel.Utils", "raise") => exception.clone(),
        // Kernel.raise(Module) passes Module.exception([]) and the standard
        // error metadata checked above. Keep the constructor call so user
        // implementations run once. Ordinary error/1 stays on its own path.
        (_, "exception") if error_info && list(arg).is_some_and(|items| items.is_empty()) => {
            exception.clone()
        }
        _ => return None,
    };
    Some((term, error_info))
}
