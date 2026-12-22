//! Translate expanded patterns, preserving the expander's variable versions.
use super::{Lowering, expression, expressions::list_parts, location, tuple, variable};
use crate::diagnostic::Span;
use crate::wire::{
    Clause, ClauseHead, Expr, GuardHead, GuardOperator, Implementation, Node, Pattern, PatternNode,
};
use exnative_expander::meta::{atom, get, list, triple};
use exnative_expander::quoted;
use exnative_syntax::term::Term;

pub(super) fn pattern(
    term: &Term,
    id: String,
    origin: &Span,
    refs: &mut Lowering,
) -> Result<Pattern, String> {
    let span = triple(term).map_or_else(|| origin.clone(), |(_, meta, _)| location(meta, origin));
    let node = if matches!(triple(term),Some((Term::Atom(name),_,_)) if name=="_") {
        PatternNode::Wildcard
    } else if let Some(version) = variable(term) {
        refs.bind(version);
        PatternNode::Variable {
            version: Some(version),
        }
    } else if let Term::List { items, tail } = term {
        let (parts, rest) = list_parts(items, tail.as_deref());
        let items = parts
            .into_iter()
            .enumerate()
            .map(|(i, t)| pattern(t, format!("{id}.{i}"), &span, refs))
            .collect::<Result<_, _>>()?;
        let tail = rest
            .map(|t| pattern(t, format!("{id}.tail"), &span, refs).map(Box::new))
            .transpose()?;
        PatternNode::List { items, tail }
    } else if matches!(
        term,
        Term::Atom(_) | Term::Integer(_) | Term::Float(_) | Term::Binary(_)
    ) {
        PatternNode::Literal {
            value: expression(term, id, &span, refs)?,
        }
    } else if let Some((Term::Atom(name), _, args)) = triple(term) {
        match (name.as_str(), list(args)) {
            ("^", Some([var])) => {
                let version = variable(var).ok_or("invalid pinned variable")?;
                refs.read(version);
                PatternNode::Pin {
                    version: Some(version),
                }
            }
            ("%{}", Some(fields)) => super::structs::fields(None, fields, &id, &span, refs)?,
            ("%", Some(args)) => super::structs::match_struct(args, &id, &span, refs)?,
            ("<<>>", Some(parts)) => PatternNode::Segments {
                segments: super::bits::matches(parts, &id, &span, refs)?,
            },
            ("{}", Some(parts)) => PatternNode::Tuple {
                items: patterns(parts, &id, &span, refs)?,
            },
            ("=", Some([a, b])) => PatternNode::Alias {
                left: Box::new(pattern(a, format!("{id}.left"), &span, refs)?),
                right: Box::new(pattern(b, format!("{id}.right"), &span, refs)?),
            },
            _ => return Err(format!("{id}: unsupported {name} pattern")),
        }
    } else if tuple(term).len() == 2 {
        PatternNode::Tuple {
            items: patterns(tuple(term), &id, &span, refs)?,
        }
    } else {
        return Err(format!("{id}: unsupported pattern"));
    };
    Ok(Pattern { span, node })
}

