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

Resolve the fixture module from its name at runtime after interning the test
keys. A literal remote call in an Elixir evaluation can load the module
during verification. Check `:code.is_loaded/1` before invoking the probe to
prove that the oracle controls which atom order the fixture sees.

Commit `beba847` applies this procedure to `:proplists.from_map/1`. The
evidence is in `docs/local/elixir-stdlib-prerequisites/`. APIs with an
ordering contract still require an ordered comparison.
