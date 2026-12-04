use crate::analysis::{ExprKind, FunctionId, Program, TypedExpr};
use std::collections::BTreeMap;

pub(super) type Callers = BTreeMap<usize, String>;

fn identity(expression: &TypedExpr) -> usize {
    std::ptr::from_ref(expression).addr()
}

pub(super) fn collect(program: &Program) -> Callers {
    let mut callers = BTreeMap::new();
    for function in program.functions.values() {
        let origin = &function.origin;
        let scope = format!(
            "{}.{}/{}@{}:{}",
            origin.module, origin.name, origin.arity, function.span.line, function.span.column,
        );
        visit(&function.body, &scope, true, &mut callers);
    }
    callers
}

pub(super) fn caller<'a>(callers: &'a Callers, expression: &TypedExpr) -> &'a str {
    callers
        .get(&identity(expression))
        .map_or("\"<runtime>\"", String::as_str)
}

pub(super) fn system_helper(id: &FunctionId) -> bool {
    let name = id
        .name
        .split_once("$native")
        .map_or(id.name.as_str(), |(base, _)| base);
    id.module == "ExNative.Native.SystemTime"
        && matches!(
            name,
            "convert_time_unit" | "monotonic_time" | "system_time" | "os_time" | "time_offset"
        )
}

fn visit(expression: &TypedExpr, scope: &str, returned: bool, callers: &mut Callers) {
    match &expression.kind {
        ExprKind::Call(_, arguments) => {
            let caller = if returned {
                "_warning_parent".into()
            } else {
                format!("{scope:?}")
            };
            callers.insert(identity(expression), caller);
            for argument in arguments {
                visit(argument, scope, false, callers);
            }
        }
        ExprKind::Block(expressions) => {
            if let Some((last, before)) = expressions.split_last() {
                for expression in before {
                    visit(expression, scope, false, callers);
                }
                visit(last, scope, returned, callers);
            }
        }
        ExprKind::Cond(clauses) => {
            for (guard, body) in clauses {
                visit(guard, scope, false, callers);
                visit(body, scope, returned, callers);
            }
        }
        ExprKind::Case { clauses, .. } => {
            for child in expression.children() {
                let result = clauses
                    .iter()
                    .any(|clause| std::ptr::eq(&clause.body, child));
                visit(child, scope, returned && result, callers);
            }
        }
        ExprKind::ForLoop { body, .. } | ExprKind::ForEnumerable { body, .. } => {
            let iteration = format!("{scope}/for@{}", expression.id);
            for child in expression.children() {
                let inside = std::ptr::eq(body.as_ref(), child);
                visit(
                    child,
                    if inside { &iteration } else { scope },
                    false,
                    callers,
                );
            }
        }
        _ => {
            for child in expression.children() {
                visit(child, scope, false, callers);
            }
        }
    }
}
