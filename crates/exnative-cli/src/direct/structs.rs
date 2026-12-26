//! Keep the declared order of a struct distinct from evaluation order.
//! A pattern tests its tag without evaluating or adding default fields.
use super::{Lowering, expression, patterns::pattern, tuple};
use crate::diagnostic::Span;
use crate::wire::{
    DefaultValue, DerivedInspection, Node, Pattern, PatternNode, StructConstructor,
    StructInspection,
};
use exnative_expander::meta::{atom, get, list, triple};
use exnative_expander::quoted::{inspect_atom, inspect_key};
use exnative_syntax::term::{Integer, Term};

fn parts(args: &[Term]) -> Result<(&Term, &[Term]), String> {
    let [module, map] = args else {
        return Err("invalid struct".into());
    };
    let Some((op, _, fields)) = triple(map) else {
        return Err("invalid struct body".into());
    };
    if atom(op) != Some("%{}") {
        return Err("invalid struct map".into());
    }
    Ok((module, list(fields).ok_or("invalid struct fields")?))
}

fn record(module: &str, span: &Span, refs: &mut Lowering) {
    refs.report
        .structs
        .insert((span.line as usize, span.column as usize, module.into()));
}

pub(super) fn literal(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<Node, String> {
    let (module, entries) = parts(args)?;
    let module = atom(module).ok_or("dynamic struct literal")?;
    record(module, span, refs);
    if let [entry] = entries
        && triple(entry).and_then(|(op, _, _)| atom(op)) == Some("|")
    {
        return Ok(Node::Unsupported {
            description: "struct update".into(),
        });
    }
    let mut fields = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let [Term::Atom(key), value] = tuple(entry) else {
            return Err("invalid struct field".into());
        };
        fields.push((
            key.clone(),
            expression(value, format!("{id}.{i}"), span, refs)?,
        ));
    }
    let (declared, default_inspect) = if let Some(fields) = refs.declared.get(module) {
        (
            fields
                .iter()
                .map(|(name, _, _)| name.clone())
                .collect::<Vec<_>>(),
            true,
        )
    } else {
        let known = exnative_expander::structs::fields(module)
            .ok_or_else(|| format!("{id}: missing field declaration for {module}"))?;
        // Only Inspect.Any uses the declaration's labels. Preserve the
        // specialized printers for dates, ranges, exceptions and so on.
        let implementation = format!("Elixir.Inspect.{}", super::module_name(module));
        let default_inspect =
            module == URI || exnative_expander::kernel::exports(&implementation).is_none();
        (
            known.iter().map(|(key, _, _)| (*key).into()).collect(),
            default_inspect,
        )
    };
    let inspection = default_inspect
        .then(|| inspection(module, &declared, refs))
        .transpose()?;
    Ok(Node::Struct {
        module: module.into(),
        fields,
        declared,
        inspection,
    })
}

