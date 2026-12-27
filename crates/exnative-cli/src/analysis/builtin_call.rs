//! The Erlang built-in that an expression calls, as a stacktrace names it.
//!
//! A failed built-in is the first frame of `__STACKTRACE__`, with its
//! arguments. Only a program that reads a stacktrace keeps them.
use super::ets::EtsOperation;
use super::iodata::IodataOperation;
use super::{Analyzer, ExprKind, ListAccess, RadixOp, Target, Type, TypedExpr};
use crate::shapes::{Repr, Shapes};
use std::collections::BTreeMap;

/// The list type of the arguments, by the layouts of the operands.
pub(crate) type ArgumentLists = BTreeMap<Vec<Repr>, Type>;

pub(crate) struct BuiltinCall<'a> {
    pub module: &'static str,
    pub function: &'static str,
    pub operands: Vec<&'a TypedExpr>,
}

impl BuiltinCall<'_> {
    /// The module that words the error, as the frame names it.
    pub fn error_info(&self) -> &'static str {
        if self.module == "erlang" {
            "erl_erts_errors"
        } else {
            "erl_stdlib_errors"
        }
    }

    /// Whether the call, as the last one of a function, replaces its frame.
    /// The erlang module defines these in Erlang, so that calling one is an
    /// ordinary tail call. Others keep the frame of their caller.
    pub fn replaces_caller(&self) -> bool {
        match (self.module, self.function) {
            ("erlang", "binary_to_integer" | "list_to_integer") => true,
            ("erlang", "binary_to_existing_atom" | "binary_to_atom") => self.operands.len() == 1,
            _ => false,
        }
    }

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
            Self::IntegerRadix {
                operation: RadixOp::Format,
                value,
                radix,
            } => ("integer_to_binary", value, radix.as_deref()),
            Self::IntegerRadix {
                operation: RadixOp::FormatChars,
                value,
                radix,
            } => ("integer_to_list", value, radix.as_deref()),
            Self::Iodata { value, operation } => match operation {
                IodataOperation::Flatten => ("iolist_to_binary", value, None),
                IodataOperation::Length => ("iolist_size", value, None),
                IodataOperation::ListToBinary => ("list_to_binary", value, None),
            },
            Self::BinaryAtom(call) => {
                let function = if call.operation.existing() {
                    "binary_to_existing_atom"
                } else {
                    "binary_to_atom"
                };
                (function, &call.value, call.encoding.as_deref())
            }
            Self::BinaryCopy(binary, count) => ("copy", binary, Some(count.as_ref())),
            // The others report errors in a match specification, too.
            Self::Ets(call) => {
                let function = match call.operation {
                    EtsOperation::Insert => "insert",
                    EtsOperation::InsertNew => "insert_new",
                    EtsOperation::Lookup => "lookup",
                    EtsOperation::LookupElement { .. } => "lookup_element",
                    EtsOperation::Member => "member",
                    EtsOperation::Take => "take",
                    EtsOperation::Delete | EtsOperation::DeleteTable => "delete",
                    EtsOperation::DeleteObject => "delete_object",
                    EtsOperation::Exists => "info",
                    _ => return None,
                };
                return Some(BuiltinCall {
                    module: "ets",
                    function,
                    operands: call.args.iter().collect(),
                });
            }
            _ => return None,
        };
        let module = if matches!(self, Self::BinaryCopy(..)) {
            "binary"
        } else {
            "erlang"
        };
        let operands = std::iter::once(value.as_ref()).chain(last).collect();
        Some(BuiltinCall {
            module,
            function,
            operands,
        })
    }
}

impl Analyzer<'_> {
    /// Whether a failed built-in keeps its arguments: for the exit reason
    /// of an actor, or for a handler that reads the stack.
    pub(super) fn retains_arguments(&self) -> bool {
        self.target == Target::Actor || self.caught_stack_layout.is_some()
    }

    /// Keeps the type of the arguments that a stack or an exit reason shows.
    pub(super) fn retain_builtin_arguments(&mut self, kind: &ExprKind) {
        if !self.retains_arguments() {
            return;
        }
        // integer_to_list formats a binary first, and that part can fail.
        let kind = match kind {
            ExprKind::StringToCharlist(text) => &text.kind,
            kind => kind,
        };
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
