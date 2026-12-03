---
description: "Give BEAM startup probes a disposable working directory and an explicit crash dump destination before trying inputs that can fail during boot."
datetime: 2026-12-03T03:46:00-05:00 # EST
tags: [memory, exnative, beam, erlang, elixir, test-isolation, crash-dumps]
---

BEAM can write `erl_crash.dump` in its working directory before any Elixir
code runs. Set `ERL_CRASH_DUMP` to a unique path in a private probe directory,
including on commands that use `env -i`. Run the VM from that directory too.
Apply this to probes that change startup inputs such as HOME, locale, and
filename encoding. Preserve dumps and stderr when diagnosing a failure.
