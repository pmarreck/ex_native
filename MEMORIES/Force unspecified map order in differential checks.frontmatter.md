---
description: "Keep differential tests deterministic when a pinned BEAM API exposes unspecified map iteration order."
datetime: 2026-12-03T00:38:00-05:00 # EST
tags: [memory, exnative, elixir, erlang, testing, reliability, maps]
---

When a test reaches an API that leaves map iteration order unspecified, identify
what the caller can rely on. Compare the complete returned entries in a stable
order, preserving multiplicity, values, and types.

Use fresh BEAM runs that allocate the fixture's atoms in opposite orders before
loading the fixture. Verify that the raw API result follows the two induced
orders and that the normalized native result matches both. Remove the sorting
in a negative control and confirm that the old failure returns.

Commit `beba847` applies this procedure to `:proplists.from_map/1`. The
evidence is in `docs/local/elixir-stdlib-prerequisites/`. APIs with an
ordering contract still require an ordered comparison.
