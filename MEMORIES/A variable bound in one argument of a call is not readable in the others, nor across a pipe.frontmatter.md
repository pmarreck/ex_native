---
description: "In Elixir a variable bound inside one argument of a call, a map, a struct update or a pipe's left side is not readable in a sibling argument or the pipe's right side; write expander cases that read it after the expression."
datetime: 2026-12-13T09:28:20-05:00 # EST
tags: [elixir, expander, scoping, variables, test-cases, pipe, arguments, oracle]
---
Elixir expands a call's arguments with prepare_write and reset_read: each
argument sees the variables from before the call, and those an argument
binds become readable only once the call is done. A pipe is a call, so
`f(w = 1) |> g(w)` fails with "undefined variable w", and so do
`%{(m = map) | a: m}` (the value reads the m from before the update) and
a struct update's values. Expander test cases twice hit this in one
session (maps and structs) and failed to compile under the oracle.

To observe the rule, bind in one argument and read the variable after
the expression: `m = %{map | b: (w = v) + 1}; {m, w}`. To observe the
reset, define the variable before the call and rebind it inside one
argument: the sibling reads the old version.
