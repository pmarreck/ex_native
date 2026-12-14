# Diagnostic compatibility

Use pinned Elixir to compare compiler diagnostics and unhandled runtime
errors. Compare the exception class, actual values, and source locations
before checking layout. When Elixir can identify attempted clauses and failed
guards, retain that evidence in ExNative's report. Include the same source
path and line when a user can recover it from Elixir. Check Unicode columns
and expanded source forms separately. [Pinned Elixir exception formatting](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/exception.ex)

An uncaught `FunctionClauseError` exposed a gap. For a reached function
whose first clause matches `"up"` but requires a count above five, calling it
with `"up"` and `2` exited with status `1` in both runtimes. Elixir printed both
arguments and the source lines for the callee and caller. ExNative printed the
exception class and function signature. The M3 check now compares the
arguments and two application frames for a failed named call. It also checks
the successful path. Programmatic
`Exception.message/1` and actor monitor reasons retain their existing behavior.

For uncaught native calls, the compiler reports the first ten source clauses
and reuses its pattern and guard checks to mark their outcomes. Independent
scalar patterns can be checked even when another argument fails.
Guard leaves can use bindings from earlier patterns that matched before a
later argument failed. A question mark identifies a check whose outcome is
unavailable, such as a guard that depends on a structural match the compiler
could not complete. The M3 suite
compares the report with a precompiled `.beam` file, including repeated
variables, tuple and list patterns, compound guards, and the clause display limit.
Compound `and` and `or` guards show each operand's result, including operands
skipped during ordinary evaluation. The error report marks invalid operands
as failed and preserves Elixir's grouping. Additional dependent matches
remain open.

For a clause with independent fixed-layout tuple arguments, the report can
check each argument even when an earlier tuple fails. Each guard leaf uses
the bindings from the arguments it references. Reading an unavailable binding
fails the leaf. A short circuit can skip that read. The M3 fixture compares
both outcomes with pinned Elixir and covers a guard-only failure and a normal
return.
[Named function fixture](../../tests/m3/functions.ex)

Uncaught native integer division and remainder by zero include the original
operator, both operands and the Erlang call frame. The M3 fixture checks the
banner and application frames for both operations with fixed-width and
arbitrary-precision operands. It also checks operand evaluation order and
successful arithmetic. Bound `Exception.message/1` keeps the generic
`ArithmeticError` message and a raw catch matches `:badarith`.
[Arithmetic fixture](../../tests/m3/arithmetic-blame.ex)

A direct named multiplication of two parsed floats preserves both operands
and the Erlang operation frame when the pinned bytecode proves the failing
BIF. Apps already using the pinned float renderer use it for the error.
Native host `build` and `run` in the Debug, Release, and Fast profiles also
link the formatter on this proven path when its archive is present. The
build dependency report records that link. The offline SDK test covers
overflow at the decimal inspection boundary, successful multiplication,
and the fallback when the archive is absent.

The minimal float-parsing executable grew from 423,264 to 444,720 bytes
in Release. A separate Small experiment grew from 88,192 to 120,432
bytes. Small omits the diagnostic-only formatter. Programs in that
profile retain the compact arithmetic message unless they already
use ordinary float formatting. The bound rescue message and raw
`:badarith` catch match pinned Elixir. The new diagnostic-only link also
requires a native host build, with cross and dynamic builds retaining
their existing formatting rules.
[Float multiplication fixture](../../tests/m3/float-multiply-blame.ex)

Pinned Elixir stores the stacktrace filename at compilation and may shorten an
absolute source path beneath the compile working directory. Native frames
use that compiled spelling for qualified ordinary source definitions. The
same compiled native and BEAM artifacts matched when launched from two
working directories. Builds compiled from outside the project used absolute
paths in both cases. Raw source maps and explicit macro or file locations
keep their original spelling.

## Arithmetic on a value that may not be a number (2026-12-14)

`fn v -> v + 10 end`, passed to `Keyword.get_and_update/3`, receives nil
for a missing key. The analysis proved the nil possible and rejected the
program (EXN-TYPE); Elixir compiles it and raises only if that path runs.
The owner chose (2026-12-13, option B) to compile it as Elixir runs it, with
a compile-time warning and an option that makes the warning an error, and
to keep guard and exception semantics.

`analysis/partial_arithmetic.rs` covers the operations that BEAM fails with
`badarith`: unary `+` and `-`, `+`, `-`, `*`, `/`, `div` and `rem`. An
operand whose layout is a union with exactly one numeric alternative (an
integer or a float) makes the operation a case over all its operands. That
case evaluates them in order, as BEAM does, and its one clause narrows each
such operand and performs the operation. When an operand is not that number,
the case fails with ArithmeticError.

Measured with the pinned Elixir (OTP 28):
- `Exception.message/1` is `bad argument in arithmetic expression`, and
  `catch kind, reason` gives `{:error, :badarith}`.
- In a guard the error makes the guard false: `g(v) when v + 1 > 2` takes
  the next clause for nil.
- The top-level report blames the operation and its first frame:
  `nil + 10` with `:erlang.+(nil, 10)`, `-(nil)`, `div(nil, 2)`, and unary
  plus as `nil + 0` with `:erlang.+(nil, 0)`.
- `/`, and `+`, `-` or `*` with a float literal operand (`v * 2.5`), compile
  to float instructions, and the report names no operation. A float that
  arrives at run time is blamed (`nil * 2.5`).
- `abs(nil)` raises ArgumentError, not ArithmeticError, and stays rejected.

A native program's report follows these rules (`emit/arithmetic_blame.rs`);
the M3 check compares each one, the guard, rescue, catch, the evaluation of
both operands and the successful results with BEAM's. The warning, at the
first operand that may not be a number, is given only for the program's own
source, never for a guard, and once for each operation:

    warning[EXN-ARITHMETIC]: this argument may not be a number, so Kernel.+/2 can raise ArithmeticError here at run time

Captured library code compiles without it, as Elixir's precompiled library
does. `--warnings-as-errors` fails the command after the warnings
(EXN-WARNINGS), counting these and the warnings Elixir's compiler gives
through the frontend (EXN-SOURCE), such as its type checker's.

Still different or rejected:
- An operand that may be an integer or a float, or that cannot be a number,
  is rejected as before. Elixir compiles both, warning for the second.
- A float literal is recognized only as a literal operand. BEAM also
  compiles float instructions for a variable it knows is a float, such as
  one bound to a literal, and its report then names no operation.
- An actor program raises the plain ArithmeticError: its
  `__STACKTRACE__` has no `:erlang` frame for the operation, and its top-level
  report names no operation.
- A float operand in the blame is written as Rust's shortest form, so
  `1.0e305` would appear as `1e305`.
