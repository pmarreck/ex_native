---
description: "Before attributing a work-budget row's rise to a cause, read the row's baseline and command and find the verification where it jumped: a row of 100,000 instructions cannot be paying for a frontend run of billions."
datetime: 2026-12-12T09:13:48-05:00 # EST
tags: [work-budgets, instructions, startup, count-work, regression, bisect, static-pie, relocations]
---
The headroom item blamed portable-builds row 39 and the Windows check's
row 44 on the portable compiler running the frontend from source. Both
commands stop at their arguments, at about 127,000 and 85,000
instructions, and start no frontend. Their verification history showed
one jump, at the run that first linked the parser into exn (5131709b),
flat before and after; count-work on the same command with the builds
before and at that commit gave 87,187 and 105,179 instructions, the fixed
startup cost m1's rows had shown. A static-PIE musl executable applies
its relative relocations as it starts, so tables of pointers cost every
start of the program, whatever the command (`readelf -r` counts them).

To find the cause: compare the row's baseline with the size of the cost
proposed, take the row's percentage from each verification's apps.log in
order to find the jump, and count the command with count-work under the
builds on either side of it.
