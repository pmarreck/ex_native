//! Lower expressions after macro expansion. Calls carry the actual receiver,
//! while source references retain what the user wrote before rewriting.
use super::{Lowering, closures, location, module_name, patterns, tuple, variable};
use crate::diagnostic::Span;
use crate::wire::{Expr, Node};
use exnative_eval::bigint::Big;
use exnative_expander::meta::{atom, get, is_true, list, triple};
use exnative_syntax::term::{Integer, Term};

/// [a, b | tail] ends with a quoted | node, while a list unquoted as
/// data can have a real improper tail. Lower both without flattening it.
pub(super) fn list_parts<'a>(
    items: &'a [Term],
    tail: Option<&'a Term>,
) -> (Vec<&'a Term>, Option<&'a Term>) {
    let mut parts: Vec<_> = items.iter().collect();
    if tail.is_none()
        && let Some(last) = items.last()
        && let Some((op, _, args)) = triple(last)
        && atom(op) == Some("|")
        && let Some([head, rest]) = list(args)
    {
        parts.pop();
        parts.push(head);
        return (parts, Some(rest));
    }
    (parts, tail)
}

fn map(entries: &[Term], id: &str, span: &Span, refs: &mut Lowering) -> Result<Node, String> {
    if let Some(regex) = super::regex::literal(entries, id, span, refs)? {
        return Ok(regex);
    }
    if let [update] = entries
        && let Some((op, _, args)) = triple(update)
        && atom(op) == Some("|")
    {
        let Some([base, changes]) = list(args) else {
            return Err(format!("{id}: invalid map update"));
        };
        let Some([one]) = list(changes) else {
            return Err(format!("{id}: unsupported multiple map updates"));
        };
        let [key, value] = tuple(one) else {
            return Err(format!("{id}: invalid map update entry"));
        };
        return Ok(Node::MapUpdate {
            map: Box::new(expression(base, format!("{id}.map"), span, refs)?),
            key: Box::new(expression(key, format!("{id}.key"), span, refs)?),
            value: Box::new(expression(value, format!("{id}.value"), span, refs)?),
        });
    }
    let mut pairs = Vec::new();
    for (index, pair) in entries.iter().enumerate() {
        let [key, value] = tuple(pair) else {
            return Err(format!("{id}: invalid map entry"));
        };
        pairs.push((
            expression(key, format!("{id}.{index}.key"), span, refs)?,
            expression(value, format!("{id}.{index}.value"), span, refs)?,
        ));
    }
    Ok(Node::Map { entries: pairs })
}
pub(super) fn expression(
    term: &Term,
    id: String,
    parent: &Span,
    refs: &mut Lowering,
) -> Result<Expr, String> {
    let span = triple(term).map_or_else(|| parent.clone(), |(_, meta, _)| location(meta, parent));
    let children = |args: &[Term], refs: &mut Lowering| -> Result<Vec<Expr>, String> {
        args.iter()
            .enumerate()
            .map(|(index, arg)| expression(arg, format!("{id}.{index}"), &span, refs))
            .collect()
    };
    if let Some(version) = variable(term) {
        refs.read(version);
        return Ok(Expr {
            id,
            span,
            node: Node::Variable { version },
        });
    }
    let node = match term {
        Term::Binary(bytes) => Node::Binary {
            hex: super::bits::hex(bytes),
        },
        Term::BitBinary { bytes, bits } => Node::Bitstring {
            hex: super::bits::hex(bytes),
            bit_length: (bytes.len() - 1) * 8 + usize::from(*bits),
        },
        Term::Integer(Integer::Small(value)) => Node::Integer {
            decimal: value.to_string(),
        },
        Term::Integer(Integer::Big {
            negative,
            magnitude,
        }) => Node::Integer {
            decimal: Big::from_le_bytes(*negative, magnitude).to_decimal(),
        },
        Term::Float(value) => Node::Float {
            bits: format!("{:016x}", value.to_bits()),
        },
        Term::List { items, tail } => {
            let (parts, rest) = list_parts(items, tail.as_deref());
            let items = parts
                .into_iter()
                .enumerate()
                .map(|(i, t)| expression(t, format!("{id}.{i}"), &span, refs))
                .collect::<Result<_, _>>()?;
            let tail = rest
                .map(|t| expression(t, format!("{id}.tail"), &span, refs).map(Box::new))
                .transpose()?;
            Node::List { items, tail }
        }
        Term::Atom(value) => Node::Atom {
            value: value.clone(),
            inspected: None,
            ansi: None,
        },
        Term::Tuple(parts) if matches!(parts.as_slice(),[tag,_,_,_] if atom(tag)==Some("enumerable_delegate")) =>
        {
            use crate::wire::EnumerableSource;
            let domain = match atom(&parts[2]) {
                Some("Elixir.Enumerable.List") => EnumerableSource::List,
                Some("Elixir.Enumerable.Range") => EnumerableSource::Range,
                Some("Elixir.Enumerable") => EnumerableSource::ListOrRange,
                _ => return Err("invalid delegated source".into()),
            };
            Node::EnumerableDelegate {
                source: Box::new(expression(&parts[3], format!("{id}.source"), &span, refs)?),
                domain,
            }
        }
        Term::Tuple(pair) if pair.len() == 2 => Node::Tuple {
            items: children(pair, refs)?,
        },

        _ => {
            let Some((head, meta, args)) = triple(term) else {
                return Err(format!("{id}: unsupported expression {term:?}"));
            };
            let args = list(args).ok_or_else(|| format!("{id}: invalid call"))?;
            match atom(head) {
                Some("super") => {
                    let [kind, Term::Atom(name)] =
                        tuple(get(meta, "super").ok_or("missing super target")?)
                    else {
                        return Err("invalid super target".into());
                    };
                    if !matches!(atom(kind), Some("def" | "defp")) {
                        return Err("unsupported super call".into());
                    }
                    Node::Call {
                        module: None,
                        name: name.clone(),
                        args: children(args, refs)?,
                    }
                }
                Some("=") => {
                    let [left, right] = args else {
                        return Err("invalid assignment".into());
                    };
                    Node::Assignment {
                        pattern: Box::new(patterns::pattern(
                            left,
                            format!("{id}.pattern"),
                            &span,
                            refs,
                        )?),
                        value: Box::new(expression(right, format!("{id}.value"), &span, refs)?),
                    }
                }
                Some("case") => {
                    let [subject, options] = args else {
                        return Err("invalid case".into());
                    };
                    let forms = get(options, "do")
                        .and_then(list)
                        .ok_or("invalid case clauses")?;
                    Node::Case {
                        subject: Box::new(expression(
                            subject,
                            format!("{id}.subject"),
                            &span,
                            refs,
                        )?),
                        clauses: patterns::cases(forms, &id, &span, refs)?,
                    }
                }
                Some("__block__") => Node::Block {
                    items: children(args, refs)?,
                },
                Some("{}") => Node::Tuple {
                    items: children(args, refs)?,
                },
                Some("%{}") => map(args, &id, &span, refs)?,
                Some("fn") => closures::lift(args, &id, &span, refs)?,
                Some("receive") => patterns::receive(args, &id, &span, refs)?,
                Some("<<>>") => super::bits::build(args, &id, &span, refs)?,
                Some("try") => super::handlers::lower(args, &id, &span, refs)?,
                Some("for") => super::branches::comprehension(args, &id, &span, refs)?,
                Some("with") => super::branches::with(args, &id, &span, refs)?,
                Some("cond") => super::branches::cond(args, &id, &span, refs)?,
                Some("&") => closures::capture(args)?,
                Some("%") => super::structs::literal(args, &id, &span, refs)?,
                Some(name) => Node::Call {
                    module: None,
                    name: name.into(),
                    args: children(args, refs)?,
                },
                None => {
                    let Some((dot, _, receiver)) = triple(head) else {
                        return Err(format!("{id}: invalid call"));
                    };

                    if atom(dot) != Some(".") {
                        return Err(format!("{id}: invalid remote call"));
                    }
                    match list(receiver) {
                        Some([Term::Atom(module), Term::Atom(name)]) => {
                            if module == "Elixir.Kernel"
                                && name == "struct"
                                && let [Term::Atom(tag)] = args
                                && let Some(fields) = super::structs::defaults(tag, refs)?
                            {
                                let node = super::structs::literal(&fields, &id, &span, refs)?;
                                return Ok(Expr { id, span, node });
                            }
                            if module == "Elixir.Map"
                                && name == "update!"
                                && let Some(fused) = super::map_paths::fuse(term)
                            {
                                return expression(&fused, id, &span, refs);
                            }
                            if module == "erlang"
                                && name == "error"
                                && let Some(message) = super::handlers::raised(args)
                            {
                                let node = Node::Raise {
                                    message: Box::new(expression(
                                        &message,
                                        format!("{id}.message"),
                                        &span,
                                        refs,
                                    )?),
                                };
                                return Ok(Expr { id, span, node });
                            }
                            let args = children(args, refs)?;
                            refs.report.exception_message |= module == "Elixir.Exception"
                                && name == "message"
                                && args.len() == 1;
                            refs.report.unicode_conversion |=
                                super::helpers::unicode(module, name, args.len());
                            refs.report.calls.insert((
                                span.line as usize,
                                span.column as usize,
                                module.clone(),
                            ));
                            Node::Call {
                                module: Some(module_name(module).into()),
                                name: name.clone(),
                                args,
                            }
                        }
                        Some([target, Term::Atom(name)]) => {
                            let args = children(args, refs)?;
                            let receiver = Box::new(expression(
                                target,
                                format!("{id}.receiver"),
                                &span,
                                refs,
                            )?);
                            if args.is_empty() && is_true(meta, "no_parens") {
                                Node::Field {
                                    receiver,
                                    name: name.clone(),
                                }
                            } else {
                                Node::DynamicCall {
                                    receiver,
                                    name: name.clone(),
                                    arity: args.len(),
                                    args,
                                }
                            }
                        }
                        Some([target]) => {
                            let args = children(args, refs)?;
                            let callee =
                                Box::new(expression(target, format!("{id}.callee"), &span, refs)?);
                            Node::Invoke { callee, args }
                        }
                        _ => return Err(format!("{id}: invalid call target")),
                    }
                }
            }
        }
    };
    if let Node::FunctionRef {
        module_atom: Some(module),
        name,
        arity,
        ..
    } = &node
    {
        refs.report.captures.insert(module.clone());
        refs.report.exception_message |=
            module == "Elixir.Exception" && name == "message" && *arity == 1;
        refs.report.unicode_conversion |= super::helpers::unicode(module, name, *arity);
    }
    Ok(Expr { id, span, node })
}
