# ExNative's own standard library

Decision 0010 replaces library capture with ExNative's own standard
library, written in Elixir and compiled by the same pipeline as user code.
This note proposes how; it is approved by the owner with the decisions below.

## Where it lives

`frontend/stdlib/`, one file per module (`frontend/stdlib/keyword.ex`,
...), shipped with the frontend that compiles it. Our own Erlang-module
replacements (`lists`, `maps`, ...) are also written in Elixir there, as
`ExNative.Std.Erlang.Lists` for `lists`, since the rule forbids only
original code, not the Erlang module names. The Erlang definitions of
built-in functions in `frontend/bif/` are ours too and are loaded by the
same module, `frontend/stdlib.exs`.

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
fixtures and the Phoenix probe reaching most. The first measure (r421,
31 programs) reached 89 library functions: Erlang's `lists` (54) and
Elixir's `Keyword` (22) lead, then `Integer` (6), `Config` (3), and
`timer` (2), plus 6 definitions that `Kernel` injected. So `lists` and
`Keyword` come first, then `Enum`, `Map`, `List`, and `String` as the
Phoenix probe's measure shows them. Each module is one or a few commits.

## Decisions (owner, 2026-11-27)

1. The interim `ExNative.Std.` prefix, mapped back to the public names on
   export, is accepted. When ExNative's own frontend replaces Elixir's
   compiler, the modules are renamed to their public names
   (`defmodule Enum`) and the frontend's name mapping is deleted.
2. A captured module is removed as soon as ours covers the corpus's use of
   it, with no flag to bring it back, so a function we have not written is
   a compile error rather than a silent fallback to original code.
3. Malformed input outside a function's documented contract raises where
   Elixir raises, with the same exception module, so `rescue` clauses
   behave as on BEAM. Messages that Elixir documents or its test suite
   checks match exactly. Other crash messages, such as a
   FunctionClauseError naming one of Elixir's private helpers, may name
   ours instead; each such difference is listed in the module's notes.
4. Each replacement covers the module's entire public API, checked
   mechanically against Elixir's exported functions, before the captured
   module is removed.
5. The examples in a module's documentation count as test-suite material
   when Elixir's test file runs them with `doctest`, as `keyword_test.exs`
   does with `doctest Keyword`. They are extracted as tests and never
   compiled into programs.

## How the frontend uses it

`frontend/stdlib.exs` compiles each file once per frontend run and
rewrites the resulting BEAM, so that every atom naming one of our modules
names the public module instead: the atom table, the literal table, and
the debug information, documentation, type-check, attribute and compile
information chunks. The rewritten binary is only read, never loaded. A
Mix project's loader takes our module ahead of the installed one and never
captures a module we provide; a single file gets every module of ours that
it calls, and those modules get the `frontend/bif` shims they call.
Reachability keeps only the functions a program uses. Native adapters,
which are ExNative's own Rust, still serve the calls they cover, such as
`Keyword.get/2,3`. Shim definitions inside a captured Erlang module carry
no `library:` provenance, since they are ours. Our modules write default
arguments out as separate definitions: otherwise Elixir's compiler generates
the shorter arities, and the measure counts them as injected code.

## Status

### Keyword (all 50 functions)

- `tests/stdlib/differential.exs`: the API matches Elixir's `Keyword`
  exactly, and 757,760 deterministic calls on BEAM, over generated keyword
  lists with repeated keys, malformed lists, non-atom keys and random
  `validate` specs, return equal values or raise the same exception with
  the same message, apart from the `FunctionClauseError` messages below.
  A control mutation must be detected.
- Elixir's `keyword_test.exs`, extracted by `tests/upstream/extract.exs`
  with `doctest Keyword`, runs natively against our module: 13 of its 16
  tests and 76 of its 86 doctests. The others wait on native features
  (PLAN): `Enum` in single-file programs (7 doctests that call
  `Enum.sort/1` or `Keyword.new/2` with a range), arithmetic on a closure
  argument that may be `nil` (one test, one doctest), ordered comparison
  of tuples (two `equal?/2` doctests), and list subtraction with
  `Module.__info__/1` (one test). "supports optional comma" calls
  `Code.eval_string/1` and is out of scope (docs/decided-out-of-scope.md).
- The captured `Keyword` is no longer loaded.

`validate/2` reproduces how Elixir's chooses spec entries: a key uses an
entry from the front list, moving skipped entries to a back list, then
from the back list, which decides both duplicates and the order of
defaults. The generated specs check this.

Message differences (decision 3): on a malformed list, these functions
raise `FunctionClauseError` naming our private helper rather than
Elixir's. All other messages are identical.

| Function | Ours names | Elixir names |
| --- | --- | --- |
| `delete_first` | `Keyword.without_first/2` | `Keyword.delete_first_key/2` |
| `delete` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `drop` | `Keyword.select/3` | `anonymous fn/1 in Keyword.drop/2` |
| `equal?` | `Keyword.halve/3` | `:lists.sort/1` |
| `filter` | `Keyword.keep/3` | `Keyword.do_filter/2` |
| `get_and_update` | `Keyword.take_first/3` | `Keyword.get_and_update/4` |
| `get_and_update!` | `Keyword.take_first/3` | `Keyword.get_and_update!/4` |
| `get_values` | `Keyword.values_of/2` | `Keyword.get_values/3` |
| `intersect` | `Keyword.intersect_walk/3` | `Keyword.intersect/3` |
| `keys` | `Keyword.keys_of/1` | `Keyword."-keys/1-lists^map/1-0-"/2` |
| `map` | `Keyword.map_values/2` | `anonymous fn/1 in Keyword.map/2` |
| `merge` | `Keyword.merge_kept/4` | `Keyword."-merge/2-lists^filter/1-0-"/2` |
| `new` | `Keyword.put_last/3` | `Keyword.put_new/3` |
| `pop_first` | `Keyword.keytake/3` | `:lists.keytake/4` |
| `pop` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `pop!` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `pop_lazy` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `pop_values` | `Keyword.values_of/2` | `Keyword.pop_values/4` |
| `put` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `reject` | `Keyword.keep/3` | `Keyword.do_reject/2` |
| `replace` | `Keyword.rewrite_first/4` | `Keyword.do_replace/3` |
| `replace!` | `Keyword.rewrite_first/4` | `Keyword.replace!/4` |
| `replace_lazy` | `Keyword.rewrite_first/4` | `Keyword.do_replace_lazy/3` |
| `split` | `Keyword.split_keys/4` | `anonymous fn/2 in Keyword.split/2` |
| `split_with` | `Keyword.split_by/4` | `Keyword."-split_with/2-lists^foldr/2-1-"/3` |
| `take` | `Keyword.select/3` | `anonymous fn/1 in Keyword.take/2` |
| `update!` | `Keyword.rewrite_first/4` | `Keyword.update!/4` |
| `update` | `Keyword.rewrite_first/4` | `Keyword.update_guarded/4` |
| `validate` | `Keyword.validate_keys/5` | `Keyword.validate/5` |
| `validate!` | `Keyword.validate_keys/5` | `Keyword.validate/5` |
| `values` | `Keyword.all_values/1` | `anonymous fn/1 in Keyword.values/1` |