pub(super) fn fields(
    module: Option<&Term>,
    items: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<PatternNode, String> {
    let mut entries = Vec::new();
    if let Some(module) = module {
        let key = pattern(&Term::atom("__struct__"), format!("{id}.tag"), span, refs)?;
        let mut tag = pattern(module, format!("{id}.module"), span, refs)?;
        if let Some(name) = atom(module) {
            record(name, span, refs);
        } else {
            tag = Pattern {
                span: tag.span.clone(),
                node: PatternNode::AtomOnly {
                    pattern: Box::new(tag),
                },
            };
        }
        entries.push((key, tag));
    }
    for (i, pair) in items.iter().enumerate() {
        let [key, value] = tuple(pair) else {
            return Err(format!("{id}: invalid map pattern"));
        };
        entries.push((
            map_key(key, format!("{id}.{i}.key"), span, refs)?,
            pattern(value, format!("{id}.{i}.value"), span, refs)?,
        ));
    }
    Ok(PatternNode::Fields { entries })
}

pub(super) fn match_struct(
    args: &[Term],
    id: &str,
    span: &Span,
    refs: &mut Lowering,
) -> Result<PatternNode, String> {
    let (module, items) = parts(args)?;
    fields(Some(module), items, id, span, refs)
}

fn map_key(term: &Term, id: String, origin: &Span, refs: &mut Lowering) -> Result<Pattern, String> {
    let (items, span) = match triple(term) {
        Some((op, meta, parts)) if atom(op) == Some("<<>>") => {
            if let Some(node) = list(parts).and_then(super::bits::key) {
                let span = super::location(meta, origin);
                let value = crate::wire::Expr {
                    id: format!("{id}.literal"),
                    span: span.clone(),
                    node,
                };
                return Ok(Pattern {
                    span,
                    node: PatternNode::Literal { value },
                });
            }
            return pattern(term, id, origin, refs);
        }
        Some((op, meta, parts)) if atom(op) == Some("{}") => (
            list(parts).ok_or("invalid map key tuple")?,
            super::location(meta, origin),
        ),
        _ if tuple(term).len() == 2 => (tuple(term), origin.clone()),
        _ => return pattern(term, id, origin, refs),
    };
    let items = items
        .iter()
        .enumerate()
        .map(|(i, key)| map_key(key, format!("{id}.{i}"), &span, refs))
        .collect::<Result<_, _>>()?;
    Ok(Pattern {
        span,
        node: PatternNode::Tuple { items },
    })
}

pub(super) type Declaration = Vec<(String, bool, Term)>;

/// Kernel.struct/1 uses __struct__/0, which leaves enforced keys at
/// their defaults. A %Module{} literal would require those keys.
pub(super) fn defaults(module: &str, refs: &Lowering) -> Result<Option<[Term; 2]>, String> {
    let field = |key: &str, value: Term| Term::tuple(vec![Term::atom(key), value]);
    let entries = if let Some(fields) = refs.declared.get(module) {
        fields
            .iter()
            .map(|(key, _, value)| {
                let value = exnative_expander::attributes::quote(value)
                    .map_err(|error| format!("struct default {module}.{key}: {error:?}"))?;
                Ok::<_, String>(field(key, value))
            })
            .collect::<Result<Vec<_>, _>>()?
    } else if let Some(fields) = exnative_expander::structs::fields(module) {
        fields
            .iter()
            .map(|(key, _, value)| field(key, value.escape()))
            .collect()
    } else {
        return Ok(None);
    };
    Ok(Some([
        Term::atom(module),
        Term::call(Term::atom("%{}"), Term::list(vec![]), Term::list(entries)),
    ]))
}
fn inspection(
    module: &str,
    declared: &[String],
    refs: &Lowering,
) -> Result<StructInspection, String> {
    let labels = declared
        .iter()
        .map(|k| {
            Ok((
                k.clone(),
                inspect_key(k).ok_or("unsupported field spelling")?,
            ))
        })
        .collect::<Result<_, String>>()?;
    let name = inspect_atom(module).ok_or("unsupported struct spelling")?;
    let derived = derived_inspection(module, &name, refs)?;
    Ok(StructInspection {
        name,
        labels,
        derived,
    })
}

/// The one struct of Elixir's library that the compiler prints by what it
/// derives: `@derive {Inspect, optional: [:authority]}`.
const URI: &str = "Elixir.URI";

fn derived_inspection(
    module: &str,
    name: &str,
    refs: &Lowering,
) -> Result<Option<Box<DerivedInspection>>, String> {
    if module == URI && !refs.declared.contains_key(module) {
        let fields = exnative_expander::structs::fields(module).ok_or("missing URI fields")?;
        return Ok(Some(Box::new(DerivedInspection {
            shown: fields.iter().map(|(field, ..)| (*field).into()).collect(),
            optional: [("authority".into(), DefaultValue::Atom("nil".into()))].into(),
            partial: false,
        })));
    }
    let Some(derived) = refs.derived_inspect.get(module) else {
        return Ok(None);
    };
    let fields = refs.declared.get(module).ok_or("derive without a struct")?;
    let optional = fields
        .iter()
        .filter(|(field, ..)| derived.optional.contains(field))
        .map(|(field, _, default)| {
            let value = default_value(default).ok_or_else(|| {
                format!(
                    "the optional field {field} of the Inspect that {name} derives has a \
                     default that is not supported: use an atom, a number that fits 64 bits, \
                     a binary, an empty map, or a list or tuple of them"
                )
            })?;
            Ok((field.clone(), value))
        })
        .collect::<Result<_, String>>()?;
    Ok(Some(Box::new(DerivedInspection {
        shown: derived.shown.clone(),
        optional,
        partial: derived.partial,
    })))
}

fn default_value(term: &Term) -> Option<DefaultValue> {
    let all = |items: &[Term]| items.iter().map(default_value).collect::<Option<Vec<_>>>();
    Some(match term {
        Term::Atom(atom) => DefaultValue::Atom(atom.clone()),
        Term::Integer(Integer::Small(value)) => DefaultValue::Integer(*value),
        Term::Float(value) => DefaultValue::Float(*value),
        Term::Binary(bytes) => DefaultValue::Binary(bytes.clone()),
        Term::List { items, tail: None } => DefaultValue::List(all(items)?),
        Term::Tuple(items) => DefaultValue::Tuple(all(items)?),
        Term::Map(entries) if entries.is_empty() => DefaultValue::EmptyMap,
        _ => return None,
    })
}

/// The generated constructor's initializer preserves @enforce_keys order.
/// The declaration has only membership flags, in field order. Leave every
/// handwritten __struct__/1 untouched.
pub(super) fn constructor(
    meta: &Term,
    clauses: &[Term],
    refs: &Lowering,
) -> Result<Option<(Term, StructConstructor)>, String> {
    if get(meta, "context").and_then(atom) != Some("Elixir.Kernel") {
        return Ok(None);
    }
    let module = &refs.module;
    let Some(fields) = refs.declared.get(module) else {
        return Ok(None);
    };
    let invalid = "invalid generated struct constructor";
    let [clause] = clauses else {
        return Err(invalid.into());
    };
    let [location, params, guards, body] = tuple(clause) else {
        return Err(invalid.into());
    };
    let Some([input]) = list(params) else {
        return Err(invalid.into());
    };
    let reduce = if let Some((op, _, args)) = triple(body)
        && atom(op) == Some("__block__")
    {
        let Some([binding, _]) = list(args) else {
            return Err(invalid.into());
        };
        let (op, _, args) = triple(binding).ok_or(invalid)?;
        let Some([_, reduce]) = list(args) else {
            return Err(invalid.into());
        };
        if atom(op) != Some("=") {
            return Err(invalid.into());
        }
        reduce
    } else {
        body
    };
    let (_, _, args) = triple(reduce).ok_or(invalid)?;
    let Some([_, initial, _]) = list(args) else {
        return Err(invalid.into());
    };
    let (defaults, required) = match tuple(initial) {
        [map, keys] => (map, keys.clone()),
        _ => (initial, Term::list(vec![])),
    };
    let declared: Vec<_> = fields.iter().map(|(name, ..)| name.clone()).collect();
    let inspection = Some(inspection(module, &declared, refs)?);
    let empty = Term::list(vec![]);
    let call = exnative_expander::rewrite::remote(
        &empty,
        Term::atom("Elixir.ExNative.Native.StructConstructor"),
        "construct",
        &empty,
        vec![
            input.clone(),
            defaults.clone(),
            Term::atom(module),
            required,
        ],
    );
    let clause = Term::tuple(vec![location.clone(), params.clone(), guards.clone(), call]);
    Ok(Some((
        clause,
        StructConstructor {
            fields: declared,
            inspection,
        },
    )))
}

/// Only specialize the generated exception/1. Overridden constructors can
/// transform their inputs or return another module's struct.
pub(super) fn exception(module: &str, args: &[Term], refs: &Lowering) -> Option<[Term; 2]> {
    if matches!(
        module,
        "Elixir.KeyError" | "Elixir.ArithmeticError" | "Elixir.ExUnit.AssertionError"
    ) && !refs.exports.defines_module(module)
    {
        return builtin_exception(module, args);
    }
    if !refs.exports.default_exception(module) {
        return None;
    }
    let fields = refs.declared.get(module)?;
    let [options] = args else { return None };
    construct(
        module,
        list(options)?,
        fields.iter().map(|(key, required, value)| {
            (key.as_str(), *required, || {
                exnative_expander::attributes::quote(value).ok()
            })
        }),
    )
}

fn builtin_exception(module: &str, args: &[Term]) -> Option<[Term; 2]> {
    let [options] = args else { return None };
    let fields = exnative_expander::structs::fields(module)?;
    construct(
        module,
        list(options)?,
        fields
            .iter()
            .map(|(key, required, value)| (*key, *required, || Some(value.escape()))),
    )
}

/// Missing defaults precede supplied values. Evaluate those exactly once
/// in source order. Invalid or ambiguous keys need ordinary dispatch.
fn construct<'a, F: FnOnce() -> Option<Term>>(
    module: &str,
    supplied: &[Term],
    fields: impl Iterator<Item = (&'a str, bool, F)>,
) -> Option<[Term; 2]> {
    let mut seen = std::collections::BTreeSet::new();
    for pair in supplied {
        let [Term::Atom(key), _] = tuple(pair) else {
            return None;
        };
        if !seen.insert(key.as_str()) {
            return None;
        }
    }
    let mut entries = Vec::new();
    for (key, required, default) in fields {
        if !seen.remove(key) {
            if required {
                return None;
            }
            entries.push(Term::tuple(vec![Term::atom(key), default()?]));
        }
    }
    if !seen.is_empty() {
        return None;
    }
    entries.extend_from_slice(supplied);
    Some([
        Term::atom(module),
        Term::call(Term::atom("%{}"), Term::list(vec![]), Term::list(entries)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_error_accepts_message_but_not_unknown_keys() {
        let module = "Elixir.ArithmeticError";
        let message = Term::keywords(vec![("message", Term::Binary(b"m".to_vec()))]);
        let constructor = builtin_exception(module, std::slice::from_ref(&message)).unwrap();
        let (_, fields) = parts(&constructor).unwrap();
        assert_eq!(&fields[1..], list(&message).unwrap());
        assert!(
            builtin_exception(module, &[Term::keywords(vec![("other", Term::int(0))])]).is_none()
        );
    }

    #[test]
    fn key_error_preserves_evaluation_order_and_checks_keys() {
        let args = Term::keywords(vec![("term", Term::int(1)), ("key", Term::int(2))]);
        let result = builtin_exception("Elixir.KeyError", std::slice::from_ref(&args)).unwrap();
        let (_, fields) = parts(&result).unwrap();
        assert_eq!(&fields[2..], list(&args).unwrap());
        assert_eq!(
            fields[0],
            Term::tuple(vec![Term::atom("__exception__"), Term::atom("true")])
        );
        assert_eq!(
            fields[1],
            Term::tuple(vec![Term::atom("message"), Term::atom("nil")])
        );
        assert!(
            builtin_exception(
                "Elixir.KeyError",
                &[Term::keywords(vec![
                    ("key", Term::int(1)),
                    ("key", Term::int(2))
                ])]
            )
            .is_none()
        );
        assert!(
            builtin_exception(
                "Elixir.KeyError",
                &[Term::keywords(vec![("bad", Term::int(1))])]
            )
            .is_none()
        );
        assert!(builtin_exception("Elixir.KeyError", &[Term::atom("options")]).is_none());
    }
}
