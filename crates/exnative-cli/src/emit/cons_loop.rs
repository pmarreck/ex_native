//! Synchronous self calls in the tail of a list construction. The source still
//! has a caller on failure, so replay those continuation sites explicitly.
use super::{
    Mapping, Representation, actor_frames, call_argument, list_element, list_prepend, list_values,
    source_frame,
};
use crate::analysis::{ExprKind, FunctionId, FunctionTail, LoweredFunction, TypedExpr};
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(super) struct Plan<'a> {
    function: &'a LoweredFunction,
    sites: Vec<&'a TypedExpr>,
    traced: bool,
}

fn after_bindings(body: &TypedExpr) -> &TypedExpr {
    let mut current = body;
    while let ExprKind::Case {
        failure: crate::analysis::MatchFailure::Assignment(_),
        clauses,
        ..
    } = &current.kind
        && let [assignment] = clauses.as_slice()
    {
        current = &assignment.body;
    }
    current
}

fn split(body: &TypedExpr) -> (&[TypedExpr], &TypedExpr) {
    if let ExprKind::Block(items) = &body.kind
        && let Some((last, prefix)) = items.split_last()
    {
        (prefix, last)
    } else {
        (&[], body)
    }
}

fn components(body: &TypedExpr) -> Option<(&[TypedExpr], &TypedExpr)> {
    match &body.kind {
        ExprKind::List {
            items,
            tail: Some(tail),
        }
        | ExprKind::ConsVariants { items, tail, .. } => Some((items, tail)),
        _ => None,
    }
}

pub(super) fn plan<'a>(
    id: &FunctionId,
    function: &'a LoweredFunction,
    representation: Representation<'_>,
) -> Option<Plan<'a>> {
    if !matches!(function.tail, FunctionTail::Ordinary | FunctionTail::Loop)
        || representation.suspending.contains(id)
        || representation.warning_callers.is_some()
        || representation.track_function
        || representation.in_message
        || function.body.diverges()
    {
        return None;
    }
    let ExprKind::Case { clauses, .. } = &function.body.kind else {
        return None;
    };
    let mut sites = Vec::new();
    let shapes = representation.shapes;
    let result = function.body.ty;
    for clause in clauses {
        let (_, body) = split(after_bindings(&clause.body));
        let Some((items, tail)) = components(body) else {
            continue;
        };
        if items.is_empty()
            || !matches!(&tail.kind, ExprKind::Call(target, _) if target == id)
            || !shapes.same_repr(tail.ty, result)
            || !shapes
                .alternatives(&body.ty)
                .iter()
                .all(|&ty| shapes.contains_repr(shapes.alternatives(&result), ty))
            || (matches!(body.kind, ExprKind::List { .. })
                && list_element(body.ty, shapes).is_none())
        {
            continue;
        }
        sites.push(body);
    }
    (!sites.is_empty()).then_some(Plan {
        function,
        sites,
        traced: representation.tracks_callers(id),
    })
}

