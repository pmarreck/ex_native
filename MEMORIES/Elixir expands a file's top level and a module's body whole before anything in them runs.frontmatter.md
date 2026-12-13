---
description: "Elixir expands every top-level form of a file before any module compiles, and a module's whole body before its definitions run, so a later directive's error is reported before an earlier module's or function's, and modules defined above are not yet loaded at the top level."
datetime: 2026-12-13T11:52:36-05:00 # EST
tags: [elixir, expander, compilation-order, directives, alias, require, errors, defmodule, fast-path]
---
Pinned Elixir 1.20's `elixir_compiler:compile/4` expands a file's
quoted forms as one expression, then evaluates it. Kernel.defmodule only
expands to a call to `elixir_module:compile/6` with the `__ENV__` of
its position, so every top-level directive, wherever it sits, expands
before the first module compiles. Inside a module, the body expands
whole (each `def` captures its environment and advances the module's
counter) before the definitions run and their bodies expand.

Consequences the expander had to match, each shown by a recorded case:

- `defmodule A do def f, do: undefined end` followed by a top-level
  `alias :lists` reports only the alias error; A never compiles.
- In a body, `def f, do: undefined` before `alias :lists` reports only
  the alias error.
- A top-level `require A` after `defmodule A` fails with
  "module A is not loaded but was defined" (`scheduled_module`), while
  the same `require` inside a later module's body works, since A has
  compiled by then.

A file of nothing but `defmodule` forms takes the fast path
(`only_defmodule/1`), which compiles each module as it comes; the only
difference the debug info shows is the module's `anno`, which off the
fast path comes from the alias's metadata (`module_meta/1`), column
included.
