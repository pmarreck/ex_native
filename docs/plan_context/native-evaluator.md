# ExNative's own compile-time evaluator

Stage 3 of [our own macro expander](native-expander.md): an interpreter
over expanded code, inside the compiler, that runs what Elixir runs while
it compiles. The owner chose an interpreter over compiling macros
natively, and the evaluator before `Kernel`, on 2026-12-13; `Kernel`'s
macros are then ExNative's own Elixir source that the evaluator runs.
Like `Kernel`'s macros, the evaluator is written independently
([decision 0013](../decisions/0013-grammar-derived-parser-tables.md#the-expander)):
it adapts neither OTP's `erl_eval` nor Elixir's evaluation, and follows
their documented behavior and what the oracle below records. Drafted
2026-12-14.

## What it runs

- The bodies of macros, user code's and dependencies' as well as
  `Kernel`'s, which receive quoted code and return quoted code.
- Module bodies: attribute values, code at a module's top level and the
  calls it makes to `Module` on the module being defined.
- What those call at compile time: Erlang's built-in functions, and the
  standard library functions macros use (`Enum`, `Keyword`, `Macro`,
  `String`, `Map`, `List`), from ExNative's own standard library, never
  from Elixir's.

It runs expanded code: what Elixir's expansion leaves and ExNative's
expander produces (native-expander.md, "The target"), with variables
numbered by their version, `Kernel`'s inlined functions already calls to
`:erlang`, and `case`, `cond`, `fn`, `try`, `receive`, `for` and `with`
kept as special forms.

## Shape

- A crate of its own, `crates/exnative-eval`, ExNative's own code under
  MIT but for `quote.rs`, `:elixir_quote`'s functions adapted with
  Elixir's notices (accepted by the owner on 2026-12-14 as an exception
  to the evaluator's independence; decision 0013), a workspace of its
  own like the expander's. It depends only on
  `crates/exnative-syntax` for terms: it takes expanded code as data, so
  the expander can call it for macros without a cycle.
- Values are terms (`exnative_syntax::term::Term`'s kinds) and closures:
  an anonymous function's clauses with the bindings it captured, or a
  captured named function. A value with no closure in it converts to a
  term, as quoted code and recorded results are.
- Bindings are keyed by a variable's name and version, as expansion
  numbers them; a closure keeps the bindings it saw.
- Semantics follow Erlang where Elixir compiles to it: term order and
  the two equalities, integer and float arithmetic, guards whose errors
  mean false, `andalso` and `orelse` (whose non-boolean left side raises
  `{badarg, value}`; Kernel's `and` and `or` outside guards expand to a
  `case` that raises `{badbool, and, value}` itself), and
  Erlang's error reasons (`badmatch`, `case_clause`, `function_clause`,
  `badarith`, `badarg`, `badarity`, `badfun`), turned into Elixir's
  exceptions where Elixir would rescue them. Integers are of any size,
  and compare with floats exactly, as Erlang compares them.
- `rescue` binds the exception Elixir normalizes an error to, with the
  fields Elixir fills from the top of the stacktrace: the module,
  function and arity of a `function_clause` or `undef`, the map of a
  failed `:erlang.map_get`, and the message describing which arguments
  of a built-in function are wrong. So an error carries where it came
  from, and an exception the evaluator cannot build as Elixir does (one
  whose message inspects a term, or a `function_clause` of an anonymous
  function, whose name Elixir's compiler makes up) stops it.
- A remote call reaches only a module's public functions; a private one
  raises `undef`, as a capture of it by the module's name does.
- A `for` generator takes a map's pairs in the order Erlang keeps its
  keys, which is term order only for a map of at most 32 keys none of
  which holds an atom or a float: Erlang orders atoms by when they were
  made and every integer before every float, and a larger map by hash.
  Range generators advance an arbitrary-precision integer by the
  given step. A generator over another struct, a function or a map
  whose order is unknown stops the evaluator.
- Bitstrings are exact sequences of bits, a binary one whose length is
  a whole number of bytes. A little-endian integer of any size lays out
  its least significant byte first and the bits above its last whole
  byte last, as Erlang lays them out. A 16-bit float is IEEE 754's
  binary16, built from the nearest one, ties to an even last bit; a
  16-bit or 32-bit float past the largest one is built as infinity, as
  Erlang builds it, and infinity and NaN match no float segment.
- `:erlang.bsl/2` and `bsr/2` shift arithmetically, and `Kernel.**/2`
  raises an integer to an exponent that is not negative exactly; other
  powers go to `:math.pow/2`, the C library's, which stops the
  evaluator, as do shifts and powers past 2^20 bits.
- What it does not run yet stops it with a reason, as the expander's
  `unsupported` does, rather than with a guess.
- The code around it answers the calls it does not run itself through a
  host (`Host`): the expander's answers `Module`'s functions on the
  module whose body runs. `evaluate` runs expanded code as code of a
  module outside its functions.

## The oracle and its check

`tests/evaluator/cases/*.ex` each define modules with a `run/0`. The
oracle, `tests/evaluator/oracle.exs`, compiles each case with pinned
Elixir and records, for each module with `run/0`, `{:ok, value}` or
`{:raised, class, reason}` as `catch` gives them, in deterministic
external term format: Erlang's raw reason for what Erlang raises, and
the exception struct, module and fields, for what `raise` raises, never
a message, whose wording needs `Inspect` (a later stage). A result that
holds a function, a pid, a port or a reference fails the recording,
which records twice and must be the same both times. The
`evaluatorComparison` check parses, expands and loads each case with
ExNative's parser, expander and evaluator and runs each `run/0`, and
fails when a result differs, a case does not parse or expand as Elixir
compiled it, or the modules evaluated as Elixir does are not exactly
those `tests/evaluator/evaluated.txt` lists. A module the expander or
the evaluator does not handle yet counts as unsupported, with the
reason; a case may use `Kernel`'s macros, which the expander stops on
until `Kernel` lands, and its modules wait until then.

## Steps

1. **The core.** Literals, tuples, lists and maps with updates,
   variables, `=` with patterns and pins, blocks, `case`, `cond`, `fn` and
   calls to it, guards, a module's own functions called locally and by
   name, captures, and the functions of `:erlang` that `Kernel`'s inlined
   functions call, `throw`, `exit` and `:erlang.error` among them. The
   crate, the oracle and `evaluatorComparison` land with it.
2. **Control and data** (done). `try` with `rescue`, `catch`, `else`
   and `after`, `for` comprehensions, integers of any size, and
   bitstrings built and matched. Since 2026-12-16 binary generators
   consume complete frames, skipping failed patterns and stopping on
   incomplete input. All 58 evaluator modules match the oracle. The
   tests cover partial bytes, variable widths, invalid UTF-8, pins,
   repeated variables and widths that overflow when scaled by the unit.
3. **Calls out** (done). Functions of `:lists` and `:maps` that macros
   call run natively. As of 2026-12-16 the evaluator loads all 25
   modules of ExNative’s own standard library from expanded source.
   Macros and module attributes can call their public functions.
   `Keyword.fetch/2`, `get/2,3`, `delete/2` and `pop/2,3` run natively
   since 2026-12-15 (`keyword.rs`, written from their documentation):
   the conditionals the library's files import call them as those files
   expand, before the library's own `Keyword`, which expands with those
   conditionals, can run. `with` runs since then too (`with.rs`), a value
   no `else` clause matches raising `{else_clause, value}` as Elixir's
   does. The comparison catches a skipped guard, a skipped expression and
   losing the unmatched value when there is no `else`. It distinguishes
   `else_clause` from `with_clause`. The unit tests catch returning the
   last value for a duplicate key, swapping the elements of the result
   of `pop` and leaving the deleted key in the list.
4. **Module bodies.** The evaluator shares versioned bindings between
   expressions, attribute values and struct defaults in a single module.
   A fresh module starts with empty bindings. The host exposes the
   definitions already stored and the current attribute table.
5. **Macros.** `quote` and `unquote` (done: the expander expands them,
   and the evaluator runs the calls to `:elixir_quote` they leave, a
   check that raises stopping it), `defmacro` stored (done: its clauses
   expand and are stored with their kind), and a macro run when the
   expander reaches a call to it, its result expanded in the caller
   (done: `Program::run_macro` runs a loaded macro's clauses, which the
   expander's `macros.rs` calls).

Then `Kernel` (stage 4 of the expander), whose macros are Elixir source
run by this evaluator. Since 2026-12-14 a macro reads `__CALLER__`, the
caller's environment as a `Macro.Env` map of its context, file,
function, line and module, which `Program::run_macro` holds while the
macro runs, and a call to `Kernel` goes to ExNative's own Kernel when
the program loaded it with the function, else to the functions the
evaluator runs natively.

### 2026-12-16. Structs and ranges

The expander fills struct defaults. The evaluator adds the module tag
when building a fresh struct and keeps the original tag on updates.
Patterns can match a module name or bind a variable to an atom tag.
Range enumeration also supports Enum.to_list/1 on the same inputs as
a generator. All 59 evaluator cases at module level match pinned Elixir.

### 2026-12-16. Library calls

Library::compile receives the source names and an explicit loader.
The evaluator shares only immutable definitions between programs.
Each program gets its own call depth, callbacks and module dictionary.
The public module names replace private names in literals and remote
calls too. A missing, duplicate or foreign module fails loading.

The expander comparison loads the library from the sources alone.
It compares each library file again in its bootstrap environment.
The macro and attribute fixtures exercise Integer.pow/2 and
:ordsets.size/1. Individual library functions can still encounter
unsupported operations. The native implementation of :binary.copy/2,
used by String.duplicate/2, returns unsupported before allocating
more than 16 MiB for a single copy during evaluation. The evaluator
comparison now matches all 60 modules.

### 2026-12-16. Sequential module expressions

`definitions/body.rs` expands module expressions before executing the
resulting steps in order. Each definition captures its own lexical
environment and sees the attributes in effect when it is stored. A
call to `Module.defines?` can distinguish earlier and later definitions
and filter by kind. The host handles `open?`, attribute registration,
reads, writes, deletion, presence and last-value queries on this module.

The module-body fixture checks variable rebinding, computed struct
defaults, and both kinds of registered attribute. Reading an accumulated
attribute yields the newest value first. Persistent entries follow
registration order, with values of each attribute in the order written.
Exceptions and protocol implementations also retain these entries
alongside their own metadata. All 588 modules in the expansion corpus
match the pinned compiler. Calls that need another open module or an
unsupported registration option stop expansion.

### 2026-12-16. Definitions from values

A module's `for` expression can run ordinary code, including calls
to the open module's attribute table. For a comprehension that defines
one function per iteration, the expander builds a template retaining the
definition's syntax and source metadata. Its unquoted expressions use
the iteration variables. The evaluator handles matching, filters and
iteration order and returns the resulting definitions to the expander.
A plain definition with unquoted fragments uses the same template.

The generated-definitions case checks computed names, a guard,
an attribute value, clauses built by a filtered comprehension and
attribute writes in another comprehension. The comparison matches all
597 modules and the evaluator's independent check matches all 60
modules. Splicing fragments and mixed blocks of definitions and
other expressions inside the same loop remain unsupported.

### Compiler queries, 2026-12-16

`Code.ensure_compiled/1` can observe already loaded modules in the
current project. A missing answer waits until no other file can
progress. Pending names stay unresolved. If a top-level form stopped
before revealing a file's module names, the evaluator cannot conclude
that a module is missing.

For the scheduler's pure `Kernel.ParallelCompiler.pmap/2` over lists,
the evaluator applies the function in input order in an isolated
program. It shares immutable definitions and provides no mutable
module host. It does not implement worker scheduling or effects.
The project check compares the resulting list and both answers to
`Code.ensure_compiled/1`. It now covers 60 of 61 project modules.

### Bit operations during expansion, 2026-12-16

The SDK greeting macros reached `Base.encode16/2` during compilation.
The evaluator now combines signed integers of arbitrary size with
`band`, `bor`, `bxor` and `bnot`. The binary operations keep one extra
sign word while combining two's complement representations. Tests
compare values across the 64-bit boundary with the pinned VM.

A pinned bitstring size reads the enclosing binding even if a previous
segment bound the same name. The evaluator checks the size before
matching. A negative, noninteger, oversized or unavailable length
cannot match the segment. The bitstring comparison includes a pattern
that reads the original size while returning the new binding.

### Function names generated at compile time

The ANSI helpers generate nine font names and 32 color names from values.
The evaluator interpolates atoms, integers and binaries through
`String.Chars`, preserving arbitrary binary bytes and rendering nil as
empty text. It can enumerate computed integer ranges, attach indices
using either an offset or a callback, and flatten one enumerable per
input item. A loaded definition takes precedence over each fallback.

The pinned comparison checks 61 modules across 13 files. Inputs include
an index that crosses the signed machine integer boundary, a range with
a step larger than 64 bits and a nested list that must remain nested
after a single flattening pass. The separate application comparison
calls all 41 generated names from a native executable.

### Default argument forwarding, 2026-12-17

The evaluator runs compiler-generated default wrappers for functions
and macros. It evaluates arguments once and forwards the resulting
values to the higher arity, retaining the macro caller's environment.
The generated call must have default metadata and lead to the same
name and definition kind. General `super` remains unsupported.

`tests/evaluator/cases/defaults.ex` covers computed and nontrailing
defaults, private macros and guards, explicit clauses before generated
ones and defaults introduced in a later clause. All 64 modules in the
14 evaluator cases agree with pinned Elixir.

### Calling a previous implementation, 2026-12-17

Explicit `super` calls now run the private target chosen during expansion.
The evaluator checks its kind and passes the calling environment through
a macro chain. Default arguments still use their own forwarding path.
The new `previous.ex` case checks two nested calls and the original
`__CALLER__.module` inside an overridden macro. All 65 modules in 15
cases match pinned Elixir.

## Before-compile queries and stored options, 2026-12-17

Before-compile macros can query the open module with `Module.defines?/2`
and `Module.defines?/3`. Unreplaced overridable definitions are visible
before callbacks run. The host rejects queries on another module.
The GenServer macro evaluates option expressions when the definition is
stored. `Macro.escape/1` preserves the resulting data in the generated
function. A CLI check observes the option's output once during expansion.
Both execution targets call child_spec/1 twice without repeating it.

Keyword.put/3 during bootstrap removes every old pair with the requested
key, then puts the new pair first. Without it the alias comparison could
only assume three aliases after use Agent in child-specifications.ex.
The normal compiler already used the source Keyword module. Keep the
bootstrap path for the environment before library loading and preserve
the source module's precedence once loaded.
