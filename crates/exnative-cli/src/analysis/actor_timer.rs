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

#[cfg(test)]
mod tests {
    include!("../runtime/timer_range.rs");
    #[test]
    fn timer_boundary_depends_on_elapsed_ticks() {
        use std::time::Duration;
        let span = 9_223_372_035_000;
        assert!(exn_relative_timer_fits(span, Duration::ZERO));
        assert!(!exn_relative_timer_fits(span, Duration::from_nanos(1)));
        assert!(exn_relative_timer_fits(span - 1, Duration::from_millis(1)));
        assert!(!exn_relative_timer_fits(
            span - 1,
            Duration::from_nanos(1_000_001)
        ));
        assert!(exn_relative_timer_fits(0, Duration::from_millis(span)));
        assert!(!exn_relative_timer_fits(u64::MAX, Duration::MAX));
    }
}
