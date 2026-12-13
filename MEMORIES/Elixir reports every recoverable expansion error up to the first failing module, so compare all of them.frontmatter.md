---
description: "Elixir's expansion logs function and module errors and goes on, failing the module at its end, so a rejection check must compare every error's position, their order and any exception, not the first error alone."
datetime: 2026-12-13T10:58:43-05:00 # EST
tags: [elixir, expander, errors, diagnostics, rejection, oracle, file-error, module-error, function-error]
---
Pinned Elixir 1.20's `elixir_errors` has three kinds of expansion error.
`file_error` raises at once. `function_error` and `module_error` log a
diagnostic, taint the module, and let expansion continue with a stand-in
(an undefined variable stays an unversioned variable, a bad bitstring
spec is dropped); the module then fails at its end with "cannot compile
module X (errors have been logged)". Outside a function, `function_error`
is `module_error`; outside a module, both are `file_error`. A file
therefore reports every recoverable error up to the end of the first
module that fails, then a fatal one if one comes, and nothing from the
modules after it. A few errors are not diagnostics at all: `__struct__/1`
raises KeyError or ArgumentError, a module named nil raises
ArgumentError, and Elixir's own code can fail to match
(FunctionClauseError in `validate_for_options/8`, ArithmeticError in
`number_size/2` for a unit that is not a number).

Order follows Elixir's data structures, not the source: function heads
without a body are logged as `fetch_definition` walks the sorted
definitions, so `def g(x)` then `def f(y)` reports `f` first.

An expander that stopped at the first error matched Elixir on every
single-error case and still disagreed on six reasons once
multi-error cases and the exception were compared. Record each error as
`{line, column, message}` plus the raised exception's module, and compare
positions in order.