impl Plan<'_> {
    pub(super) fn start(&self, rust: &mut String, result: &str, rep: Representation<'_>) {
        rust.push_str("enum ConsStep { ");
        for (i, body) in self.sites.iter().enumerate() {
            let (items, _) = components(body).unwrap();
            write!(rust, "Arm{i}(").unwrap();
            if matches!(body.kind, ExprKind::List { .. }) {
                let elem = list_element(body.ty, rep.shapes).unwrap();
                write!(rust, "[{};{}]", rep.rust_type(elem), items.len()).unwrap();
            } else {
                for item in items {
                    write!(rust, "{},", rep.rust_type(item.ty)).unwrap();
                }
            }
            rust.push_str("), ");
        }
        write!(rust, "}} let mut _pending = Vec::new(); let mut _answer = {{ let _heads = &mut _pending; (move || -> {result} {{ ").unwrap();
        if self.traced {
            rust.push_str("let mut _sites: Vec<&'static SourceFrame> = Vec::new(); ");
        }
        rust.push_str("'exn_self: loop { ");
        if self.traced {
            rust.push_str("let _callers = &_callers.enter(&_sites); ");
        }
        rust.push_str("return Ok(");
    }

    pub(super) fn finish(&self, rust: &mut String, rep: Representation<'_>) {
        let result = self.function.body.ty;
        rust.push_str(
            "); } })() }; for _step in _pending.into_iter().rev() { _answer = match _step { ",
        );
        for (i, body) in self.sites.iter().enumerate() {
            let (items, tail) = components(body).unwrap();
            write!(rust, "ConsStep::Arm{i}(").unwrap();
            if matches!(body.kind, ExprKind::List { .. }) {
                rust.push_str("items");
            } else {
                for j in 0..items.len() {
                    write!(rust, "_head{j},").unwrap();
                }
            }
            write!(
                rust,
                ") => match _answer {{ Ok(_tail) => {{ let _body: {} = ",
                rep.rust_type(body.ty)
            )
            .unwrap();
            if let ExprKind::ConsVariants { layouts, .. } = &body.kind {
                super::cons_result(rust, items, tail.ty, layouts, body.ty, rep.shapes);
            } else {
                rust.push_str(&list_prepend("_tail", tail.ty, body.ty, rep.shapes));
            }
            let converted = rep.shapes.convert("_body", body.ty, result);
            write!(rust, "; Ok({converted}) }}, Err(error) => Err(error").unwrap();
            if let Some(origin) = rep.actor_frames.get(&actor_frames::site(tail)) {
                let frame = source_frame(origin, &tail.span, rep);
                write!(rust, ".with_source_frame({frame})").unwrap();
            }
            rust.push_str("), }, ");
        }
        rust.push_str("}; } _answer\n}\n\n");
    }

    pub(super) fn site(&self, body: &TypedExpr) -> Option<usize> {
        self.sites
            .iter()
            .position(|s| std::ptr::eq(*s, split(body).1))
    }

    pub(super) fn leaves_case(&self, body: &TypedExpr) -> bool {
        let current = after_bindings(body);
        self.site(current).is_some()
    }

    pub(super) fn transfer<'a>(
        &self,
        (site, body): (usize, &'a TypedExpr),
        indices: &BTreeMap<&FunctionId, usize>,
        rust: &mut String,
        line: usize,
        mappings: &mut Vec<Mapping<'a>>,
        rep: Representation<'_>,
    ) {
        let (prefix, body) = split(body);
        rust.push_str("{ ");
        super::block_prefix(prefix, indices, rust, line, mappings, rep);
        let (items, tail) = components(body).unwrap();
        let ExprKind::Call(target, args) = &tail.kind else {
            unreachable!()
        };
        mappings.push(Mapping {
            generated_line: line,
            node: &body.id,
            source: &body.span,
        });
        write!(rust, "let _items = ConsStep::Arm{site}(").unwrap();
        if matches!(body.kind, ExprKind::List { .. }) {
            list_values(items, body.ty, indices, rust, line, mappings, rep);
        } else {
            for item in items {
                super::expression(item, indices, rust, line, mappings, rep);
                rust.push(',');
            }
        }
        rust.push_str("); let _next = (");
        mappings.push(Mapping {
            generated_line: line,
            node: &tail.id,
            source: &tail.span,
        });
        for (i, arg) in args.iter().enumerate() {
            call_argument(arg, target, i, indices, rust, line, mappings, rep);
            rust.push_str(", ");
        }
        rust.push_str("); _heads.push(_items); ");
        // Only the latest distinct sites can be observed. Bound the extra
        // trace storage even if every item comes from a different arm.
        if self.traced
            && let Some(origin) = rep.actor_frames.get(&actor_frames::site(tail))
        {
            let frame = source_frame(origin, &tail.span, rep);
            write!(
                rust,
                "let _site = &{frame}; if _sites.last() != Some(&_site) {{ if _sites.len() == DEFAULT_BACKTRACE_DEPTH {{ _sites.remove(0); }} _sites.push(_site); }} "
            )
            .unwrap();
        }
        rust.push('(');
        for (version, _) in &self.function.params {
            write!(rust, "v{version}, ").unwrap();
        }
        rust.push_str(") = _next; continue 'exn_self; } ");
    }
}
