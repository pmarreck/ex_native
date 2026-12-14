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
  calls it makes to `Module`, which the expander now declines.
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
  MIT, a workspace of its own like the expander's. It depends only on
  `crates/exnative-syntax` for terms: it takes expanded code as data, so
  the expander can call it for macros without a cycle.
- Values are terms (`exnative_syntax::term::Term`'s kinds) and closures:
  an anonymous function's clauses with the bindings it captured, or a
  captured named function. A value with no closure in it converts to a
  term, as quoted code and recorded results are.
- Bindings are keyed by a variable's name and version, as expansion
  numbers them; a closure keeps the bindings it saw.
- Semantics follow Erlang where Elixir compiles to it: term order and
  the two equalities, integer and float arithmetic (integers of any
  size), guards whose errors mean false, `andalso` and `orelse`, and
  Erlang's error reasons (`badmatch`, `case_clause`, `function_clause`,
  `badarith`, `badarg`, `badarity`, `badfun`), turned into Elixir's
  exceptions where Elixir would rescue them.
- What it does not run yet stops it with a reason, as the expander's
  `unsupported` does, rather than with a guess.

## The oracle and its check

`tests/evaluator/cases/*.ex` each define modules with a `run/0`. The
oracle, `tests/evaluator/oracle.exs`, compiles each case with pinned
Elixir and records, for each module with `run/0`, `{:ok, value}` or
`{:raised, exception}` in deterministic external term format. The
`evaluatorComparison` check expands each case with ExNative's expander
and runs `run/0` with the evaluator, and fails when a result differs, a
case stops for a reason other than one the evaluator gives, or the cases
evaluated as Elixir does are not exactly those
`tests/evaluator/evaluated.txt` lists. An exception compares as its
struct, module and fields, not its message, whose wording needs
`Inspect` (a later stage). The cases avoid the `Kernel` macros the
expander stops on until `Kernel` lands.

## Steps

1. **The core.** Literals, tuples, lists and maps with updates,
   variables, `=` with patterns and pins, blocks, `case`, `cond`, `fn` and
   calls to it, guards, a module's own functions called locally and by
   name, captures, and the functions of `:erlang` that `Kernel`'s inlined
   functions call. The crate, the oracle and `evaluatorComparison` land
   with it.
2. **Control and data.** `try` with `rescue`, `catch`, `else` and
   `after`, `throw`, `exit` and `:erlang.error`, `for` comprehensions,
   bitstrings in values and patterns.
3. **Calls out.** Erlang modules macros call (`:lists`, `:maps`), natively,
   and ExNative's own standard library, interpreted from its expanded
   source.
4. **Module bodies.** Attributes and top-level code, with the module
   being defined (`Module`'s functions on it).
5. **Macros.** `quote` and `unquote`, and a `defmacro` run when the
   expander reaches a call to it, its result expanded in the caller.

Then `Kernel` (stage 4 of the expander), whose macros are Elixir source
run by this evaluator.
