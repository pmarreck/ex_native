//! Transfer module sites through the literal parts of a case subject.
//! Matching itself stays in the evaluator (or the generated startup code).
use super::{BootWrite, Locals, Term, atom, invalidate, list, record, triple, tuple, variable};

pub(in super::super) fn bind(locals: &mut Locals, head: &Term, source: &Term) {
    let pattern = match call(head, "when") {
        Some([pattern, ..]) => pattern,
        _ => head,
    };
    // Each right-hand side uses the same outer environment. A name
    // rebound on the left cannot affect a sibling on the right.
    invalidate(locals, source);
    let mut writes = Vec::new();
    project(locals, pattern, source, &mut writes);
    shadow(locals, pattern);
    locals.bindings.extend(writes);
}

fn call<'a>(term: &'a Term, name: &str) -> Option<&'a [Term]> {
    let (op, _, args) = triple(term)?;
    (atom(op)? == name).then(|| list(args))?
}

fn elements(term: &Term) -> Option<&[Term]> {
    match tuple(term) {
        pair @ [_, _] => Some(pair),
        _ => call(term, "{}"),
    }
}

fn project(
    locals: &Locals,
    pattern: &Term,
    source: &Term,
    writes: &mut Vec<(String, Vec<BootWrite>)>,
) {
    if let Some(name) = variable(pattern) {
        if name != "_" {
            let mut value = Vec::new();
            record(locals, &mut value, Vec::new(), source);
            writes.push((name.to_owned(), value));
        }
    } else if let Some([left, right]) = call(pattern, "=") {
        project(locals, left, source, writes);
        project(locals, right, source, writes);
    } else if let Some((parts, values)) = elements(pattern)
        .zip(elements(source))
        .or_else(|| list(pattern).zip(list(source)))
        && parts.len() == values.len()
    {
        for (part, value) in parts.iter().zip(values) {
            project(locals, part, value, writes);
        }
    } else if let Some((fields, values)) = call(pattern, "%{}").zip(call(source, "%{}")) {
        // A computed key can replace any earlier entry. Never infer a
        // receiver from a map unless all source keys are literal atoms.
        let mut entries = std::collections::BTreeMap::new();
        for pair in values {
            let [Term::Atom(key), value] = tuple(pair) else {
                return;
            };
            entries.insert(key, value);
        }
        for field in fields {
            if let [Term::Atom(key), part] = tuple(field)
                && let Some(value) = entries.get(key)
            {
                project(locals, part, value, writes);
            }
        }
    }
}

// Case patterns introduce fresh bindings. Pinned names and guard reads
// still refer to the surrounding scope unless rebound in the pattern.
fn shadow(locals: &mut Locals, pattern: &Term) {
    if let Some(name) = variable(pattern) {
        locals.bindings.remove(name);
        return;
    }
    if let Some((op, _, args)) = triple(pattern) {
        match atom(op) {
            Some("^") => return,
            Some("when") => {
                if let Some([head, ..]) = list(args) {
                    shadow(locals, head);
                }
                return;
            }
            _ => {}
        }
    }
    if let Term::Tuple(parts) | Term::List { items: parts, .. } = pattern {
        for part in parts {
            shadow(locals, part);
        }
    }
    if let Term::List {
        tail: Some(tail), ..
    } = pattern
    {
        shadow(locals, tail);
    }
}
