---
description: "Verify actor cleanup through exit status, output, and stderr, and force stale-resource ordering with a process monitor."
datetime: 2026-12-03T04:44:00-05:00 # EST
tags: [memory, exnative, actors, ets, testing, reliability]
---

A linked actor can report an exception on stderr even when the root process
exits successfully and its stdout matches BEAM. Capture stderr for successful
actor fixtures and surface any unexpected output as a failure.

When cleanup can encounter a table removed by another process, force the
ordering with a monitor: create the table in a child, wait for its DOWN, and
verify it is already absent before invoking cleanup. Follow it with a live
table so the check proves cleanup continues. Match pinned BEAM at the
boundary where the resource may vanish. Avoid a separate existence check
before deletion, which leaves the same race between the two ETS operations.