pub(super) fn patterns(
    items: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Vec<Pattern>, String> {
    items
        .iter()
        .enumerate()
        .map(|(i, t)| pattern(t, format!("{id}.{i}"), span, refs))
        .collect()
}

pub(super) fn cases(
    forms: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Vec<Clause>, String> {
    let mut clauses = Vec::new();
    for (index, form) in forms.iter().enumerate() {
        let Some((arrow, meta, args)) = triple(form) else {
            return Err("invalid case clause".into());
        };
        let Some([heads, body]) = list(args) else {
            return Err("invalid case body".into());
        };
        let Some([head]) = list(heads) else {
            return Err("invalid case pattern".into());
        };
        if atom(arrow) != Some("->") {
            return Err("invalid clause".into());
        }
        let id = format!("{id}.clause.{index}");
        let origin = location(meta, span);
        let (subject, guards) = guarded(head, &id, &origin, refs)?;
        let pattern = pattern(subject, format!("{id}.pattern.0"), &origin, refs)?;
        let body = expression(body, format!("{id}.body"), &origin, refs)?;
        // A bare module result inherits the arrow location after expansion.
        // Keep the original occurrence distinct from the same atom in a
        // pattern, guard or neighboring clause. Leave diagnostics in place.
        if matches!(body.node, Node::Atom { .. }) {
            refs.argument_sites
                .locate_return(meta, &body, &mut refs.report);
        }
        clauses.push(Clause {
            patterns: vec![pattern],
            guards,
            body,
            head: None,
        });
    }
    Ok(clauses)
}

// The wait instruction follows the message handlers. A non-tail call
// leaves a line marker there. A tail call returns directly and leaves
// the definition line intact. Restrict this inference to literal arms
// with a single possible call site, independent of dispatch order.
fn wait_location(clauses: &[Clause], definition: &Span) -> Option<Span> {
    fn puts_literal(expr: &Expr) -> bool {
        matches!(&expr.node, Node::Call { module: Some(module), name, args }
            if module == "IO" && name == "puts"
                && matches!(args.as_slice(), [arg] if matches!(arg.node, Node::Binary { .. })))
    }
    let mut marker = None;
    for clause in clauses {
        let [pattern] = clause.patterns.as_slice() else {
            return None;
        };
        if !clause.guards.is_empty()
            || !matches!(&pattern.node,
            PatternNode::Literal { value } if matches!(value.node, Node::Atom { .. }))
        {
            return None;
        }
        match &clause.body.node {
            Node::Block { items } => {
                let [call, result] = items.as_slice() else {
                    return None;
                };
                if marker.is_some()
                    || !puts_literal(call)
                    || !matches!(result.node, Node::Atom { .. })
                {
                    return None;
                }
                marker = Some(&call.span);
            }
            Node::Atom { .. } | Node::Integer { .. } | Node::Binary { .. } => (),
            _ if puts_literal(&clause.body) => (),
            _ => return None,
        }
    }
    Some(marker.unwrap_or(definition).clone())
}

// Distinct versions matter here. f(x, x) is a test even with one clause.
pub(super) fn implementation(
    clauses: &[Term],
    arity: usize,
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Implementation, String> {
    let mut lowered = Vec::new();
    for (index, clause) in clauses.iter().enumerate() {
        refs.literals.clear();
        refs.guarded_list = None;
        refs.directories.clear();
        refs.child_modules.clear();
        let [meta, args, guards, body] = tuple(clause) else {
            return Err("invalid clause".into());
        };
        let args = list(args).ok_or("invalid parameters")?;
        let guards = list(guards).ok_or("invalid guards")?;
        if arity != args.len() {
            return Err(format!("{id}: inconsistent arity"));
        }
        if clauses.len() == 1
            && guards.is_empty()
            && let Some(params) = args.iter().map(variable).collect::<Option<Vec<_>>>()
            && params
                .iter()
                .enumerate()
                .all(|(i, v)| !params[..i].contains(v))
        {
            let mut body = expression(body, id.into(), span, refs)?;
            refs.argument_sites
                .locate_definition(meta, &mut body, &mut refs.report);
            if let [param] = params.as_slice()
                && let Node::Receive {
                    clauses,
                    timeout: Some((duration, after)),
                    beam_timeout_span,
                } = &mut body.node
                && matches!(duration.node, Node::Variable { version } if version == *param)
                && matches!(after.node, Node::Atom { .. })
            {
                *beam_timeout_span = wait_location(clauses, span);
            }
            return Ok(Implementation::Direct { params, body });
        }
        let id = format!("{id}.clause.{index}");
        let origin = location(meta, span);
        let head = clause_head(args, guards);
        let patterns = patterns(args, &format!("{id}.pattern"), &origin, refs)?;
        let guards: Vec<_> = guards
            .iter()
            .enumerate()
            .map(|(i, g)| expression(g, format!("{id}.guard.{i}"), &origin, refs))
            .collect::<Result<_, _>>()?;
        refs.guarded_list = super::call_types::list_guard(guards.as_slice());
        let mut body = expression(body, format!("{id}.body"), &origin, refs)?;
        refs.argument_sites
            .locate_definition(meta, &mut body, &mut refs.report);
        lowered.push(Clause {
            patterns,
            guards,
            body,
            head,
        });
    }
    if lowered.is_empty() {
        return Err("missing clauses".into());
    }
    Ok(Implementation::Clauses {
        captures: Vec::new(),
        clauses: lowered,
    })
}

fn clause_head(patterns: &[Term], guards: &[Term]) -> Option<ClauseHead> {
    Some(ClauseHead {
        patterns: patterns
            .iter()
            .map(quoted::to_string)
            .collect::<Option<_>>()?,
        guards: guards
            .iter()
            .map(|term| guard_head(term, 0))
            .collect::<Option<_>>()?,
    })
}

// Display Kernel operations in the spelling used by Elixir clause blame.
// Reverse the expander's inline table here, leaving the executable guard
// and the check-by-check truth values unchanged.
fn guard_text(term: &Term, parent: u8) -> Option<String> {
    let Some((head, _, arguments)) = triple(term) else {
        return quoted::to_string(term);
    };
    let Some(args) = list(arguments) else {
        return quoted::to_string(term);
    };
    let name = if let Some((dot, _, target)) = triple(head)
        && atom(dot) == Some(".")
        && let [module, function] = list(target)?
        && atom(module) == Some("erlang")
    {
        let function = atom(function)?;
        match (function, args.len()) {
            ("andalso", 2) => "and",
            ("orelse", 2) => "or",
            _ => {
                let Some(&(_, kernel, _, _, _)) =
                    exnative_expander::rewrite::INLINE
                        .iter()
                        .find(|&&(m, _, n, target, f)| {
                            m == "Kernel" && n == args.len() && target == "erlang" && f == function
                        })
                else {
                    return quoted::to_string(term);
                };
                kernel
            }
        }
    } else if let Some(name) = atom(head) {
        name
    } else {
        return quoted::to_string(term);
    };
    let level = match name {
        "or" => 1,
        "and" => 2,
        "==" | "!=" | "===" | "!==" => 3,
        "<" | ">" | "<=" | ">=" => 4,
        "+" | "-" if args.len() == 2 => 5,
        "*" | "/" => 6,
        "not" | "+" | "-" if args.len() == 1 => 7,
        _ if atom(head).is_some() => return quoted::to_string(term),
        _ => {
            let items = args
                .iter()
                .map(|arg| guard_text(arg, 0))
                .collect::<Option<Vec<_>>>()?;
            return Some(format!("{name}({})", items.join(", ")));
        }
    };
    let text = match args {
        [item] => {
            let separator = if name == "not" { " " } else { "" };
            format!("{name}{separator}{}", guard_text(item, level)?)
        }
        [left, right] => format!(
            "{} {name} {}",
            guard_text(left, level)?,
            guard_text(right, level + 1)?
        ),
        _ => return None,
    };
    Some(if level < parent {
        format!("({text})")
    } else {
        text
    })
}

fn guard_head(term: &Term, parent: u8) -> Option<GuardHead> {
    if let Some((head, _, args)) = triple(term)
        && let Some((dot, _, target)) = triple(head)
        && atom(dot) == Some(".")
        && let [module, name] = list(target)?
        && atom(module) == Some("erlang")
        && let [left, right] = list(args)?
    {
        let (op, level) = match atom(name)? {
            "andalso" => (GuardOperator::And, 2),
            "orelse" => (GuardOperator::Or, 1),
            _ => {
                return Some(GuardHead::Check {
                    text: guard_text(term, 0)?,
                });
            }
        };
        return Some(GuardHead::Boolean {
            operator: op,
            parenthesized: level < parent,
            left: Box::new(guard_head(left, level)?),
            right: Box::new(guard_head(right, level)?),
        });
    }
    Some(GuardHead::Check {
        text: guard_text(term, 0)?,
    })
}

pub(super) fn receive(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let [options] = args else {
        return Err("invalid receive options".into());
    };
    let clauses = match get(options, "do") {
        None => Vec::new(),
        Some(empty) if matches!(triple(empty),Some((Term::Atom(name),_,body)) if name=="__block__" && list(body)==Some(&[])) => {
            Vec::new()
        }
        Some(clauses) => cases(
            list(clauses).ok_or("invalid receive clauses")?,
            id,
            span,
            refs,
        )?,
    };
    let timeout = match get(options, "after") {
        None => None,
        Some(after) => {
            let Some([clause]) = list(after) else {
                return Err("invalid receive timeout".into());
            };
            let Some((arrow, meta, parts)) = triple(clause) else {
                return Err("invalid timeout clause".into());
            };
            let Some([head, body]) = list(parts) else {
                return Err("invalid timeout body".into());
            };
            let Some([duration]) = list(head) else {
                return Err("missing timeout expression".into());
            };
            if atom(arrow) != Some("->") {
                return Err("invalid timeout arrow".into());
            }
            let origin = location(meta, span);
            Some((
                Box::new(expression(
                    duration,
                    format!("{id}.timeout"),
                    &origin,
                    refs,
                )?),
                Box::new(expression(body, format!("{id}.after"), &origin, refs)?),
            ))
        }
    };
    Ok(Node::Receive {
        clauses,
        timeout,
        beam_timeout_span: None,
    })
}

pub(super) fn guarded<'a>(
    head: &'a Term,
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<(&'a Term, Vec<Expr>), String> {
    fn parts(t: &Term) -> Option<(&Term, &Term)> {
        let (op, _, args) = triple(t)?;
        let [left, right] = list(args)? else {
            return None;
        };
        (atom(op) == Some("when")).then_some((left, right))
    }
    let Some((subject, guard)) = parts(head) else {
        return Ok((head, vec![]));
    };
    let mut guards = Vec::new();
    let mut pending = vec![guard];
    while let Some(term) = pending.pop() {
        if let Some((l, r)) = parts(term) {
            pending.extend([r, l]);
        } else {
            guards.push(expression(
                term,
                format!("{id}.guard.{}", guards.len()),
                span,
                refs,
            )?);
        }
    }
    Ok((subject, guards))
}
