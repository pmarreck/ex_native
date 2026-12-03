use super::{Type, TypedExpr};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TimerOperation {
    Create { wrapped: bool, options: bool },
    Query { cancel: bool, options: bool },
}

impl TimerOperation {
    pub(super) fn resolve(function: &str, arity: usize) -> Option<Self> {
        match (function, arity) {
            (function @ ("start_timer" | "send_after"), 3 | 4) => Some(Self::Create {
                wrapped: function == "start_timer",
                options: arity == 4,
            }),
            (function @ ("read_timer" | "cancel_timer"), 1 | 2) => Some(Self::Query {
                cancel: function == "cancel_timer",
                options: arity == 2,
            }),
            _ => None,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Create {
                wrapped: false,
                options: false,
            } => "erlang.send_after/3",
            Self::Create {
                wrapped: false,
                options: true,
            } => "erlang.send_after/4",
            Self::Create {
                wrapped: true,
                options: false,
            } => "erlang.start_timer/3",
            Self::Create {
                wrapped: true,
                options: true,
            } => "erlang.start_timer/4",
            Self::Query {
                cancel: false,
                options: false,
            } => "erlang.read_timer/1",
            Self::Query {
                cancel: false,
                options: true,
            } => "erlang.read_timer/2",
            Self::Query {
                cancel: true,
                options: false,
            } => "erlang.cancel_timer/1",
            Self::Query {
                cancel: true,
                options: true,
            } => "erlang.cancel_timer/2",
        }
    }
}

pub struct TimerCall {
    pub operation: TimerOperation,
    pub args: Vec<TypedExpr>,
    pub result: Type,
    pub message: Option<Type>,
}
