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
the bindings from the arguments it references. An eager leaf whose argument
fails is marked as failed as in pinned Elixir. A leaf that could skip the
missing binding through a short circuit retains the unknown marker. The M3
fixture covers both cases, a guard-only failure, and a normal return.
[Named function fixture](../../tests/m3/functions.ex)
