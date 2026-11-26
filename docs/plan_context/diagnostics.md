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
