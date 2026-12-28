//! The frames of Elixir's library in the stack of an error that native code
//! raises for a library function, as in the pinned version of Elixir.
use crate::analysis::{EmptyEnumeration, ExprKind, ListEnd, ListOperation, RegexCall, TrimOp};
use std::fmt::Write as _;

struct LibraryFrame {
    module: &'static str,
    function: &'static str,
    arity: u8,
    file: &'static str,
    line: u16,
}

const fn frame(
    module: &'static str,
    function: &'static str,
    arity: u8,
    file: &'static str,
    line: u16,
) -> LibraryFrame {
    LibraryFrame {
        module,
        function,
        arity,
        file,
        line,
    }
}

const fn regex(function: &'static str, arity: u8, line: u16) -> LibraryFrame {
    frame("Elixir.Regex", function, arity, "lib/regex.ex", line)
}

const fn string(function: &'static str, arity: u8, line: u16) -> LibraryFrame {
    frame("Elixir.String", function, arity, "lib/string.ex", line)
}

const fn empty(clause: EmptyEnumeration) -> LibraryFrame {
    use EmptyEnumeration::*;
    let (function, arity, line) = match clause {
        Max => ("-max/1-fun-0-", 0, 1926),
        MaxSorter => ("-max/2-fun-0-", 0, 1926),
        Min => ("-min/1-fun-0-", 0, 2111),
        MinSorter => ("-min/2-fun-0-", 0, 2111),
        MaxBy => ("-max_by/2-fun-0-", 0, 1996),
        MaxBySorter => ("-max_by/3-fun-0-", 0, 1996),
        MinBy => ("-min_by/2-fun-0-", 0, 2181),
        MinBySorter => ("-min_by/3-fun-0-", 0, 2181),
        MinMax => ("-min_max/1-fun-0-", 0, 2238),
        MinMaxSorter => ("-min_max/2-fun-0-", 0, 2262),
        MinMaxBy => ("-min_max_by/2-fun-0-", 0, 2359),
        MinMaxBySorter => ("-min_max_by/3-fun-0-", 0, 2359),
        RandomList => ("random", 1, 2485),
        RandomRange => ("random", 1, 2492),
        Random => ("random", 1, 2522),
        ReduceList => ("reduce", 2, 2565),
        Reduce => ("reduce", 2, 2575),
    };
    frame("Elixir.Enum", function, arity, "lib/enum.ex", line)
}

const SAFE_RUN: LibraryFrame = regex("safe_run", 3, 626);
const RUN: LibraryFrame = regex("run", 3, 389);

fn frames(kind: &ExprKind) -> Option<Vec<LibraryFrame>> {
    Some(match kind {
        ExprKind::ListSequence {
            operation: ListOperation::Max,
            ..
        } => vec![empty(EmptyEnumeration::Max)],
        ExprKind::ListSequence {
            operation: ListOperation::Min,
            ..
        } => vec![empty(EmptyEnumeration::Min)],
        ExprKind::EmptyEnumeration(clause) => vec![empty(*clause)],
        ExprKind::ListEndpoint { end, .. } => vec![match end {
            ListEnd::First => frame("Elixir.List", "first!", 1, "lib/list.ex", 325),
            ListEnd::Last => frame("Elixir.List", "last!", 1, "lib/list.ex", 381),
        }],
        ExprKind::TrimPattern(operation, ..) => match operation {
            TrimOp::Both => vec![string("replace_leading", 3, 1137), string("trim", 2, 1433)],
            TrimOp::Leading => vec![string("replace_leading", 3, 1137)],
            TrimOp::Trailing => vec![string("replace_trailing", 3, 1196)],
        },
        ExprKind::IntegerPrefix { .. } => {
            vec![frame("Elixir.Integer", "parse", 2, "lib/integer.ex", 355)]
        }
        ExprKind::RangeNew { .. } => vec![frame("Elixir.Range", "new", 3, "lib/range.ex", 227)],
        ExprKind::RegexCompile { .. } => vec![regex("compile!", 2, 258)],
        ExprKind::Regex { call, .. } => match call {
            RegexCall::JitMatch | RegexCall::JitRun => return None,
            RegexCall::RegexFirst | RegexCall::StringFirst | RegexCall::Operator => {
                vec![SAFE_RUN, regex("match?", 2, 341)]
            }
            RegexCall::Run | RegexCall::RunOptions => vec![SAFE_RUN, RUN],
            RegexCall::Scan | RegexCall::ScanOptions => vec![SAFE_RUN, regex("scan", 3, 616)],
            RegexCall::Named | RegexCall::NamedOptions => {
                vec![SAFE_RUN, RUN, regex("named_captures", 3, 429)]
            }
        },
        ExprKind::RegexSplit { .. } => vec![SAFE_RUN, regex("split", 3, 741)],
        ExprKind::RegexReplace { .. } => vec![SAFE_RUN, regex("replace", 4, 866)],
        _ => return None,
    })
}

/// The frames as a static slice in the generated code.
pub(super) fn slice(kind: &ExprKind) -> Option<String> {
    let mut text = "&[".to_owned();
    for LibraryFrame {
        module,
        function,
        arity,
        file,
        line,
    } in frames(kind)?
    {
        write!(
            text,
            "SourceFrame {{ module: {module:?}, function: {function:?}, arity: {arity}, file: {file:?}, line: {line}, column: 0 }}, "
        )
        .unwrap();
    }
    text.push(']');
    Some(text)
}
