//! ExNative's own Elixir parser (docs/plan_context/native-frontend.md).
//!
//! It returns the quoted expressions `Code.string_to_quoted/2` returns, as
//! terms, so that macros see the same data. Every result is checked against
//! pinned Elixir's parser over a corpus; input the parser does not handle yet
//! is reported as unsupported rather than guessed.

pub mod aliases;
pub mod diff;
pub mod elixir_tokens;
pub mod erlang;
pub mod errors;
pub mod etf;
mod lalr;
mod lexer;
pub mod parse;
pub mod quoted_atoms;
pub mod term;
pub mod warnings;

pub use lalr::erl_print::print as erl_text;
pub use lexer::nfc::{nfc, nfkc};
pub use lexer::suggestion::skeleton;
