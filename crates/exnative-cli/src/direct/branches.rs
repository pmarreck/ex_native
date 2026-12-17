//! Control flow with expression heads (cond) and generators (for, with).
use super::{Lowering, expression, handlers::arrow, location, patterns};
use crate::diagnostic::Span;
use crate::wire::{Expr, ForResult, ForStep, Node, Pattern, WithStep};
use exnative_expander::meta::{atom, get, list, triple};
use exnative_syntax::term::Term;

pub(super) fn cond(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let [opts] = args else {
        return Err("invalid cond".into());
    };
    let clauses = get(opts, "do")
        .and_then(list)
        .ok_or("invalid cond clauses")?;
    let mut entries = Vec::new();
    for (i, form) in clauses.iter().enumerate() {
        let ([condition], body, origin) = arrow(form, span)? else {
            return Err("invalid cond condition".into());
        };
        let id = format!("{id}.clause.{i}");
        entries.push((
            expression(condition, format!("{id}.condition"), &origin, refs)?,
            expression(body, format!("{id}.body"), &origin, refs)?,
        ));
    }
    Ok(Node::Cond { entries })
}

fn operands<'a>(term: &'a Term, name: &str) -> Option<&'a [Term]> {
    let (op, _, args) = triple(term)?;
    if atom(op) == Some(name) {
        list(args)
    } else {
        None
    }
}

fn generator(
    step: &Term,
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<(Pattern, Vec<Expr>, Expr), String> {
    let Some([head, value]) = operands(step, "<-") else {
        return Err("invalid generator".into());
    };
    let origin = location(&super::tuple(step)[1], span);
    let value = expression(value, format!("{id}.value"), &origin, refs)?;
    let (head, guards) = patterns::guarded(head, id, &origin, refs)?;
    let pattern = patterns::pattern(head, format!("{id}.pattern"), &origin, refs)?;
    Ok((pattern, guards, value))
}

pub(super) fn with(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let (opts, forms) = args.split_last().ok_or("missing with options")?;
    let mut steps = Vec::new();
    for (i, step) in forms.iter().enumerate() {
        let id = format!("{id}.step.{i}");
        steps.push(if operands(step, "<-").is_some() {
            let (pattern, guards, value) = generator(step, &id, span, refs)?;
            WithStep::Generator {
                pattern,
                guards,
                value,
            }
        } else if operands(step, "=").is_some() {
            let expr = expression(step, id, span, refs)?;
            let Node::Assignment { pattern, value } = expr.node else {
                return Err("invalid with assignment".into());
            };
            WithStep::Assignment {
                pattern: *pattern,
                value: *value,
                span: Some(expr.span),
            }
        } else {
            WithStep::Effect {
                value: expression(step, format!("{id}.effect"), span, refs)?,
            }
        });
    }
    let success = Box::new(expression(
        get(opts, "do").ok_or("missing with body")?,
        format!("{id}.do"),
        span,
        refs,
    )?);
    let (otherwise, failure_frame) = if let Some(terms) = get(opts, "else") {
        let parent = refs.scope.replace(Default::default());
        let clauses = patterns::cases(
            list(terms).ok_or("invalid else")?,
            &format!("{id}.else"),
            span,
            refs,
        )?;
        (Some(clauses), Some(refs.with_failure(parent)))
    } else {
        (None, None)
    };
    Ok(Node::With {
        steps,
        success,
        otherwise,
        failure_frame,
    })
}

pub(super) fn comprehension(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let (opts, forms) = args.split_last().ok_or("missing comprehension options")?;
    let mut steps = Vec::new();
    for (i, step) in forms.iter().enumerate() {
        let id = format!("{id}.step.{i}");
        let binary = match operands(step, "<<>>") {
            Some([part]) if operands(part, "<-").is_some() => Some(part),
            _ => None,
        };
        steps.push(if binary.is_some() || operands(step, "<-").is_some() {
            let (pattern, guards, value) = generator(binary.unwrap_or(step), &id, span, refs)?;
            ForStep::Generator {
                binary: binary.is_some(),
                pattern: Box::new(pattern),
                guards,
                value,
            }
        } else {
            ForStep::Filter {
                value: expression(step, format!("{id}.filter"), span, refs)?,
                check_truth: true,
            }
        });
    }
    let body = get(opts, "do").ok_or("missing comprehension body")?;
    let result = if let Some(initial) = get(opts, "reduce") {
        ForResult::Reduce {
            initial: expression(initial, format!("{id}.initial"), span, refs)?,
            clauses: patterns::cases(
                list(body).ok_or("invalid reduction")?,
                &format!("{id}.reduce"),
                span,
                refs,
            )?,
        }
    } else {
        let into = get(opts, "into")
            .filter(|t| list(t) != Some(&[]))
            .map(|t| expression(t, format!("{id}.into"), span, refs))
            .transpose()?;
        let unique = match get(opts, "uniq").map(atom) {
            Some(Some("true")) => true,
            Some(Some("false")) | None => false,
            _ => return Err("invalid uniq option".into()),
        };
        ForResult::Collect {
            body: expression(body, format!("{id}.body"), span, refs)?,
            into,
            unique,
        }
    };
    let source_reducer = if let (
        [step],
        ForResult::Collect {
            into: None,
            unique: false,
            ..
        },
    ) = (forms, &result)
        && let Some([pattern, _]) = operands(step, "<-")
    {
        super::enumerable::collect(pattern, body, id, span, refs)?
    } else {
        None
    };
    Ok(Node::For {
        steps,
        result: Box::new(result),
        source_reducer,
    })
}
