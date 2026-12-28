// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_errors.erl (file_error/4, module_error/4,
// function_error/4 and meta_location/2).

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
//! unsupported rather than guessed. A file Elixir rejects is rejected with
//! the errors Elixir reports for it: every error Elixir logs and expands
//! past (`function_error`, `module_error`) up to the end of the first
//! module that fails, then the one that stops the file (`file_error`).

#![deny(unsafe_code)]

pub mod at_macro;
pub mod attributes;
pub mod bitstrings;
mod booleans;
pub mod branches;
mod calendar;
pub mod calls;
pub mod captures;
pub mod clauses;
pub mod comprehensions;
pub mod cycles;
mod defaults;
pub mod definitions;
mod defstruct;
pub mod derived_inspect;
pub mod directives;
pub mod dispatch;
mod enforce_keys;
mod environment;
pub mod expand;
pub mod functions;
pub mod guards;
pub mod imports;
pub mod kernel;
pub mod kernel_macros;
mod kernel_source;
pub mod lexical;
pub mod library;
mod macro_expand;
pub mod macros;
pub mod maps;
pub mod meta;
pub mod modules_table;
pub mod project;
pub mod quote;
pub mod quoted;
pub mod reachable;
#[allow(unsafe_code)] // PCRE2 C API and bytecode export
mod regex;
mod require_file;
pub mod rewrite;
pub mod scope;
pub mod scripts;
pub mod settings;
pub mod sha256;
pub mod state;
pub mod structs;
pub mod structs_table;
pub mod undefined;
pub mod unused;
pub mod variables;
pub mod warnings;
pub mod with;

use exnative_syntax::term::{Integer, Term};

use crate::state::Env;

pub use definitions::{ExpandedModule, Expansion, Rejection, expand_file, expand_file_with};

/// An error as Elixir reports it: the line and column of the metadata its
/// call site passes, and its reason, Elixir's name for the error followed
/// by what it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    /// Width of the highlighted token in source columns, when known.
    pub width: Option<u32>,
    pub line: i64,
    pub column: Option<i64>,
    pub reason: String,
    /// Elixir's message for the error, as Elixir formats it, where the
    /// expander words it.
    pub message: Option<String>,
}

/// An error's reason and, where the expander words it, Elixir's message.
pub struct Reason {
    width: Option<u32>,
    reason: String,
    message: Option<String>,
}

impl From<&str> for Reason {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

impl From<String> for Reason {
    fn from(reason: String) -> Self {
        Self {
            width: None,
            reason,
            message: None,
        }
    }
}

/// A reason with Elixir's message, or without one when the message needs
/// what the expander cannot print yet (`quoted::to_string/1`).
pub(crate) fn worded(reason: impl Into<String>, message: impl Into<Option<String>>) -> Reason {
    Reason {
        width: None,
        reason: reason.into(),
        message: message.into(),
    }
}

impl Reason {
    pub(crate) fn at_identifier(mut self, identifier: &str) -> Self {
        self.width = u32::try_from(identifier.chars().count()).ok();
        self
    }
}

impl Diagnostic {
    /// `elixir_errors:meta_location/2`: the line of `meta`, 0 without one,
    /// and its column when it has one.
    pub fn at(meta: &Term, reason: impl Into<Reason>) -> Self {
        let column = match meta::get(meta, "column") {
            Some(Term::Integer(Integer::Small(column))) => Some(*column),
            _ => None,
        };
        let Reason {
            reason,
            message,
            width,
        } = reason.into();
        Self {
            line: meta::line(meta),
            width,
            column,
            reason,
            message,
        }
    }

    /// Elixir's name for the error, the reason's first word.
    pub fn name(&self) -> &str {
        self.reason.split(' ').next().unwrap_or_default()
    }
}

/// An exception aborts expansion without a compiler diagnostic. The
/// evaluator can also supply the message and position of a macro call.
#[derive(Clone, Debug, PartialEq)]
pub struct Exception {
    pub module: String,
    pub detail: Option<Box<Diagnostic>>,
}

/// Why the expansion of a form stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// Source this expander does not handle yet. Never a guess at the result.
    Unsupported(String),
    /// `elixir_errors:file_error/4`: an error that stops the file at once.
    Error(Diagnostic),
    /// An exception Elixir's expansion raises, which stops the file with
    /// no diagnostic of its own: a struct's `__struct__/1` raising for a
    /// missing or unknown key, or Elixir's own code failing to match. It
    /// names the exception's module.
    Raised(Exception),
}

/// The result of expanding a form.
pub type Expanded<T> = Result<T, Stop>;

pub(crate) fn unsupported<T>(what: impl Into<String>) -> Expanded<T> {
    Err(Stop::Unsupported(what.into()))
}

/// `elixir_errors:file_error/4`.
pub(crate) fn file_error<T>(meta: &Term, reason: impl Into<Reason>) -> Expanded<T> {
    Err(Stop::Error(Diagnostic::at(meta, reason)))
}

/// An exception Elixir raises while expanding, named by its module.
pub(crate) fn raise<T>(exception: &str) -> Expanded<T> {
    Err(Stop::Raised(Exception {
        module: exception.to_owned(),
        detail: None,
    }))
}
pub(crate) fn macro_error<T>(call: &Term, kind: &str, message: &str) -> Expanded<T> {
    let module = format!("Elixir.{kind}");
    let mut detail = Diagnostic::at(call, module.clone());
    detail.message = Some(format!("** ({kind}) {message}"));
    Err(Stop::Raised(Exception {
        module,
        detail: Some(Box::new(detail)),
    }))
}

/// `elixir_errors:function_error/4`: inside a function, an error logged
/// for the module to fail at its end, past which expansion goes on;
/// anywhere else, a `file_error`.
pub(crate) fn function_error(meta: &Term, e: &Env, reason: impl Into<Reason>) -> Expanded<()> {
    if e.function.is_some() {
        module_error(meta, e, reason)
    } else {
        file_error(meta, reason)
    }
}

/// `elixir_errors:module_error/4`: inside a module, an error logged for it
/// to fail at its end; anywhere else, a `file_error`.
pub(crate) fn module_error(meta: &Term, e: &Env, reason: impl Into<Reason>) -> Expanded<()> {
    if e.module.is_some() {
        e.errors.borrow_mut().push(Diagnostic::at(meta, reason));
        Ok(())
    } else {
        file_error(meta, reason)
    }
}
