# ExNative's own standard library

Decision 0010 replaces library capture with ExNative's own standard
library, written in Elixir and compiled by the same pipeline as user code.
This note proposes how; it is a draft for the owner's review.

## Where it lives

A top-level `stdlib/` tree, one file per module (`stdlib/enum.ex`,
`stdlib/keyword.ex`, ...), shipped with the compiler. Our own Erlang-module
replacements (`lists`, `maps`, ...) are also written in Elixir there,
since the rule forbids only original code, not the Erlang module names.

## Naming while today's frontend remains

Today's frontend runs inside BEAM, where Elixir's own `Enum` is loaded and
used by the frontend itself. Compiling a module named `Enum` there would
replace it in that VM. So, until our own frontend replaces it, each
source module is written as `defmodule ExNative.Std.Enum` and the
frontend maps the module name back to `Enum` when it exports the
definitions. Programs see `Enum` everywhere it is observable: calls,
function captures, stack frames, `FunctionClauseError` and
`UndefinedFunctionError` text, and `inspect` of captured functions. Calls
between our own modules are written with their public names through an
alias, so the files read as ordinary Elixir. When our frontend lands, the
prefix and the mapping go away.

## Precedence and retirement

The frontend resolves a module to our implementation first, then to
adapters, and only then to library capture, which is the starting point
of the original-code measure. Once our module covers a captured module's
reachable functions, capture of that module is disabled for good, so a
function we have not written yet fails with a clear diagnostic instead of
silently falling back to original code. Rust fast paths stay as adapters
that take precedence over our Elixir source where measurements justify
them.

## Verification

Each module is verified three ways before its capture is disabled:

1. Elixir's own test suite for the module, extracted as `tests/upstream`
   already extracts several, compiled natively against our module.
2. Differential runs against pinned BEAM on the existing corpus and on
   generated inputs, as the Erlang translation oracle does for translated
   modules.
3. The original-code measure for the module reaching zero.

## Order

By reach: the modules the original-code measure shows the project
fixtures and the Phoenix probe reaching most, starting with `Keyword`,
`Enum`, `Map`, `List`, and `String`, then the Erlang modules they need.
Each module is one or a few commits.

## Open questions for the owner

1. Is `stdlib/` with the `ExNative.Std.` prefix acceptable for the interim?
2. Should a captured module stay available behind an explicit flag during
   the transition, or be removed as soon as ours covers the corpus, so a
   gap is a compile error?
