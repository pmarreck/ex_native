# Diagnostic compatibility

Use pinned Elixir to compare compiler diagnostics and unhandled runtime
errors. Compare the exception class, actual values, and source locations
before checking layout. When Elixir can identify attempted clauses and failed
guards, retain that evidence in ExNative's report. Include the same source
path and line when a user can recover it from Elixir. Check Unicode columns
and expanded source forms separately. [Pinned Elixir exception formatting](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/exception.ex)

An uncaught `FunctionClauseError` is a current gap. For a reached function
whose first clause matches `"up"` but requires a count above five, calling it
with `"up"` and `2` exited with status `1` in both runtimes. Elixir printed both
arguments and the source lines for the callee and caller. ExNative printed the
exception class and function signature. Use that repro to qualify the extra
reporting. Keep the programmatic `Exception.message/1` behavior for caught
exceptions and the typed exit reason seen by a monitor.
