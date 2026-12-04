---
description: "Verify that a compiled BEAM reference executed the final observation before comparing its output."
datetime: 2026-12-04T07:08:35-05:00 # EST
tags: [memory, exnative, beam, erlang, elixir, differential-testing, reliability]
---

Check a known final observation when a successful exit and a matching output
prefix could hide a shortened fixture. When compiled BEAM stops early, run
the operation through `elixir -e`, compare it with a module compiled by
`elixirc`, and inspect the module with `:beam_disasm.file/1`.

On Elixir 1.20.5 and OTP 28.5.0.8, `:maps.fold(callback, initial, :none)`
returned the initial value in evaluation. A compiled function tail-called
`maps:fold/3` and dropped the statements that followed the call. The same
fixture ran through its final observation when it obtained `:none` via
`:maps.next/1` on an empty iterator. The fixture verifies its final callback
error observation before comparing outputs. The reproduction and disassembly
are in `docs/local/elixir-stdlib-prerequisites/erlang-map-fold/`.
