---
description: "ExNative worktrees and continuation state are discoverable from PLAN.md, root handoffs and project memories, independent of model or harness."
datetime: 2026-11-30T18:06:50-05:00 # EST
tags: [continuity, worktrees, plans, handoffs, harnesses, testing, reliability]
---
Start continuation with INTENT.md, PLAN.md, root HANDOFF-* and MEMORIES/.
Every retained secondary worktree has a PLAN item giving its path, purpose,
active or held status, and the location of its continuation notes. Keep that
inventory current when a worktree is moved, completed or retired.

Use .worktrees/ for project-local worktrees and docs/local/ for private execution
notes, saved patches and evidence. Ignore those directories explicitly and link
their authoritative entry points from PLAN.md and the root handoff. Do not keep
unique continuation state in an agent- or harness-specific directory. Log and
preserve prior state before moves; never move a worktree while commands use it.
Inventory paths are relative to the primary checkout, the parent of Git's
common directory. Each active worktree links docs/local to that primary
directory so the same continuation pointer resolves to one authoritative copy.

Live status belongs in the plan and handoff; durable project lessons belong
here, and cross-project operating rules belong in global memories. Session IDs
are optional diagnostics. Source revisions, commands, logs and service/process
identities must let any model or harness continue without the previous client.

Intermittent failures block feature progress. Preserve evidence and fix the
causal nondeterminism without retries, sleeps, looser assertions or lost checks;
verify the regression and the complete required suite before shipping.
