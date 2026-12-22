//! Lower expressions after macro expansion. Calls carry the actual receiver,
//! while source references retain what the user wrote before rewriting.
use super::{Lowering, closures, location, patterns, tuple, variable};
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
        let changes = list(changes).ok_or_else(|| format!("{id}: invalid map changes"))?;
        let [one] = changes else {
            if changes.is_empty() {
                return Err(format!("{id}: empty map update"));
            }
            return super::updates::batch(base, changes, id, span, refs);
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
    let mut node = match term {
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
            let items = refs.operands(parts, &id, &span)?;
            let tail = rest
                .map(|t| expression(t, format!("{id}.tail"), &span, refs).map(Box::new))
                .transpose()?;
            Node::List { items, tail }
        }
        Term::Atom(value) => Node::Atom {
            value: value.clone(),
            inspected: None,
            ansi: ansi_fragment(value),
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
        Term::Tuple(parts) if matches!(parts.as_slice(), [tag, _, context] if atom(tag) == Some("__STACKTRACE__") && atom(context).is_some()) => {
            Node::Stacktrace
        }
        Term::Tuple(pair) if pair.len() == 2 => Node::Tuple {
            items: refs.operands(pair, &id, &span)?,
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
                        args: refs.operands(args, &id, &span)?,
                    }
                }
                Some("=") => {
                    let [left, right] = args else {
                        return Err("invalid assignment".into());
                    };
                    super::updates::bind(left, right, refs);
                    super::remote::bind_child(left, right, refs);
                    super::remote::bind(&mut refs.directories, left, right, |_, module| {
                        module.map_or(super::remote::Directory::Global, |m| {
                            super::remote::Directory::Via(m.clone())
                        })
                    });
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
                    super::call_types::condition::check(
                        meta,
                        subject,
                        forms,
                        &span,
                        refs.frame_file.as_deref(),
                        &mut refs.call_warnings,
                    );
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
                Some("__block__") if let Some(report) = super::debug::value(args)? => Node::Block {
                    items: children(&report, refs)?,
                },
                Some("__block__") => Node::Block {
                    items: children(args, refs)?,
                },
                Some("{}") => Node::Tuple {
                    items: refs.operands(args, &id, &span)?,
                },
                Some("%{}") => map(args, &id, &span, refs)?,
                Some("fn") => closures::lift(args, &id, &span, refs)?,
                Some("receive") => patterns::receive(args, &id, &span, refs)?,
                Some("<<>>") => super::bits::build(args, &id, &span, refs)?,
                Some("try") => super::handlers::lower(args, &id, &span, refs)?,
                Some("for") => super::branches::comprehension(args, &id, &span, refs)?,
                Some("with") => super::branches::with(args, &id, &span, refs)?,
                Some("cond") => super::branches::cond(args, &id, &span, refs)?,
                Some("&") => closures::capture(args, &id, &span, refs)?,
                Some("%") => super::structs::literal(args, &id, &span, refs)?,
                Some("exception")
                    if let Some(fields) = super::structs::exception(&refs.module, args, refs) =>
                {
                    super::structs::literal(&fields, &id, &span, refs)?
                }
                Some(name) => Node::Call {
                    module: None,
                    name: name.into(),
                    args: refs.operands(args, &id, &span)?,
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
                            if module == "lists"
                                && name == "map"
                                && let Some(text) = atom_word_input(args)
                            {
                                let value = expression(text, format!("{id}.words"), &span, refs)?;
                                return Ok(Expr {
                                    id,
                                    span,
                                    node: Node::AtomWords {
                                        value: Box::new(value),
                                    },
                                });
                            }
                            // The quote type-check marker is an identity operation.
                            // Its argument may contain effects, so lower it once.
                            if module == "elixir_quote"
                                && name == "validate_quote"
                                && let [quoted] = args
                            {
                                return expression(quoted, id, &span, refs);
                            }
                            if name == "exception"
                                && let Some(fields) = super::structs::exception(module, args, refs)
                            {
                                let node = super::structs::literal(&fields, &id, &span, refs)?;
                                return Ok(Expr { id, span, node });
                            }
                            if let Some((owner, value)) =
                                refs.exports.reflection(module, name, args)?
                            {
                                refs.report.linked_modules.insert(owner.to_owned());
                                refs.report.calls.insert((
                                    span.line as usize,
                                    span.column as usize,
                                    owner.to_owned(),
                                ));
                                return expression(&value, id, &span, refs);
                            }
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
                            let remote = super::remote::call(module, name, args, &id, &span, refs)?;
                            if let Some(warning) =
                                super::call_types::argument(module, &remote, &span)
                                && !refs.exports.shadows_library(module)
                                && !exnative_expander::meta::is_true(meta, "generated")
                            {
                                refs.call_warnings.push(warning);
                            }
                            remote
                        }
                        Some([target, Term::Atom(name)]) => {
                            let args = refs.operands(args, &id, &span)?;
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
                            let args = refs.operands(args, &id, &span)?;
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
    if let Some((_, meta, _)) = triple(term) {
        match &mut node {
            Node::Call { name, args, .. } => {
                refs.argument_sites
                    .locate(meta, name, args, &mut refs.report)
            }
            Node::Assignment { value, .. } => {
                refs.argument_sites
                    .locate_assignment(meta, value, &mut refs.report);
            }
            _ => {}
        }
    }
    if let Node::FunctionRef {
        module_atom: Some(module),
        name,
        arity,
        ..
    } = &node
    {
        refs.report.linked_modules.insert(module.clone());
        super::helpers::request(&mut refs.report, module, name, *arity);
        refs.report.exception_message |=
            module == "Elixir.Exception" && name == "message" && *arity == 1;
        refs.report.unicode_conversion |= super::helpers::unicode(module, name, *arity);
    }
    if let Node::Atom { value, .. } = &node {
        refs.literal_atoms.insert(value.clone());
    }
    Ok(Expr { id, span, node })
}

/// IO.ANSI.format_fragment/2 accepts these terminal controls as atoms.
/// Keep the atom value intact and supply its bytes to inspection separately.
fn ansi_fragment(name: &str) -> Option<String> {
    let code = match name {
        "clear" => return Some("\x1b[2J".into()),
        "clear_line" => return Some("\x1b[2K".into()),
        "home" => return Some("\x1b[H".into()),
        "reset" => 0,
        "bright" => 1,
        "faint" => 2,
        "italic" => 3,
        "underline" => 4,
        "blink_slow" => 5,
        "blink_rapid" => 6,
        "inverse" | "reverse" => 7,
        "conceal" => 8,
        "crossed_out" => 9,
        "primary_font" => 10,
        "normal" => 22,
        "not_italic" => 23,
        "no_underline" => 24,
        "blink_off" => 25,
        "inverse_off" | "reverse_off" => 27,
        "reveal" => 28,
        "not_crossed_out" => 29,
        "default_color" => 39,
        "default_background" => 49,
        "framed" => 51,
        "encircled" => 52,
        "overlined" => 53,
        "not_framed_encircled" => 54,
        "not_overlined" => 55,
        _ => {
            if let Some([digit @ b'1'..=b'9']) = name.as_bytes().strip_prefix(b"font_") {
                10 + (digit - b'0')
            } else {
                let light = name.strip_prefix("light_");
                let color = light.unwrap_or(name);
                let background = color.strip_suffix("_background");
                let index = match background.unwrap_or(color) {
                    "black" => 0,
                    "red" => 1,
                    "green" => 2,
                    "yellow" => 3,
                    "blue" => 4,
                    "magenta" => 5,
                    "cyan" => 6,
                    "white" => 7,
                    _ => return None,
                };
                30 + 60 * u8::from(light.is_some()) + 10 * u8::from(background.is_some()) + index
            }
        }
    };
    Some(format!("\x1b[{code}m"))
}

#[test]
fn ansi_names_and_non_fragments() {
    let (_, functions, _) = exnative_expander::modules_table::MODULES
        .iter()
        .find(|(module, _, _)| *module == "Elixir.IO.ANSI")
        .unwrap();
    for &(name, arity) in *functions {
        if arity == 0 {
            let fragment = !matches!(
                name,
                "enabled?"
                    | "syntax_colors"
                    | "cursor_up"
                    | "cursor_down"
                    | "cursor_left"
                    | "cursor_right"
            );
            assert_eq!(ansi_fragment(name).is_some(), fragment, "{name}");
        }
    }
    for (name, value) in [
        ("font_1", "11m"),
        ("green", "32m"),
        ("light_blue_background", "104m"),
        ("home", "H"),
    ] {
        assert_eq!(ansi_fragment(name), Some(format!("\x1b[{value}")));
    }
    for name in [
        "font_0",
        "font_10",
        "light_home",
        "bright_background",
        "unknown",
    ] {
        assert!(ansi_fragment(name).is_none());
    }
}

// The expanded interpolated ~w(...)a maps a unary binary_to_atom
// capture over String.split/1. Preserve the whole input so analysis can
// prove its finite domain before introducing any atoms.
fn atom_word_input(args: &[Term]) -> Option<&Term> {
    let [convert, split] = args else { return None };
    let (head, _, values) = triple(split)?;
    let [text] = list(values)? else { return None };
    let (dot, _, receiver) = triple(head)?;
    let [module, method] = list(receiver)? else {
        return None;
    };
    if atom(dot) != Some(".")
        || atom(module) != Some("Elixir.String")
        || atom(method) != Some("split")
    {
        return None;
    }
    let (op, _, capture) = triple(convert)?;
    if atom(op) != Some("&") {
        return None;
    }
    let target = closures::capture_target(list(capture)?).ok()?;
    (atom(target.module?) == Some("erlang") && target.name == "binary_to_atom" && target.arity == 1)
        .then_some(text)
}

#[test]
fn only_atom_words_require_a_finite_domain() {
    let source = r#"defmodule Words do
  def atoms(text), do: ~w(one #{text})a
  def strings(text), do: ~w(one #{text})s
  def chars(text), do: ~w(one #{text})c
end"#;
    let program = super::lower("words.ex", source, Some(Default::default())).unwrap();
    let finite: Vec<_> = program
        .functions
        .iter()
        .filter_map(|function| {
            let crate::wire::Implementation::Direct { body, .. } =
                function.implementation.as_ref()?
            else {
                return None;
            };
            matches!(body.node, Node::AtomWords { .. }).then_some(function.name.as_str())
        })
        .collect();
    assert_eq!(finite, ["atoms"]);
}
