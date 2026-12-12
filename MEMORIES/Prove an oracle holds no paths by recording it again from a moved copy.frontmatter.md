---
description: "Recording an oracle twice in the same place cannot show it is free of absolute paths; record it again from a copy of its inputs at another path, compare the bytes, and refuse any recording that holds an input's or the working directory's path."
datetime: 2026-12-12T09:42:33-05:00 # EST
tags: [oracle, determinism, reproducibility, paths, nix, tests, expander, recordings]
---
The expander's oracle (tests/expander) records the debug info Elixir
writes for each module the frontend compiles. Two recordings in the same
directories agree even when a recording embeds those directories, since
both see the same paths. The expanderOracle check therefore records the
programs again from a copy elsewhere and runs `diff -r` against the
first recording, and the recorder itself fails when the bytes of a
recording hold the frontend's, the programs' or its working directory's
path, which catches a leak even where both recordings would agree. Two
controls show each half works: a program whose module body reads
`File.cwd!()` is refused, and one whose body draws a random number
records differently in two runs.

When a path is meant to be recorded, as the standard library's files
are, replace its machine-specific prefix with a stable one (the frontend's
directory becomes `frontend`) before the check, never after it.
