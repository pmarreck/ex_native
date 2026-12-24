//! The Erlang built-in that an expression calls, as a stacktrace names it.
//!
//! A failed built-in is the first frame of `__STACKTRACE__`, with its
//! arguments. Only a program that reads a stacktrace keeps them.
use super::{Analyzer, ExprKind, ListAccess, RadixOp, Target, Type, TypedExpr};
use crate::shapes::{Repr, Shapes};
use std::collections::BTreeMap;

/// The list type of the arguments, by the layouts of the operands.
pub(crate) type ArgumentLists = BTreeMap<Vec<Repr>, Type>;

pub(crate) struct BuiltinCall<'a> {
    pub function: &'static str,
    pub operands: Vec<&'a TypedExpr>,
}

impl BuiltinCall<'_> {
    pub fn argument_list(&self, lists: &ArgumentLists, shapes: &Shapes) -> Option<Type> {
        lists.get(&self.layouts(shapes)).copied()
    }

    fn layouts(&self, shapes: &Shapes) -> Vec<Repr> {
        self.operands
            .iter()
            .map(|operand| shapes.repr(operand.ty))
            .collect()
    }
}

impl ExprKind {
    pub(crate) fn builtin_call(&self) -> Option<BuiltinCall<'_>> {
        let (function, value, last) = match self {
            Self::ListAccess(ListAccess::Head, list) => ("hd", list, None),
            Self::ListAccess(ListAccess::Tail, list) => ("tl", list, None),
            Self::IntegerRadix {
                operation: RadixOp::Parse,
                value,
                radix,
            } => ("binary_to_integer", value, radix.as_deref()),
            Self::IntegerRadix {
                operation: RadixOp::ParseChars,
                value,
                radix,
            } => ("list_to_integer", value, radix.as_deref()),
            _ => return None,
        };
        let operands = std::iter::once(value.as_ref()).chain(last).collect();
        Some(BuiltinCall { function, operands })
    }
}

impl Analyzer<'_> {
    /// Whether a failed built-in keeps its arguments: for the exit reason
    /// of an actor, or for a handler that reads the stack.
    pub(super) fn retains_arguments(&self) -> bool {
        self.target == Target::Actor || self.caught_stack_layout.is_some()
    }

    /// Keeps the type of the arguments when a handler reads the stack.
    pub(super) fn retain_builtin_arguments(&mut self, kind: &ExprKind) {
        if self.caught_stack_layout.is_none() {
            return;
        }
        let Some(call) = kind.builtin_call() else {
            return;
        };
        if call
            .operands
            .iter()
            .all(|operand| self.shapes.is_sendable(operand.ty))
        {
            let element = self
                .shapes
                .union(call.operands.iter().map(|operand| operand.ty));
            let list = self.shapes.list(Some(element));
            let layouts = call.layouts(&self.shapes);
            self.argument_lists.insert(layouts, list);
        }
    }
}
