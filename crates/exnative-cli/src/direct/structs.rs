//! Keep the declared order of a struct distinct from evaluation order.
//! A pattern tests its tag without evaluating or adding default fields.
use super::{Lowering, expression, patterns::pattern, tuple};
use crate::diagnostic::Span;
use crate::wire::{Node, Pattern, PatternNode, StructInspection};
use exnative_expander::meta::{atom, list, triple};
use exnative_expander::quoted::{inspect_atom, inspect_key};
use exnative_syntax::term::Term;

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
    let (declared, inspection) = if let Some(fields) = refs.declared.get(module) {
        let keys: Vec<_> = fields.iter().map(|(name, _, _)| name.clone()).collect();
        let labels = keys
            .iter()
            .map(|k| {
                Ok((
                    k.clone(),
                    inspect_key(k).ok_or("unsupported field spelling")?,
                ))
            })
            .collect::<Result<_, String>>()?;
        let name = inspect_atom(module).ok_or("unsupported struct spelling")?;
        (keys, Some(StructInspection { name, labels }))
    } else {
        let known = exnative_expander::structs::fields(module)
            .ok_or_else(|| format!("{id}: missing field declaration for {module}"))?;
        (
            known.iter().map(|(key, _, _)| (*key).into()).collect(),
            None,
        )
    };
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
