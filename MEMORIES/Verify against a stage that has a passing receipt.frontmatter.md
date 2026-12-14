---
description: "verify-sampled.sh compares against its base stage's receipt, and a documentation-only snapshot has none, so name the last verified code stage as the base."
datetime: 2026-12-14T08:42:20-05:00 # EST
tags: [verification, verify-sampled, receipt, base, documentation-only]
---
Documentation-only commits are not verified, so their snapshots carry no
receipt. Passing one as the base fails before any build. Use the newest
stage that was verified and whose tree matches the pushed code (check its
`tree` file against `git rev-parse HEAD^{tree}` when no code changed since).
