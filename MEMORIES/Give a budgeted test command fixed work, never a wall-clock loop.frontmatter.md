---
description: "A command whose work tests/work-budgets.tsv budgets must do a fixed amount of it: a loop that runs until a wall-clock time retires as many instructions as the host allows, so its row fails on a loaded or faster host."
datetime: 2026-12-12T07:20:55-05:00 # EST
tags: [work-budgets, instructions, deadline, flaky, determinism, idle-limit, tests, m1]
---
The idle-limit control for a busy orphan first looped with
`while ((SECONDS < end))` for 8 s. The two configurations of one build
measured it at 63.8 and 59.4 billion instructions, a 7% spread on an idle
host, and a busy host would push it past the 1.25 factor. Six fixed pieces
of work with `sleep 1` between them measured 19,907,265,882 and
19,907,265,814: the sleeps keep it at least 6 s long however fast the host
is, and its CPU falls within every 3-second idle limit, so the control still
tells the fixed idle limit from the old one (status 0 after 13 s against
124 after 4 s).
