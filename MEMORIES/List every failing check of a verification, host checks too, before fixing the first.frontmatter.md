---
description: "A verification's host checks run after its required checks and log to apps.log, not build.log; list every failing check in both before fixing the first, or one fix hides another failure for several rounds."
datetime: 2026-12-13T01:08:01-05:00 # EST
tags: [verification, host-checks, apps-log, build-log, work-budgets, budgets, failures, triage, gate]
---
verify-changed-checks.sh builds the required checks into build.log, then
runs each host check with `nix run` into apps.log, and either sets the
exit status. On 2026-12-12 a stack failed three verifications in a row on
the Windows host check's work budgets (the stored standard library had
halved its frontend's reductions), while each round fixed only a
required check's failure found in build.log. Nothing in build.log
mentions the host checks.

After a verification exits 1, list both kinds before changing anything:

```bash
grep -o "Cannot build '[^']*'" "$v/build.log" | sort -u
grep -n '^== \|check failed' "$v/apps.log"
grep -a 'work within its budgets; the largest change' "$v/apps.log"
```

A host check that passes prints its largest budget change in apps.log
too, which the build.log scan for passing rows does not see.
