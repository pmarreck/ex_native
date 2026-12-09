# Work budgets and progress deadlines for checks

## The problem

The checks run each command through `run` in
[tests/cli-helpers.sh](../../tests/cli-helpers.sh), which ends the
command at a wall-clock deadline: 30 s by default, 90 s in the project
checks, five minutes for their cargo builds, and up to 15 minutes
elsewhere. The deadline does two jobs. It ends a command that hangs, and
it limits how long healthy work may take. The second job makes checks
flaky, because the same work takes longer when the host is busier:
logger-app-disabled-default missed its 90 s three times on 2026-12-08,
and logger-primary's cargo build missed its five minutes twice that day
and once on 2026-12-09 ([check timeouts](check-timeouts.md)).

## Measures compared (2026-12-09)

Three runs of the Logger fixture's emit step, the same work each time,
at nice 19 beside a verification while host load rose. The frontend
copy reported its VM's reductions, the BEAM's count of executed work:

| load | wall | user + system CPU | reductions |
| --- | --- | --- | --- |
| 45 | 42.3 s | 44.4 s | 784,331,115 |
| 55 | 50.8 s | 52.9 s | 784,288,431 |
| 67 | 59.1 s | 61.1 s | 784,358,870 |

CPU time grew 38%, nearly as much as wall time: on a shared host the
same work costs more CPU when the core's other hardware thread is busy,
the clock frequency drops or caches are contended, and memory reclaim
is charged as system time. The reductions varied by 0.009%. An idle
Erlang VM used no CPU ticks at all in 60 s, with or without schedulers
that spin.

## Design (owner approval 2026-12-09)

1. **Work budgets limit performance.** When `EXN_WORK_REPORT` names a
   file, the frontend appends the reductions its VM executed. `run`
   gives each command its own report file. A check records, in order,
   the reductions of each frontend run and the bytes of each generated
   program's Rust before cargo builds it, and compares them with the
   baselines in a table beside the check. A value above 1.25 times its
   baseline fails, and so does one below the baseline divided by 1.25,
   so that an improvement is recorded before a later regression can
   hide under the old baseline. A missing, extra or relabeled row fails,
   and the failure prints the measured table. The default and prefer-safe
   configurations get one baseline each, since their compilers differ.
2. **Progress detects hangs.** `run` fails a command whose processes
   together used no CPU for 60 s, with the report of every process's
   state that the deadline gives now. A healthy command under load keeps
   getting some CPU; one blocked waiting gets none.
3. **A backstop ends everything.** Ten minutes of wall time per command,
   or more where a check's healthy runs need it, guarantees that a
   command that polls without finishing still ends.

What each part covers:

- the frontend's work: its budget, independent of load;
- rustc's work: the size of its input, independent of load; its time
  has only the progress check and the backstop;
- generated programs, reference BEAM runs and other tools: the progress
  check and the backstop only, as approved.

Controls the change must show:

- an idle command ends after 60 s without CPU with the progress report;
- a busy loop ends at the backstop with its report, and the progress
  check does not end it;
- a command that progresses slowly for longer than the progress window
  passes;
- work above the budget, below the lower bound, or a missing, extra or
  relabeled row fails the check;
- the frontend writes a report only when asked;
- a healthy check under load passes where its wall-clock deadline failed.
