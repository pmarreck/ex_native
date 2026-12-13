---
description: "When a deliberately broken implementation still passes a comparison against an oracle, the corpus never reaches the broken rule; work out what makes the rule observable and add a case that does, instead of accepting the comparison as a control."
datetime: 2026-12-13T08:33:24-05:00 # EST
tags: [testing, mutants, mutation-testing, controls, oracle, corpus, expander, coverage, mfic]
---
On 2026-12-13 the expander's comparison (expanderComparison) caught five of six
mutants on its first run over 457 recorded modules, but a mutant that left out
`close_write` after a remote call's arguments passed: no module defined a
variable inside a call's arguments and read it after.

A first case, `IO.inspect(x = 1); x + 1`, still let it pass. Elixir resets the
reads only before each non-literal argument, so the last argument's
definitions stay readable anyway; a single argument or a literal second
argument hides the rule. `:erlang.max(m = 1, n); m` exposes it: the second
argument, a variable, is expanded without `m`, and only the call's close makes
`m` readable after. With that case the mutant fails ("undefined_var m").

Mutants of tables a corpus never reaches (a guard function, an inline rule)
pass the comparison by construction; check such tables against their pinned
source instead (`expander-compare --rewrite-source`, `--erl-internal`,
`--kernel-info`).
