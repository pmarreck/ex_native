# ExNative's own frontend

[Decision 0010](../decisions/0010-independent-implementation.md) calls for a
frontend written in Rust: tokenizer, parser, a macro expander with our own
`Kernel`, and a compile-time evaluator for the macros of user code and
dependencies. The owner direction of 2026-12-06 makes it the main line of
work, with correctness before Phoenix: no framework qualification is
attempted until the language and OTP behavior below it are verified.

## Why it matters beyond independence

The current frontend runs Elixir's compiler and receives definitions after
Elixir has expanded them. By then an alias such as `Logger.Formatter` has
become a plain atom, so the analysis no longer knows that the source wrote it
as a module name. Our parser keeps that information, and later stages can use
it.

## Steps

1. **Parser oracle harness (tests only).** For each corpus file, record what
   `Code.string_to_quoted/2` returns, with columns and token metadata, in a
   canonical serialized form. The corpus is Elixir's own library sources at the
   pinned version, our standard library, the test fixtures, and the pinned
   packages already among the build inputs, such as Phoenix and Plug. A Nix
   check compares our parser's output with the recording and reports each
   mismatch by file, line, and first differing node. Pinned Elixir runs only
   in tests and never ships.
2. **Tokenizer and parser.** Reproduce those trees exactly in both option
   sets: plain (line numbers only) and detailed (columns and token metadata
   such as `closing`, `do`, `end` and `end_of_expression`), which the current
   frontend uses and macros can observe. Behavior comes from Elixir's syntax
   documentation, its test suites, and the oracle. Under the owner direction
   of 2026-12-06 recorded in decision 0010, Elixir's tokenizer and parser
   source may serve as a specification of intent, rebuilt rather than
   translated, and the snippets and expected trees of Elixir's parser tests
   (`kernel/parser_test.exs`, `kernel/string_tokenizer_test.exs`, the Erlang
   `tokenizer_test.erl`, and the `string_to_quoted` tests in `code_test.exs`) are a specification and a
   second, snippet-level corpus for the oracle.
   Mutated copies of the corpus (`tests/parser/mutate.exs`, deleting,
   repeating or swapping lines and characters) carry the comparison beyond
   code as written, and each rule they reveal keeps a small file in
   `tests/parser/cases`, which the oracle records like any corpus file.
   Every input of two and three tokens from a core vocabulary of 57
   tokens (`tests/parser/enumerate.exs`) is compared too, with 200,000
   sequences of each length from four to six drawn from a fixed seed, and
   every input of two and three tokens from a full vocabulary that a check
   verifies reaches every terminal of the grammar and every operator and
   reserved word of the tokenizer, with every pair of operators and every
   operator and reserved word as a name; each run is one bundle file of
   inputs rather than a file per input. An input both reject is placed
   when the parser's syntax error sits at Elixir's line and column: the
   placed corpus files are listed in `tests/parser/placed-SET.txt` and
   must stay placed, and each enumeration run must place at least as many
   inputs as `tests/parser/enumeration-placed.txt` records. A placed input
   is also worded when the parser's error is Elixir's whole term, its
   metadata, message and token: every rejected corpus file is, and the
   files in `tests/parser/worded-SET.txt` must stay worded, and so is
   every rejected enumerated and derived input, each run held to the count
   `tests/parser/enumeration-worded.txt` records. Trees are
   compared only for input Elixir
   accepts: most of the corpus (2,572 of its 2,800 files) and of the
   mutated files, but only 9% of the enumerated inputs (751,704 of
   8,338,292); the rest test rejection. So the same check also runs three
   sets of 100,000 inputs drawn from Elixir's grammar
   (`tests/parser/derive.exs`, seeds 1 to 3, the grammar read as a
   specification), of which Elixir accepts 219,084. Each run prints how
   many inputs Elixir accepts and must keep at least as many as
   `tests/parser/enumeration-accepted.txt` records, so that inputs
   drifting toward invalid code cannot weaken the comparison unnoticed.
   Since 2026-12-07 the parser runs on LALR(1) tables generated from
   Elixir's grammar ([decision 0013](../decisions/0013-grammar-derived-parser-tables.md)),
   with the grammar's actions adapted to Rust behind one exhaustive match
   (under Elixir's Apache 2.0 license, like the tables),
   so it stops where Elixir's automaton stops. The tokenizer reports
   what Elixir's rejects at Elixir's position: unterminated strings,
   heredocs and sigils at their opening delimiter, invalid escapes once
   the string is read, forbidden characters in text at the character,
   and characters that start no token where they stand. An identifier
   that mixes scripts is placed at its last character when Elixir can
   suggest a simpler spelling (its NFKC, or its confusable skeleton under
   UTS #39) and at its start otherwise, which a check confirms against
   Elixir for every character that may continue an identifier (101,145
   inputs). The parser places all 228 corpus files both reject and every
   one of the 7,667,504 enumerated and derived inputs both reject in each
   option set, with none elsewhere and none unsupported. Unsupported is to
   mean only a construct recognized but not yet built (owner direction of
   2026-12-07). Elixir's whole error, `{meta, message, token}`, is now
   compared too, and reproduced for yecc's "syntax error before:" errors
   ([Elixir's syntax error messages](parser-messages.md)).
3. **Alias fact table.** See below.
4. **Expansion.** The macro expander, our own `Kernel`, and the compile-time
   evaluator follow as a separate milestone. Until they land, Elixir still
   expands programs.

## Alias fact table

Every alias names one atom across the whole program, and the program is
closed, so each alias atom can carry one record of facts gathered from every
file:

- where `defmodule` (or `defprotocol` and `defimpl`) defines it;
- where it is used as a module: a remote call target, a struct, a behaviour,
  or the target of `use`, `import`, `require`, or `alias`;
- where it is used as a name: a `name:` option, a `{:via, ...}` or
  `{:global, ...}` tuple, a Registry key, or a child specification `id:`;
- where it appears in `config.exs` or `runtime.exs`, with its key path.

Record facts for the expanded atom: resolve lexical `alias` directives,
`as:`, multi-alias forms, and `__MODULE__` first. Key each fact by source
span. Before our expander exists, the facts join with the current frontend's
expanded nodes by span, which the exchange already carries for every node.

Facts classify atoms and explain diagnostics. They do not by themselves fail a
build. Alias syntax does not prove a module: Phoenix configuration routinely
writes registered names in alias syntax, such as `pubsub_server:
MyApp.PubSub`, and a configuration value can be an alias used only in
comparisons. A build error such as EXN-CONFIG-MODULE needs proof that the value
reaches a use as a module, which the value flow of
[singleton atom types](singleton-atoms.md) provides. A heuristic alone produces
a warning that names the source line.

Provenance stays beside the types, not in them. Two identical atoms must have
equal types so that joins and interning stay simple. The fact table answers
where an atom was written; the type answers which atoms a value can be.

A prototype of the join (December 6, with the parser that landed in 52e3ec5) ran the current frontend on 60 of
our test programs and matched the module of each call and struct node in the
exchange with the parser's fact at the same site: the exchange records a
remote call at the position of its call, as the compiler's tracer does, and
the facts record that site. Of the 951 facts that met a node, 902 named the
same module. The other 49 are rewrites of what was written: 45 of Elixir's
inline rewrites (`Integer.to_string/1` becomes `:erlang.integer_to_binary/1`,
`Map.get/2` becomes `:maps.get/2`; `elixir_rewrite.erl` lists them in a
form a check can read) and 4 of the frontend's lowering of `Enum` calls on
literal ranges to `Range`. Twenty facts met no node (calls inlined or folded
away), and most nodes had no fact: operators, imported calls and the bodies of
macros. The exchange writes call modules without `Elixir.` and struct
modules with it.
