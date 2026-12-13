---
description: "A passing work-budget check prints only its largest change; list those lines after every verification, because a row inside the 1.25 bounds can still carry a fifth more work that nobody traced."
datetime: 2026-12-12T23:34:08-05:00 # EST
tags: [work-budgets, budgets, verification, performance, reductions, regression, frontend, gate, baseline]
---
The budget gate fails a row only outside 1.25 times its baseline, and a
passing check prints a single line naming its largest change. On
2026-12-12 a stack's verification passed m1 with row 51, the frontend's
reductions for `exnative check no-entry.ex`, at +21%, and gen-server's
frontend row at +17.8%. Both came from one commit's per-module
`Path.expand` in the frontend; listing the code path's directories gave
the same modules for a third of the reductions. Baseline merges take
rows only from failing checks, so no merge would have seen these rows,
and the next change to add a few percent would have failed on them.

After a verification, list every check's largest change by size and
trace any row that moved more than about 8% before landing:

```bash
grep -a "work within its budgets; the largest change" "$v/build.log" |
  sed -E 's/^([^>]*)> .*largest change, ([-+][0-9.]+)%, is row ([0-9]+) \(([a-z-]+)\): (.*)$/\2\t\1\trow \3\t\4\t\5/' |
  awk -F'\t' '{v = $1 + 0; if (v < 0) v = -v; if (v >= 8) print}' | sort -g
```

A row of a tiny program shows a fixed cost most clearly: the same
filter was under 1% of application-concurrent's emit.
