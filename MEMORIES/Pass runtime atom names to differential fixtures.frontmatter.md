---
description: "Supply atom names at runtime when testing whether a conversion adds them to the atom table."
datetime: 2026-12-03T22:22:00-05:00 # EST
tags: [memory, exnative, beam, erlang, elixir, differential-testing, atoms]
---

Pass the name as a command-line argument when a differential fixture looks
it up before creation. BEAM can fold a literal `:erlang.binary_to_atom/1`
call and include the atom in the compiled module's atom table. That makes
an earlier lookup succeed as soon as the module loads.

Use a fresh process and confirm the name's initial absence. If a literal
and runtime call disagree, inspect the compiled module's atom table with
`:beam_lib.chunks/2`. For String conversion error tests, exercise direct
calls and wrapper calls through `apply/3`, since inlining can change which
exception a caller observes.
