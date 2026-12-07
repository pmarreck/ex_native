//! ExNative's LALR(1) table generator. It reads a grammar in yecc's
//! notation, the specification of Elixir's parser, and builds the automaton
//! yecc builds from it: states, lookaheads, conflicts resolved by
//! precedence as yecc resolves them, and yecc's default reductions. A test
//! compares the result, state by state, with the parser yecc generates.

pub mod driver;
pub mod dump;
pub mod emit;
pub mod lalr;
pub mod table;
pub mod yrl;
