//! ExNative's own Elixir macro expander (docs/plan_context/native-expander.md,
//! stage 2).
//!
//! It expands the quoted expressions ExNative's parser returns into what
//! Elixir's expansion leaves: for every module a file defines, the
//! `{:elixir_v1, info, specs}` payload of the debug info Elixir writes, whose
//! `definitions` hold each function's clauses as Elixir expanded them. The
//! expanderComparison check compares every payload with the one pinned
//! Elixir recorded for the same source (tests/expander/oracle.exs).
//!
//! It covers the special forms and definitions so far, and source it does
//! not handle yet, such as a call to one of Kernel's macros, is reported as
//! unsupported rather than guessed. A module Elixir would reject is not
//! always rejected yet: the comparison starts from programs Elixir compiles.

pub mod bitstrings;
pub mod branches;
pub mod captures;
pub mod clauses;
pub mod comprehensions;
pub mod definitions;
pub mod dispatch;
pub mod expand;
pub mod kernel;
pub mod maps;
pub mod meta;
pub mod reachable;
pub mod rewrite;
pub mod state;
pub mod structs;
pub mod structs_table;

pub use definitions::{ExpandedModule, expand_file};

/// Why the expansion of a form stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// Source this expander does not handle yet. Never a guess at the result.
    Unsupported(String),
    /// Source Elixir rejects at compile time, with the reason as Elixir
    /// names it; the message is not always Elixir's yet.
    Error(String),
}

/// The result of expanding a form.
pub type Expanded<T> = Result<T, Stop>;

pub(crate) fn unsupported<T>(what: impl Into<String>) -> Expanded<T> {
    Err(Stop::Unsupported(what.into()))
}

pub(crate) fn error<T>(reason: impl Into<String>) -> Expanded<T> {
    Err(Stop::Error(reason.into()))
}
