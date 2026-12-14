---
description: "A verification that rebuilds nearly every check took five hours at nice 19, not the hour and a half guessed; estimate from the last comparable run's started and finished files before booking it against a host window."
datetime: 2026-12-14T08:42:20-05:00 # EST
tags: [verification, verify-sampled, scheduling, host-load, ci, duration, estimate]
---
A runtime change reaches about 400 of the 420 required checks. Its
verification (started 03:40, finished 08:40) ran five hours and overlapped
the first ten minutes of another project's attended CI trial, which then had
to be told. The changed-verification directory of each stage records
`started` and `finished`; read the last run that rebuilt a similar number
of checks and leave margin before any booked window. A change to the runtime
or to tests/cli-helpers.sh rebuilds nearly everything.
