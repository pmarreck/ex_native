//! When a handler reads a trace, its callers have not unwound yet.
//! Borrow the path only in functions that can reach such a read.
use super::{Representation, actor_frames, source_frame};
use crate::analysis::{ExprKind, FunctionId, Program, TypedExpr};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Paths<'a> {
    functions: BTreeSet<&'a FunctionId>,
    frames: actor_frames::Frames<'a>,
}

impl<'a> Paths<'a> {
    pub(super) fn collect(program: &'a Program) -> Option<Self> {
        program.actor_failures.as_ref()?;
        let mut functions = BTreeSet::new();
        let mut parents = BTreeMap::<_, Vec<_>>::new();
        for (id, function) in &program.functions {
            function.body.walk(&mut |expr| match &expr.kind {
                ExprKind::TryStacktrace { .. } => {
                    functions.insert(id);
                }
                ExprKind::Call(target, _) | ExprKind::TailCall { target, .. } => {
                    parents.entry(target).or_default().push(id);
                }
                _ => {}
            });
        }
        if functions.is_empty() {
            return None;
        }
        let mut open: Vec<_> = functions.iter().copied().collect();
        while let Some(id) = open.pop() {
            for parent in parents.remove(id).unwrap_or_default() {
                if functions.insert(parent) {
                    open.push(parent);
                }
            }
        }
        let mut frames = actor_frames::Frames::new();
        for &id in &functions {
            let function = &program.functions[id];
            if !function.native_helper {
                actor_frames::collect_calls(
                    &function.body,
                    &function.origin,
                    true,
                    &|_, _| false,
                    true,
                    &mut frames,
                );
            }
        }
        Some(Self { functions, frames })
    }
}

impl Representation<'_> {
    pub(super) fn tracks_callers(self, id: &FunctionId) -> bool {
        self.paths.is_some_and(|paths| paths.functions.contains(id))
    }

    pub(super) fn caller_arg(self, id: &FunctionId, expr: &TypedExpr) -> Option<String> {
        if !self.tracks_callers(id) {
            return None;
        }
        let frames = &self.paths?.frames;
        Some(
            if let Some(origin) = frames.get(&actor_frames::site(expr)) {
                let frame = source_frame(origin, &expr.span, self);
                format!("&_callers.enter(&[&{frame}])")
            } else {
                "_callers".to_owned()
            },
        )
    }

    // Actor callbacks run on their own stack and can outlive the caller.
    // Never capture its borrowed path in the stored future. A tail-call
    // continuation stays on the same stack and keeps its existing path.
    pub(super) fn begin_actor_callback(self, rust: &mut String) {
        rust.push_str("Box::pin(async move { ");
        self.reset_callers(rust);
    }

    pub(super) fn reset_callers(self, rust: &mut String) {
        if self.paths.is_some() {
            rust.push_str("let _callers = &CallerPath::ROOT; ");
        }
    }
}
