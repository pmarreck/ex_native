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
- **Rebuilt:** the tokenizer remains code and is rebuilt from its intent in
  Rust, as decision 0010 says. The actions and the helper functions were to
  be rebuilt too; they were adapted instead (see Adapted code below).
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
  own code stays under its MIT license. Code adapted from the grammar's
  Erlang code or from yecc is licensed like the tables (see Adapted code).
- **Measured before adoption:** a trial runs the generated automaton
  beside the current parser, in tests only, and measures how many inputs
  it accepts and rejects as Elixir does and how many error positions it
  places. The parser adopts it only after the owner reviews those numbers.

## Adoption

The owner reviewed the trial's numbers and adopted the generated parser on
2026-12-07; it replaced the hand-written parser in 13aaaee. On 729,210 inputs in 17
sets (372,911 of them accepted by Elixir), in both option sets, it built
every tree Elixir builds and placed 355,822 of the 356,299 rejections at
Elixir's line and column, against 47.2% for the hand-written parser. The
other 477 were tokenizer errors both parsers share.

The `parserTables` check holds the decisions above:

- the generator's tables equal yecc's, state by state, for pinned Elixir's
  grammar and for `crates/exnative-lalr/grammars/coverage.yrl`, which uses
  what Elixir's grammar does not: nonassociative operators and a conflict
  resolved by shifting;
- the committed `crates/exnative-syntax/src/lalr/tables.rs` is byte for byte
  what the generator writes for the pinned grammar;
- `LICENSES/Apache-2.0.txt` is pinned Elixir's license text.

The generated tables file and the module of the grammar's actions stay
single files above the 500-line source limit, with the owner's approval:
one is generated, and the other is one exhaustive match over the grammar's
productions.

## Adapted code

The actions and helper functions came out as adaptations, not rebuilds.
`actions.rs` does what each production's Erlang action does, and
`build.rs`, `meta.rs`, `stab.rs` and `strings.rs` follow the functions of
the grammar's `Erlang code.` section one by one, 46 of them under the same
names. The generator's conflict resolution, `resolve` and `reduce_reduce`
in `crates/exnative-lalr/src/table.rs`, follows `find_action_conflicts2`
and `find_reduce_reduce` in OTP's `lib/parsetools/src/yecc.erl` clause by
clause. On 2026-12-07 the owner chose to mark this code as adapted rather
than rewrite it:

- The five modules are under Apache 2.0, like the tables. Each opens with
  the grammar's `SPDX-License-Identifier` and `SPDX-FileCopyrightText`
  lines and a line saying ExNative adapted it into Rust.
- The two generator functions sit in a snippet, between
  `SPDX-SnippetBegin` and `SPDX-SnippetEnd`, under Apache 2.0 with the
  copyright line of `yecc.erl`. The rest of the generator is ExNative's
  own code under MIT.
- The rest of the parser is ExNative's own code under MIT: the driver
  (`lalr.rs`), the term helpers (`terms.rs`), the token conversion
  (`elixir_tokens`) and the tokenizer. None of them defines a function
  named after one in the grammar's Erlang code, and the tokenizer shares
  only the generic names `error` and `tokenize` with `elixir_tokenizer.erl`.
- Neither Elixir nor OTP ships a NOTICE file, so the license text, the
  copyright lines and the statement of change are what Apache 2.0 asks of
  these files.

The `upstreamNotices` check holds this. `tests/notices/adapted.txt` lists
the adapted files. Each must open with its upstream file's notice lines, or
for a snippet, the snippet must, with its functions inside it. A function
in `crates/exnative-syntax/src` named like one in the grammar's Erlang code
must be in a file listed as adapted from the grammar. A function of either
parser crate named like a function of `yecc.erl`, or a doc comment citing
one, must be in code listed as adapted from `yecc.erl`; only names with an
underscore count, since `yecc.erl` also has generic names such as `line`
and `tokens`. A file not listed may not declare an SPDX license.

## The expander

ExNative's macro expander, `crates/exnative-expander`, was adapted from
Elixir's expansion modules from its first commit (66a0cc55), as the
grammar's actions were from the grammar: `elixir_expand.erl` and the
modules it calls, among them `elixir_clauses.erl`, `elixir_fn.erl`,
`elixir_bitstring.erl`, `elixir_map.erl`, `elixir_import.erl`,
`elixir_aliases.erl`, `elixir_dispatch.erl`, `elixir_rewrite.erl`,
`elixir_def.erl`, `elixir_module.erl` and `elixir_lexical.erl`, and OTP's
`erl_internal.erl`. Its trees, metadata and diagnostics must equal
Elixir's, so a rebuild from their intent would follow the same structure.
On 2026-12-14 the owner chose to record it as an extension of the adapted
code above rather than rewrite it:

- The expander's adapted files are under Apache 2.0, like the grammar's
  actions. Each opens with the notice lines of every upstream file it
  adapts and says that ExNative adapted it into Rust. Expansion code
  adapted later is marked and listed the same way as it lands. The
  crate's other files are ExNative's own code under MIT.
- Kernel's macros are not adapted. ExNative writes them itself from
  their documentation and the behavior pinned Elixir shows, as decision
  0010 says for the standard library, because what they expand to
  becomes part of the program. `Kernel.def/2` and `Kernel.defp/2`, which
  `definitions.rs` adapted from `kernel.ex` until then, were rewritten
  that way in `kernel_macros.rs`, with what `Kernel.defmodule/2` does
  there.
  The compile-time evaluator is written the same way, but for
  `crates/exnative-eval/src/quote.rs`, which runs the functions of
  `:elixir_quote` that quoted code calls as it runs. It is adapted from
  `elixir_quote.erl`, opens with its notices and is listed in
  `tests/notices/adapted.txt`. Told of the difference, the owner
  accepted it on 2026-12-14: "I need something that works first. Just
  let it be."
- The expander runs in the compiler, as the parser does. Decision 0010's
  rule that no original code reaches a native program or the compiler's
  output is unchanged.

The `upstreamNotices` check holds the expander's notices as it holds the
parser's: `tests/notices/adapted.txt` lists each adapted file once for
every upstream file it adapts.
