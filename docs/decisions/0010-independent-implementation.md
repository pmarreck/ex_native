# Independent implementation

ExNative ships no original Elixir or Erlang code, by the owner's decision
(2026-11-27). Nothing from Elixir's or OTP's source is compiled,
translated, copied, or injected into a native program or into the
compiler's own output. Today three paths bring original code in, and each
is replaced:

1. The frontend runs Elixir's compiler to parse and macro-expand
   programs, so code that standard macros inject, such as the
   `child_spec/1` that `use GenServer` adds, becomes part of the program.
2. Library capture compiles Elixir's standard library from its own
   definitions.
3. OTP modules, and Erlang dependencies, are translated through OTP's own
   compiler.

## Decisions

- **Our own standard library**, written as ExNative's own Elixir source
  and compiled by the same pipeline as user code, so it is specialized to
  each program's types and only reachable functions are compiled. Rust
  fast paths replace functions where measurements justify them. There is
  no Erlang layer underneath: our `Enum` does not call our `lists`.
- **Standard library first.** Until the new frontend exists, the current
  frontend compiles our standard library's Elixir source as a build tool,
  so differential tests can verify each replacement as it lands. Each captured
  or translated module is disabled once ours replaces it. Binaries are
  not free of original code until the new frontend lands, because the
  current frontend still expands Elixir's own macros: `defstruct`,
  `defexception`, and `use GenServer` inject functions written by
  Elixir's authors into user and library modules.
- **Our own frontend**, written in Rust: tokenizer, parser, a macro
  expander with our own `Kernel`, and a compile-time evaluator for the
  macros of user code and dependencies, which run arbitrary Elixir at
  build time.
- **Our own Erlang frontend** compiles third-party Erlang dependencies,
  such as cowboy, ranch, and telemetry, from their source. They are part
  of the application, not of OTP.
- **OTP semantics before Phoenix** (owner direction, 2026-11-30). Qualify
  process messaging, links, monitors, GenServer callbacks, supervision, and
  application startup against pinned BEAM within the supported scope. Retain
  the documented cooperative scheduling and native fault boundaries in the
  [specification](../ExNative-SPEC.md). Address any additional runtime
  guarantees explicitly as their compatibility requirements become clear.
- **Compile-time execution.** As in Elixir, building an application runs
  its dependencies' macro code with the builder's privileges. The
  compiler notes on stderr which macros it executes.
- **Verification.** Elixir's and OTP's test suites verify behavior within
  the supported scope, and tests may run pinned BEAM and Elixir's compiler
  as differential oracles, as they compare output with `mix run` today and
  will check our parser against `Code.string_to_quoted/2`. None of it
  ships. A test from those suites is excluded only after discussing it
  with the owner, unless it is clearly out of scope, and every exclusion
  is logged for review in [decided-out-of-scope.md](../decided-out-of-scope.md).
- **Reading source.** Elixir's and OTP's source may be read for
  optimization ideas. Behavior is taken from documentation and test
  suites. For ExNative's own parser (owner direction, 2026-12-06), Elixir's
  tokenizer and parser source may also serve as a specification: establish
  what each piece is trying to do, then rebuild that intent in Rust rather
  than translating its logic. The fixtures and expected results of Elixir's
  parser tests are a specification too. The parser's automaton may be
  derived mechanically from the productions and precedence table of
  Elixir's grammar, which are a specification and not code
  ([decision 0013](0013-grammar-derived-parser-tables.md)). The parser's
  grammar actions came out as adaptations of the grammar's Erlang code and
  carry Elixir's license notices (decision 0013, Adapted code). The macro
  expander came out the same way, adapted from Elixir's expansion
  modules, and the owner chose on 2026-12-14 to record it as an extension
  of that adapted code rather than rewrite it (decision 0013, The
  expander). Kernel's macros and the compile-time evaluator are not
  adapted: they are rebuilt from documentation and the behavior pinned
  Elixir shows. One exception: the evaluator's `quote.rs`, which runs
  the `:elixir_quote` functions quoted code calls, is adapted from
  `elixir_quote.erl` with Elixir's notices, which the owner accepted on
  2026-12-14 so that quoted code runs first (decision 0013, The
  expander). A rebuild need not be clean-room, written by someone who
  never saw the original, since Elixir's and OTP's code is under Apache
  2.0; code under the GPL would need one (owner, 2026-12-14).
- **Dead code stays out.** Reachability decides what is compiled, as now,
  so a program carries only the library code it can call.
- **Shared libraries were considered and rejected.** A prebuilt
  `elixir_stdlib.so` could not be specialized to each program's types and
  would ship every function, giving up both the speed and the dead-code
  removal; Rust also has no stable ABI. Build time, the real cost of
  rebuilding the library per program, is better addressed by a cached,
  precompiled static library of the runtime's non-generic parts, which
  link-time optimization still trims.

## Measure

A counter reports how much of native output comes from original code,
for the test corpus and the Phoenix probe: functions compiled from
captured or translated modules, and functions and expressions that
standard macros inject into other modules, identified by their quote
context or generated-definition metadata. Counting only library modules
could read zero while macro-injected code remains. It is driven to zero,
and then a check keeps it there.
