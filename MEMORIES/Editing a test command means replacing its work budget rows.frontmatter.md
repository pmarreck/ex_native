---
description: "Editing, adding, removing or reordering a command a check runs through run fails that check until its rows of tests/work-budgets.tsv are replaced with the rows its failure prints, even when the work is the same."
datetime: 2026-12-10T08:19:03-05:00 # EST
tags: [memory, exnative, testing, tests, work-budgets, budgets, baselines, nix, checks]
---

A row of `tests/work-budgets.tsv` belongs to the exact text of its command,
shortened as the table shows it, so changing the command breaks the match
even if the work is unchanged. This is deliberate: otherwise a changed
command could quietly take over another command's baseline.

The failure says that the commands no longer match the rows. It shows each
mismatched row's measured and baseline commands and prints the measured rows
to paste in. Take them from `nix log` of the failed derivation, because
`nix build -L` turns their tabs into spaces.

A check that runs in both configurations (`NAME` and `preferSafe-NAME`)
prints `-` for the other configuration's column of a changed row. Build both
checks and fill each column from its own failure.

Background: docs/plan_context/work-budgets.md ("Updating a baseline") and the
header of the table.
