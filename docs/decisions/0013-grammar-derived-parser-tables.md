# Parser tables derived from Elixir's grammar

ExNative's parser may take its automaton from Elixir's grammar by mechanical
derivation (owner decision, 2026-12-07). This amends the "Reading source"
rule of [decision 0010](0010-independent-implementation.md) for the parser.

Decision 0010 has Elixir's parser source rebuilt from its intent, not
translated. That rule is about code: logic written by Elixir's authors and
carried into ExNative in another language. Elixir's grammar file,
`lib/elixir/src/elixir_parser.yrl`, holds two kinds of content:

1. **A specification that is not code.** The declarations (nonterminals,
   terminals, root symbol, expected conflicts), the operator precedence
   table and the productions are a context-free grammar in yecc's notation.
   They have no control flow and compute nothing.
2. **Code.** Each production's action, and the Erlang functions in the
   file's `Erlang code.` section, build Elixir's trees and raise its custom
   errors.

Code derived mechanically from a specification that is not code, into
another language, is not translation in the sense of decision 0010. The
same specification may drive a generator that writes a parser in Rust.

## Decisions

- **Derived:** ExNative's own LALR(1) table generator reads the
  declarations, precedence table and productions of the pinned grammar and
  produces the parser's automaton: its states, shift and reduce actions,
  gotos, the resolution of conflicts by precedence and associativity, and
  default reductions. It reproduces the table construction of yecc, the
  OTP tool that builds Elixir's parser, whose source and documentation
  serve as the specification of that construction.
- **Rebuilt:** the actions, the helper functions and the tokenizer remain
  code and are rebuilt from their intent in Rust, as decision 0010 says.
- **No dependency:** the generator is ExNative's own code. No parser
  generator crate is added.
- **Verified against the original:** a check compares the generated
  automaton, state by state, with yecc's report for the same grammar, and
  the parser built on it is compared with `Code.string_to_quoted/2` as
  before. Neither oracle ships.
- **License:** the derived tables are a derivative of Elixir's grammar,
  licensed under Apache 2.0. The generated file keeps the grammar's
  `SPDX-FileCopyrightText` lines and its `SPDX-License-Identifier`, states
  that it was generated from that file and from which Elixir version, and
  the repository carries the license text the file refers to. ExNative's
  own code stays under its MIT license.
- **Measured before adoption:** a trial runs the generated automaton
  beside the current parser, in tests only, and measures how many inputs
  it accepts and rejects as Elixir does and how many error positions it
  places. The parser adopts it only after the owner reviews those numbers.
