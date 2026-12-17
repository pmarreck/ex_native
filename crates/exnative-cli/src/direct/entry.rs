//! ExNative entry annotations belong to the source language. Strip them
//! before expansion and resolve the name against actual exported definitions.
use super::{Function, Term, atom, list, triple};
use crate::wire::ScriptEntry;
use exnative_expander::meta::line;

pub(super) struct Tag {
    name: String,
    line: i64,
}

pub(super) fn extract(file: &str, forms: &mut Term) -> Result<Option<Tag>, String> {
    let mut tag = None;
    if file.ends_with(".exn") {
        visit(file, forms, &mut tag)?;
    }
    Ok(tag)
}

fn visit(file: &str, form: &mut Term, found: &mut Option<Tag>) -> Result<(), String> {
    let Term::Tuple(nodes) = form else {
        return Ok(());
    };
    let [op, _, Term::List { items, tail: None }] = &mut nodes[..] else {
        return Ok(());
    };
    match atom(op) {
        Some("__block__") => {
            for node in items {
                visit(file, node, found)?;
            }
        }
        Some("defmodule") => {
            let [
                _,
                Term::List {
                    items: options,
                    tail: None,
                },
            ] = &mut items[..]
            else {
                return Ok(());
            };
            for option in options {
                let Term::Tuple(pair) = option else { continue };
                if let [key, body] = &mut pair[..]
                    && atom(key) == Some("do")
                {
                    module_body(file, body, found)?;
                    visit(file, body, found)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn module_body(file: &str, body: &mut Term, found: &mut Option<Tag>) -> Result<(), String> {
    let forms = match body {
        Term::Tuple(fields) if matches!(fields.first().and_then(atom), Some("__block__")) => {
            let Some(Term::List { items, tail: None }) = fields.get_mut(2) else {
                return Ok(());
            };
            items
        }
        other => {
            if let Some(at) = annotation(other) {
                return Err(missing(file, at));
            }
            return Ok(());
        }
    };
    let mut pending = None;
    for form in forms.iter() {
        if let Some(at) = pending.take() {
            let tag = definition(form).ok_or_else(|| {
                format!("{file}:{at}: @entry must immediately precede a public zero-arity function")
            })?;
            if found.replace(tag).is_some() {
                return Err(format!(
                    "{file}:1: multiple or unresolved @entry functions, use one public zero-arity entry"
                ));
            }
        } else {
            pending = annotation(form);
        }
    }
    if let Some(at) = pending {
        return Err(missing(file, at));
    }
    forms.retain(|form| annotation(form).is_none());
    Ok(())
}

fn missing(file: &str, at: i64) -> String {
    format!("{file}:{at}: @entry requires a following public zero-arity function")
}

fn annotation(form: &Term) -> Option<i64> {
    let (op, meta, args) = triple(form)?;
    let [attribute] = list(args)? else {
        return None;
    };
    let (key, _, value) = triple(attribute)?;
    (atom(op) == Some("@")
        && atom(key) == Some("entry")
        && (atom(value) == Some("nil")
            || matches!(list(value), Some([v]) if atom(v) == Some("true"))))
    .then(|| line(meta))
}

fn definition(form: &Term) -> Option<Tag> {
    let (op, meta, args) = triple(form)?;
    if atom(op) != Some("def") {
        return None;
    }
    let [head, _] = list(args)? else { return None };
    let (mut name, _, mut params) = triple(head)?;
    while atom(name) == Some("when") {
        (name, _, params) = triple(list(params)?.first()?)?;
    }
    if atom(params) != Some("nil") && !list(params)?.iter().all(default_argument) {
        return None;
    }
    Some(Tag {
        name: atom(name)?.into(),
        line: line(meta),
    })
}

pub(super) fn resolve(
    file: &str,
    tag: Option<Tag>,
    script: Option<ScriptEntry>,
    functions: &[Function],
) -> Result<Option<ScriptEntry>, String> {
    let mut exports = functions.iter().filter(|f| f.public && f.arity == 0);
    if let Some(tag) = tag {
        // The expanded module name accounts for nesting and aliases.
        let mut candidates =
            exports.filter(|f| f.name == tag.name && i64::from(f.span.line) == tag.line);
        if let (Some(f), None) = (candidates.next(), candidates.next()) {
            return Ok(Some(ScriptEntry {
                module: f.module.clone(),
                name: tag.name,
            }));
        }
        return Err(format!(
            "{file}:{}: @entry must identify one exported zero-arity function at this source location",
            tag.line
        ));
    }
    if file.ends_with(".exn") && exports.any(|f| f.name == "main") {
        // Let normal main/0 selection diagnose ambiguity. An explicit
        // --entry still takes precedence in the shared CLI.
        return Ok(None);
    }
    Ok(script)
}

fn default_argument(arg: &Term) -> bool {
    let Some((op, _, args)) = triple(arg) else {
        return false;
    };
    atom(op) == Some(r"\\") && matches!(list(args), Some([_, _]))
}
