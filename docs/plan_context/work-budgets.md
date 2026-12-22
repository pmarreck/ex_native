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

1. **Work budgets limit performance.** Each command a check runs is
   measured in counts that load does not change: the reductions of each
   frontend run, the user-space instructions the command and every
   process it starts retire, and the bytes of Rust each cargo build
   compiles. A check compares them, in order, with its baselines in a
   table. A value above 1.25 times its baseline fails, and so does one
   below the baseline divided by 1.25, so that an improvement is recorded
   before a later regression can hide under the old baseline. A missing
   or extra row fails, and so does a row whose command or kind of work
   changed, since its baseline belongs to other work; the failure prints
   the measured rows. Each of the suite's two configurations, the default
   one and the one whose compiler prefers the safe side of every pair,
   has its own column of baselines, since their code differs.
2. **Progress detects hangs.** `run` fails a command whose processes
   together used no CPU for 60 s, with the report of every process's
   state that the deadline gave. A healthy command under load keeps
   getting some CPU; one blocked waiting gets none.
3. **A backstop ends everything.** A limit of wall time per command,
   ten times the check's longest command and at least two minutes,
   guarantees that a command that keeps running without finishing ends:
   a check whose commands take seconds stops a runaway loop in minutes,
   and one with a cargo build of minutes keeps its tenfold margin.

The first approval covered the frontend's reductions and the Rust bytes.
Generated programs then had only the progress check and the backstop, so
a program ten times slower would have passed; the instruction budgets
and the per-check backstops were approved the same day to close that.

Instructions retired count the same for the same work whatever the load:
`sort` of a fixed file retired 1,577,002,179 instructions sharing its CPU
with three busy loops and 1,577,002,142 alone, two plain runs differed by
0.0005%, and three runs of an Elixir VM by 0.08%. The kernel counts them
for one's own processes when kernel.perf_event_paranoid is 2 or less, as
on the machines that run the suite, inside the Nix sandbox too. A
command whose count does move with load is doing work in proportion to
time, polling or waiting on real timers, which tests should not do: the
budget shows such a test, and the fix is to inject tiny timer durations
or wait for an event, not to loosen its row.

What each part covers:

- the frontend's work: its reductions and its instructions;
- generated programs, reference VM runs and tools such as rustc: their
  instructions, and for cargo builds also the size of their input;
- a command that stops making progress: the progress check;
- a command that keeps working without finishing: the backstop.

Controls the change must show:

- an idle command ends after 60 s without CPU with the progress report;
- a busy loop ends at the backstop with its report, and the progress
  check does not end it;
- a command that progresses slowly for longer than the progress window
  passes;
- work above the budget, below the lower bound, or a missing, extra or
  changed row fails the check, for each kind of work;
- a check compares its work with its own configuration's column, and a
  check shared by both configurations stays shared;
- the same work counts the same instructions, and twice the work in a
  child process twice as many;
- the frontend writes a report only when asked;
- a healthy check under load passes where its wall-clock deadline failed.

## How it works

- When `EXN_WORK_REPORT` names a file, the compiler has the frontend's
  VM write its reductions, less those of the VM's dirty process signal
  handlers (`frontend/work.exs`, see "The dirty signal handlers' polling"
  below), to a scratch file (`EXN_FRONTEND_WORK`, at the end of
  `frontend/main.exs`) and appends `frontend` and the count,
  separated by a tab, to the report
  ([work_report.rs](../../crates/exnative-cli/src/work_report.rs)).
- `run` in [cli-helpers.sh](../../tests/cli-helpers.sh) gives each command
  its own report and runs it under
  [count-work](../../tests/count-work.c), which appends the instructions
  the command and its descendants retired, counted by the kernel from
  the command's exec to its end. A counter the kernel refuses, or one it
  had to share, fails the run instead of giving no count or an estimate.
- For each command `run` records, in order, the frontend's reductions
  summed over the command's compiler runs, its instructions, and for a
  cargo build the bytes of the `src/*.rs` files it compiles, each with
  the command's label: its words without the check's directory and store
  hashes, in printable ASCII, with long words and lines shortened. A
  command the wrapper stopped records nothing, since its work depends on
  when it was stopped. When a check passes, it compares its rows with its
  rows of [work-budgets.tsv](../../tests/work-budgets.tsv), in its
  configuration's column. The flake gives each check only its own rows,
  chosen while the flake is evaluated, so that changing them rebuilds only
  that check, and names its configuration beside them.
- A check that does the same work in both configurations is one
  derivation that both share (`independentChecks` in the flake), with the
  default configuration's helpers in both. Evaluation compares it with its
  counterpart in the other configuration and fails if they differ, so a
  shared check that comes to depend on the configuration cannot measure
  the safe side's work against the default column.
- `run` ends a command after `test_idle_limit` seconds (60) in which the
  command and every process it started used no CPU, or at its check's
  backstop: the `backstop` row of its table rows, ten times the longest
  command measured when its baselines were taken and at least two
  minutes, or ten minutes without one; `test_backstop` overrides it for a
  command. Each check reports its longest command when it ends, and a
  check that leaves its budgets prints a new backstop row with its rows.
  Setting the retired `test_timeout` fails the check.
- Stopping a command has no tight limit of its own. The wrapper ends
  the command at the backstop itself, counted from its own start, and
  its first statement makes a TERM signal set a flag its loop reads, so
  neither can come before it is ready to report. `timeout` is a last
  resort for a wrapper that hangs: it signals ten minutes past the
  backstop and kills a minute later. A VM asked for its crash dump has
  60 s to write it, and the wrapper waits for it to end. A host whose
  cgroup sits at its memory limit throttles every allocation, and there
  both earlier limits failed the deadline controls' busy loop (2026-12-10):
  the wrapper's bash took longer than the 6 s backstop to reach its
  first statement, so `timeout`'s signal ended it silently, and when it
  did start, a ten-second grace killed it before it reported. A thread
  throttled that way sleeps without CPU, but for at most two seconds at
  a time, so a running command still gets CPU within the idle limit.
- The command runs in a process group of its own, and a stop kills the
  group as well as the processes it found in the command's tree. A
  process that left the tree, such as one whose parent exited, or that
  was started after the wrapper looked, keeps the group and ends too:
  under throttling a busy loop forked while the wrapper was stopping its
  parent once outlived the stop.
- The test environment sets `ERL_AFLAGS` to schedulers that do not spin,
  as the compiler does for its frontend, since a spinning scheduler
  retires instructions for as long as it waits. Any other source of VM
  flags overrides it.
- [tests/m1/work-budgets.sh](../../tests/m1/work-budgets.sh),
  [tests/m1/count-work.sh](../../tests/m1/count-work.sh) and
  [tests/m1/deadline.sh](../../tests/m1/deadline.sh) hold the controls.

## Run-to-run spread (2026-12-09)

A replicate of the suite at load 102 to 131, against 59 when the
baselines were taken, compared every row with its baseline. Of the 181
checks that passed, 168 stayed within 2% and 10 more within 5%. The rows
that moved more, and why:

- **The frontend's garbage collection.** The VM collects a large heap on
  a dirty CPU scheduler while other processes run, so when collections
  happen and how much they copy varies from run to run, and they are
  most of the frontend's instructions: in application-concurrent's emit,
  about 15 s of CPU on that scheduler against 8 s on the one running
  Elixir code. That emit counted 121 to 129 billion instructions in 15
  runs: alone, pinned beside busy loops, and with one scheduler or two.
  Load does not push it one way; two runs that shared their two CPUs
  with four busy loops, 2.4 times slower, counted 1 to 2% less than runs
  alone. Its reductions varied by 0.2%. One run, the default column's
  first baseline, counted 111 billion, which put the others 11 to 16%
  above it; the replicate's 123.8 billion replaced it.
- **A race in a test.** project-simple's broken project has a syntax
  error in its first file. With two schedulers Mix compiles two files at
  once, and the work done before the error stops it depended on how far
  the other file got: the frontend's reductions varied by 17% at load 20.
  With one scheduler Mix compiles one file at a time, and four runs
  agreed within 0.03%; the step now runs that way.
- **Generated programs with two worker threads**, whose work stealing
  interleaves differently each run: up to 8% for programs of a few
  million instructions, and far more for one with 256 processes, which
  now gates one worker on the multi-thread scheduler and runs two workers
  outside the budgets (see One worker on the multi-thread scheduler,
  below).
- **A reference VM collecting two million binaries** (the tail check's
  `replace_state`): 5%.

- **Two schedulers and a code purge** (2026-12-11). The project check's
  application-concurrent emit failed its budget at 97.9 billion
  instructions against a baseline of 123.8 billion, and passed on a rerun.
  Outside the sandbox, 15 runs with two schedulers fell into two modes,
  about 98.7 billion (11 runs) and 117 billion (3), with one between; 8
  runs with one scheduler counted 97.9 to 98.2 billion. The two modes do
  the same work on the normal schedulers (47.2 and 47.3 billion), load the
  same 164 modules and produce the same output; the difference is all on a
  dirty CPU scheduler, in the full sweeps of major collections (about 20
  against 28 billion). Each code purge makes the VM check every heap for
  the released literals (8.4 billion in every run) and collect the
  processes that hold them, and how much those collections copy depends on
  where the two schedulers are when the purge comes. The emit now runs
  with one scheduler, as project-simple's broken project does. This
  corrects the reading of 2026-12-09 above that one scheduler did not
  matter.
- **Two modes one scheduler does not remove** (2026-12-11). Of the two
  frontend rows whose configurations disagreed most, supervised-otp's
  provenance control emit has one mode: 10 runs outside the sandbox
  within 0.03% of each other. project-exceptions' `exnative check` of
  `NeedsActors.start_applications/0` has two: with two schedulers 7 of 10
  runs counted about 45.6 billion instructions and 3 about 59.2 billion;
  with one scheduler 9 of 10 and 1; with every process's messages off
  the heap (`+hmqd off_heap`) 13 of 16 and 3. Under `perf` all 7 runs
  were high. The extra work is the frontend VM's: our compiler's own
  part stays at 2.18 billion, and the VM's main process does 7 to 8
  million more reductions, with the same function calls (counted per
  function) but more major collections, 198 to 209 against 173,
  reclaiming 132 against 105 million words. Within a mode the sequence
  of collections repeats exactly, heap sizes included. The two modes part
  about 3.3 s into the run, when the main process collects with 2.05
  rather than 2.25 million words of heap on the same live data, and then
  grows its heap in smaller steps. What makes that collection come
  early was not found: no persistent_term update or module load comes
  near it, and placing messages off the heap did not remove it. A
  check's log names only its largest change: in the 7 sandbox runs since
  2026-12-09 where that was this row, it was 6.2% below to 6.4% above
  its baseline. Those runs did not bound it. The same day a sandbox run
  of the safe configuration counted 45.45 billion, 20.4% under its
  baseline of 57.07 billion, and failed. The row's sandbox values seen
  run from 45.45 billion to between 57.3 and 60.7 billion (one log does
  not say which configuration it measured), about 1.3 times apart, so a
  baseline taken from one run fits only one mode. The owner decided on
  2026-12-11 that such swings are the Erlang VM's, which our own
  frontend replaces, and that the gate may be looser meanwhile. So this
  row alone took as its baseline, in both columns, the geometric center
  of that range, 52,538,015,179, instead of a measured run, admitting
  42.0 to 65.7 billion. The same day a minimum heap for our
  frontend's main process removed both modes, and the row is measured
  again: see "The frontend's main heap" below.

None of these is polling or a real timer, though the VM was later found
to poll (see "The dirty signal handlers' polling" below). A step whose
work depends on how a race comes out, like the broken project, is fixed
in the test; the collector's and the work stealer's interleaving belong
to the measured programs and stay well inside the bounds.

## Steps that compiled the frontend (2026-12-11)

Four steps of the project checks load the frontend into an `elixir`
process of their own: the adapter-query script
(`tests/project/capture_boundary.exs`) in the exceptions and environment
parts, erlang.sh's two captures and simple.sh's reach test. Given the
frontend's source directory, each compiled the frontend's sources every
time it ran, and when the project scheduler added four files to them
(ea18cb0a), the adapter-query rows rose 15 to 20% and stayed there,
with 25% the bound. The parts are now given the packaged frontend the compiler runs
(`compiledFrontend`), whose `capture.exs` and `project.exs` load modules
compiled once at build time: outside the sandbox the exceptions part's
adapter-query step went from 13.92 to 3.50 billion instructions with the
same result. The portable compiler still runs the frontend from source,
by design, and its rows carry the same cost.

The two rows nearest the bound since then are not that cost. Row 39 of
portable-builds (`exn check hello.ex --native --diagnostics json` from
the portable toolchain) and row 44 of the Windows check (`exn run
cross-target.ex --native --platform mswin-arm64 --diagnostics json`)
stop at their arguments, at about 127,000 and 85,000 instructions, and
start no frontend. They rose 13 to 15 and 21 to 23 percent in the first
verification of 5131709b, which linked the parser into the compiler,
from about -1 and +1.4 percent the run before, and have stayed there
since: the fixed startup cost of m1's rows (see Accepted changes).
Counted on 2026-12-12 on the same command that stops at its arguments,
the compiler took 87,187 instructions before that commit, 105,179 at it
and 105,242 at fe169bf8. The compiler is a static-PIE executable, which
applies its own relative relocations as it starts: 3,798 before the
commit and 5,084 at it. At 14 instructions each, the 1,286 the parser
brought would account for the difference, which fits, but the startup
code itself was not traced. The owner accepted these rows on 2026-12-13
(see Accepted changes).

## The frontend's main heap (2026-12-11)

The two modes above came from how the frontend VM's main process, where
the analysis runs, collects its heap. A trace of that process's
collections (`:erlang.trace` with `garbage_collection`) in
logger-app-disabled-default's emit shows its live data growing to about
80 million words (640 MB). From the default heap, after each full sweep
the VM sized the young generation at a small fraction of the live data,
so under two million words of allocation filled it and forced another
full sweep of everything: between 3.5 and 5 s of one run, 14 full sweeps
each copied about 7.7 million live words, and later ones about 20
million. In six traced runs the 140 to 160 full sweeps copied 600 to
1,200 million words in all, and the runs' instructions rose with that
total. Purging code was not the cause there: the run purged seven
protocols as their consolidated versions loaded, all in its first half
second, while the heap was small.

A minimum heap for that one process (`Process.flag(:min_heap_size,
...)` in `frontend/main.exs`) keeps its young generation at least that
large. Measured outside the sandbox with the compiler's frontend, eight
runs each unless noted, instructions in billions:

| Minimum heap (words) | exceptions' start_applications check | Spread | logger's emit | Spread |
| --- | --- | --- | --- | --- |
| default | 46.0 (1 run) or 60.2 (7) | 31% | 94.6 to 107.2 (6) | 13% |
| 4 million (6 runs) | 43.3 to 45.3 | 4.7% | | |
| 8 million (6 runs) | 41.1 to 42.3 | 2.9% | | |
| 16 million | 38.3 to 38.7 | 1.0% | 86.1 to 86.5 (5) or 94.5 to 95.0 (3) | 10% |
| 32 million | 38.2 to 39.3 | 2.9% | 81.8 to 83.5 | 2.0% |
| 64 million | | | 78.4 to 80.8 | 3.1% |

The larger project keeps two modes at 16 million words, closer together
than its default runs. With 16 million words (128 MB)
application-concurrent's emit, on one scheduler, counted 94.0 billion in
4 runs within 0.04%, where the default counted 98.1 to 98.3 billion in 3
and 111.6 billion in a fourth, so one scheduler had not removed its
second mode either. hello's `exnative check` went from 6.48 to 6.40
billion. The diagnostics were the same in every variant.

Time and memory, three interleaved runs of each at a load near 5, peak
resident memory by GNU time:

| Variant | logger's emit | Peak | exceptions' check | Peak |
| --- | --- | --- | --- | --- |
| default heap | 26.4 to 28.8 s | 4.7 to 5.0 GB | 12.6 to 12.9 s | 1.1 GB |
| 16 million words | 22.8 to 22.9 s | 4.7 to 4.8 GB | 9.4 to 9.7 s | 1.4 GB |
| default, segment cache off | 30.5 to 32.6 s | 1.1 to 1.6 GB | 15.5 to 15.7 s | 0.5 GB |
| 16 million, segment cache off | 27.6 to 28.0 s | 1.6 GB | 11.0 s | 0.5 GB |

Most of those peaks are not live heaps: the VM's allocator keeps up to
ten freed memory segments mapped for reuse, and the frontend frees heaps
of hundreds of megabytes. Turning that cache off (`+MMmcs 0`) cut the
peaks by 60 to 75%, but the system time of mapping and clearing fresh
memory nearly doubled and the wall time rose 15 to 20%, so the frontend
keeps it.

The frontend now starts its main process at 16 million words. That
removes project-exceptions' two modes, so its row is a measured run
again, not the center of a range. logger-app-disabled-default's emit
keeps two about 10% apart, inside the bounds; its verification counted
80.3 billion in the default configuration and 88.0 billion in the safe
one.

## The stored standard library (2026-12-12)

Since 2026-12-12 the packaged frontend loads ExNative's standard library
from a store built with it, where each run used to compile the modules
its program reached (check-timeouts.md). In the change's first
verification every check whose commands run the compiler measured less
work: in 96 checks of the two configurations, 510 frontend rows and 509
instruction rows fell below their baselines divided by 1.25, and no row
rose past its bound. In those checks, the frontend's reductions went to
0.44 to 1.08 times their baselines, 0.57 at the median, and the
instructions of the commands that run the compiler to 0.52 to 1.05
times, 1.00 at the median, since most of those never reach the library.
The rows of other commands, which run Elixir, cargo or the generated
programs, moved between 0.974 and 1.031 times, the spread of any two
runs, and keep their baselines, as do the compiler's rows that moved 3
percent or less. The other 1,027 values, in 515 rows, took the values
that run measured, and one backstop rose from 120 to 180 seconds.

Fourteen rust-bytes rows of seven project checks fell by 97 to 339
bytes, where the stored library should have left the generated Rust as
it was. The table of modules a program reports as available, which a
program that can raise UndefinedFunctionError carries, had listed every
module loaded in the frontend's own VM: the frontend's, the standard
library's, and the elixir_compiler_N modules Elixir compiles to evaluate
code, whose number fell with the modules compiled. The table now lists
only the modules a node running the program could load, and the
storedStdlib check emits a program that carries it.

The Windows host check, which runs outside the build sandbox and in the
default configuration only, fell below its bounds the same way. Its
frontend rows went to 0.50 or 0.51 times their baselines, and the
instructions of the commands that ran the frontend to 0.59 to 0.75
times; those 24 values took what a verification of this change and the
two after it measured. The rows of the commands that `exn` refuses
before it runs the frontend measured 1.17 to 1.23 times their
baselines, 17,000 to 19,000 instructions more, as before this change:
the fixed startup cost of the parser linked into `exn` since 5131709b,
which the plan's item on these rows weighs. They keep their baselines.

One row of a passing check rose: stdlib-differential's
`elixir stdlib/struct_rename.exs frontend`, which compiles the
frontend's stdlib.exs, at 1.11 times its baseline in three
verifications. Counted outside the sandbox in the checks' environment
(two schedulers, `env -i`), 2.98 billion instructions became 3.25
billion at 1766d902, which made stdlib.exs compile parser.exs, and 3.32
billion with this change's larger stdlib.exs: 8.9 and 2.2 percent.

## The frontend's binary heap (2026-12-12)

The verification of the stored library at its stack's tip failed one
row: application-concurrent's emit counted 72.3 billion instructions in
both configurations against baselines of 95.7 billion, under the bound.
It was not the change: the default configuration's derivation counted
72.2 to 72.4 billion in 7 of 10 runs and 85.0 billion in the other 3,
and the stored library without the fix to the module table, above,
measured 84.4 to 85.2 billion in three runs. Outside the sandbox, 28
runs counted 78.3 to 78.9 billion, one mode, with the check's
environment, its PATH and Mix steps, and a work directory as long as
the sandbox's.

In the sandbox, with the frontend adding a trace of its main process's
collections, both modes made the same reductions (718.0 million) and
the same 13,350 or so collections in the VM, reclaiming the same 832
million words; under perf, the normal scheduler and the compiler did the
same work in both, and the extra 7.5 billion instructions were all on
the dirty CPU scheduler that runs large collections: full sweeps (+3.2
billion), sweeping the new heap (+2.7) and copying (+2.2). The main
process made 99 major collections in one mode and 107 in the other. The
runs matched until one that the binary heap set off: the process
collects when the binaries it refers to outgrow a binary heap whose size
the VM adjusts at each collection, and reading the stored library's BEAM
files, that heap had grown to 98,315 words in one traced run and 196,630
in another when the collection came, at 1.28 and 3.14 million words of
its 18.5 million word heap in use. The old generation was then sized
differently, and the high mode made seven extra full sweeps of 24 to 29
million words.

Starting the main process's binary heap at 16 million words, as its heap
(`frontend/main.exs`), removed the modes: 12 runs in the sandbox counted
71.12 to 71.27 billion, and three outside it 71.16 to 71.23 billion,
against 78.46 to 78.55 billion before, with peak resident memory 2.43
rather than 4.70 to 4.81 GB and wall time 17.4 to 18.0 rather than 20.1
to 20.5 s. The setting is a threshold, not an allocation, so a small
program's frontend is no larger.

The traces also showed Mix reloading the protocols it consolidates in the
order `File.ls` lists the consolidation directory
(`mix/tasks/compile.ex`), which varied between sandbox runs, so the
seven purges and the collections they force came in different orders.
Waiting for the VM's literal collector and collecting once after Mix
compiled made the runs agree past that point, but left the binary heap's
two modes; with the larger binary heap the order no longer changed the
count, and the frontend does not wait.

The emit's rows in `tests/work-budgets.tsv` still held its counts from
before the library was stored, which the 85 billion mode stayed within
and the 72 billion mode fell under. They now hold what a verification
with the larger binary heap measured: 70.81 billion instructions in the
default configuration and 70.83 billion in the safe one, and 717
million reductions in both, which the stored library had cut from 782
million.

## Programs whose threads interleave (2026-12-13)

The snippets check runs its parallel map program, which spawns a process
for each number it squares, with two worker threads (`EXN_WORKER_THREADS=2`)
for 1, 50 and 256 numbers. Its row for 256 passed in every verification
from 2026-12-10 to 12-13 but moved from -8% to +18.9% among them. Run 300
times quietly and 300 times beside four busy loops, that program counted
3.45 to 5.43 million instructions, a median of 3.94 million and a 99th
percentile of 5.0 to 5.2 million: 9 runs of 600 were above 1.25 times
the default configuration's baseline of 3.88 million and 13 above the
safe one's of 3.83 million, so about one verification in 28, which runs
both, would have failed for nothing. Load did not move the
spread. With one worker thread the same program counted 3,284,146 to
3,285,542 instructions in 100 runs: its own work is the same in every
run, and the spread is how the two workers take the 256 processes and
wake each other, which the timing of each run decides. The cases of 1
and 50 numbers spread by 5 and 13%.

One worker thread would make the count exact, but it runs another
scheduler (a current-thread runtime), so the two workers' work would go
unmeasured. Instead `run` takes `work_processes`, an odd count: it runs
the command in that many processes, one after another, requires each to
exit as wanted and print what the first printed, prints every count, and
takes their median as the row, as the shared profiling guidance does for
work that falls into modes. In the same 600 runs, the medians of 85
groups of seven kept within 0.94 to 1.08 times the baseline, and those
of 120 groups of five within 0.94 to 1.16. The program runs seven times
for each of its three rows; the baselines, already near the medians,
stay. A command run that way reports its instructions alone: a
frontend's reductions do not vary like this and are not taken from a
median. The work budget controls show that one outlier among three
processes passes, a median over the bound fails, an even count, a
process that prints other output and frontend work are refused.

## One worker on the multi-thread scheduler (2026-12-14)

The median of seven made a false failure rare, not impossible: no gate
on the count of two racing threads can be exact. The owner approved
(2026-12-13) gating the program's work on tokio's multi-thread scheduler
with one worker instead. The condition was that runs first show it
counts as tightly as one worker on the current-thread scheduler. The
two-worker runs stay as a check of their output, with their counts
printed, and out-of-order delivery gets a deterministic case.

`EXN_TEST_MULTI_THREAD_SCHEDULER`, a switch for tests only, keeps one
worker on the multi-thread scheduler
(`crates/exnative-cli/src/runtime/actor.rs`). In 100 runs each, the
program counted:
- within 0.063%, 0.046% and 0.028% for 1, 50 and 256 numbers, with one
  worker on the multi-thread scheduler;
- within 0.003% for 256 numbers with one worker on the current-thread
  scheduler;
- with a spread of 12.2% for 256 numbers with two workers.

The three rows now gate the multi-thread scheduler with one worker. Their
baselines took one run's values, 6 to 13% under the medians of two
workers, since one worker wakes no other thread.

A fourth run, `256 reversed`, maps with children that each reply only
once the child after it has. The replies arrive last first on any
scheduler, so the parent takes each one from behind the later ones. Its
7.8 million instructions, against 3.6 million in order, are the scans
past the waiting replies. Two new rows gate it and the reference VM's run
of it.

The two-worker runs remain, outside the budgets. With
`work_unbudgeted=1`, `run` runs a command in its odd number of processes,
requires each to exit as wanted and print what the first printed,
prints every count and records no row. Each of the four runs takes seven
processes with two workers, whose output must be Elixir's. The check's
other rows moved at most 1.7% and keep their baselines. With helpers that
ignore `work_unbudgeted`, the two-worker runs become rows the table lacks
and the check fails.

## The dirty signal handlers' polling (2026-12-13)

A verification of a parser change failed one m1 row: the frontend's
reductions in `exnative check` of a program whose macro raises (row 72)
were 2,701,334, against a baseline of 1,705,204. The change could not
reach that program, and the same run put duplicate-default's frontend
row 14% above its baseline, where the check before it had passed with
a frontend row 12% under its own. Outside the sandbox the same compiler
counted 1,731,002 to 1,737,950 in 80 runs, one after another and in
eight parallel lanes.

Pinned to one CPU, a copy of the frontend that also wrote each process's
reductions counted 1.4 to 9.6% more than its lowest run in 8 of 24 runs,
and showed where. The main process and the others counted the same in
every run, and all of the difference was in
`erts_dirty_process_signal_handler`: 250 to 320 reductions in the low
runs, 31,768 to 221,741 in the high ones. Without the handlers'
reductions the 24 runs agreed within 0.2%.

While a process runs on a dirty scheduler, as the frontend's main
process does to collect its heap (the VM collects there from 131,072
words of heap in use, erl_gc.c, and that process's young heap holds 16
million), the VM's handler processes take the signals sent to it. When the process holds its main lock,
`erts_internal:dirty_process_handle_signals/1` answers `more` ("try
again"), and after five tries the handler sends itself the request again
(OTP 28.5.0.8, erts_dirty_process_signal_handler.erl and
erl_proc_sig_queue.c). It polls for as long as the dirty work lasts,
which a loaded machine stretches, so its reductions count waiting, not
work.

The frontend now reports the VM's reductions less its handlers'
(`frontend/work.exs`), and raises when it finds no handler, so a VM whose
handlers start differently cannot count their polling unseen. Without
polling they count about 300 reductions a run, so no baseline moves. The
control, [tests/m1/frontend-work.exs](../../tests/m1/frontend-work.exs),
run by the m1 check, makes the handlers busy on demand: they take every
message they are sent, and after 100,000 to each the frontend's work must
have risen by what the sender did, 1.65 million reductions, and not by
the handlers' 1.3 to 1.5 million. A count without the subtraction rose
3.2 million and failed, as did a handler name that matched no process.
The instructions of the commands that run the frontend still include the
polling, since count-work counts every thread of a command: row 72's
failing run counted 5.3% more instructions than its baseline, inside
the bounds.

## Updating a baseline

A check whose work leaves its budget prints its measured rows in the
table's format: its own configuration's column measured, the other one's
kept from the table. Once the change in work is understood, an intended
cost or an improvement, its rows replace the check's rows in the table.
When both configurations of a check fail, each column comes from its own
configuration's rows.

Editing a test changes its rows even when its work stays the same. A row
belongs to the exact text of its command, shortened as the table shows
it, so a check fails when a command it measures is edited, added,
removed or reordered: the row's baseline belonged to other work, and
taking it over would let a changed command borrow another's numbers.
Such a failure says that the commands no longer match the rows, names
each row that differs with both commands, and prints the measured rows
to paste in. A changed row prints "-" for the other configuration, so a
check that runs in both (`NAME` and `preferSafe-NAME`) needs both built
to fill its two columns. Take the rows from `nix log` of the failed
derivation: the output of `nix build -L` turns their tabs into spaces.
The header of `tests/work-budgets.tsv` says the same for whoever opens
the table.

A baseline is one run. Before taking one, compare it with another run of
the same work, such as the other configuration's column for a reference
VM or a later verification: a value far from the rest, like the 111
billion above, leaves less of the bounds for ordinary spread.

The baselines are counts on Linux amd64, the platform that runs the
suite. Another platform retires other instructions for the same work and
would need its own baselines; a PLAN item covers keying them by platform
when one runs these checks. On another x86-64 processor, code that the C
library or the BEAM's JIT chooses by processor feature can move a count a
little, well inside the bounds. The counts are also those of the
sandbox's tools: run outside it, a check's commands find other programs
on the PATH, and the deadline controls' shell loop counted 29.5 billion
instructions under a locally built bash against 20.0 billion under the
sandbox's, each the same in two runs.

## Accepted changes

- **m1's startup rows, 2026-12-11, accepted by the owner.** Linking
  ExNative's parser into the compiler (5131709b) added a fixed cost to
  every run of the compiler: 16,900 to 20,600 instructions, 18,900 on
  average. It shows in the 25 m1 rows whose commands do little else
  (usage and help text, `exnative config`, checks that stop early), of
  80,000 to 200,000 instructions each, which rose 9 to 23 percent. The
  bare `exnative check` rose 22.7 percent, near the bound. The owner
  accepted the cost, and those 25 rows took the values of one run each of
  m1 and preferSafe-m1 at 8cbb9c39, whose two columns agree within 1
  percent. The other 84 rows, among them the compilations of billions of
  instructions, moved at most 2.7 percent and keep their baselines.
- **The portable and Windows startup rows, 2026-12-13, accepted by the
  owner.** The same cost shows in the rows of two more checks whose
  commands stop at their arguments and start no frontend. Portable-builds
  row 39 (`exn check hello.ex --native --diagnostics json` from the
  portable toolchain) was 14.3 and 14.7 percent over in its two
  configurations. The Windows host check's 14 such rows (`exn build` and
  `exn run` of cross-target.ex with options it refuses or reports) were
  17.5 to 22.0 percent over. The owner accepted the cost and kept the
  1.25 bound. Those 15 rows took the values of one run each of the Windows
  host check, portable-builds and preferSafe-portable-builds at 83497930.
  The two portable columns agree exactly (145,058 instructions). The other
  rows of both checks moved at most 2.3 percent and keep their baselines.

## The flake's own timeouts (audit, 2026-12-10)

The flake's derivations call `timeout` outside `run` 465 times: 459 at
120 s, mostly around reference VMs and generated programs; three at 60 s
around `cargo test`; 10 minutes around the deadline controls; and 720 s
around an emulated arm64 system, whose package check the suite does not
build. A command takes no longer than its derivation, so the build time
of each of the 289 derivations in the checks' closure that hold such a
call bounds its commands: 279 took under 12 s in their last build, which
leaves each of their calls ten times its time or more. In the other ten,
each call was timed alone at load 44 to 105, except the mailbox check's
compiles, which its sandbox log times:

- unicode-normalization's batch of string inputs took 19.5 s of its
  120, six times;
- unicode-emoji-grapheme's batch of reference VMs took 10.8 s of its
  120, eleven times, and less under more load;
- the mailbox check's three `cargo test` runs compiled in 5.4 to 7.4 s
  of their 60, eight to eleven times;
- the rest took at most 3 s of 120, and the deadline controls about 30 s
  of their 10 minutes.

Those three now run under
[progress-limit.sh](../../tests/progress-limit.sh), which gives a
command outside `run` the same limits: 60 s without CPU, and a backstop
of at least ten times its time (2 minutes, or 4 for the normalization
batch), each with the report of its processes. Its controls are in
[tests/m1/deadline.sh](../../tests/m1/deadline.sh). The rest keep their
timeouts, which are backstops in effect.

## The scripts' timeouts (audit, 2026-12-11)

The audit above counted the calls written in `flake.nix`. The scripts
the derivations and host checks run hold more, and two ran out under
load while their commands were healthy: each build under wine in
[check-windows-host.sh](../../tests/m1/check-windows-host.sh) at its
120 s (2026-12-10), and the release build of the first program in the
ARM64 SDK host check, compiled under qemu-user, at its 240 s
(2026-12-11, load near 180). Each call was classed by how long its
command takes:

- Builds and slow starts now run under
  [progress-limit.sh](../../tests/progress-limit.sh), with a backstop
  of 20 minutes, an hour under qemu, or 10 minutes around programs that
  only start: every command of the three SDK host checks
  ([ARM64](../../tests/m1/sdk-arm64-host.sh),
  [musl](../../tests/m1/sdk-host.sh) and the builds of
  [GNU](../../tests/m1/sdk-gnu-host.sh)), of the deployment
  [host check](../../tests/m1/host.sh), every command under wine in the
  Windows check, and the release in the Phoenix
  [release smoke](../../tests/phoenix/release-smoke.sh), whose wait for
  its port now ends when the release does. Each host check prints its
  commands' wall times at the end; the Windows check writes them to
  `command-seconds.tsv` in its evidence. In a focused run the longest
  were 63 s for a GNU build at a load of 145, 52 s for a musl build at
  53, and 225 s for the ARM64 actor's release build at 23.
- Two waits lost what they covered instead. The host check's 120 s for
  a worker program's first line covered the build of the first
  `exn run` of an actor program, which a plain run now does
  beforehand. `wineserver -w` waits on the server's exit timer and its
  own process does no work, which the idle limit would read as a hang,
  so it keeps a plain backstop, raised from 45 s to 5 minutes.
- The rest are many times their commands' time: m8's 30 s around runs
  of the BEAM oracle (0.5 to 1.1 s at load 136), ten-minute backstops
  around small programs (m0, m4, networking), 10 s for a loopback HTTP
  reply, 20 s around the suite runner's stubbed `./test` and around runs
  of the GNU SDK's built programs, and `pg_ctl`'s 30 s for a fresh
  PostgreSQL cluster. The 600 s around the emulated ARM64 Windows guest
  is in a check the suite does not build.

The idle limit sees through the SDK checks' sandboxes: a control ran it
around a bwrap sandbox with its own PID namespace, where an 8-second
busy loop under a 3-second idle limit finished, and an idle `sleep` was
stopped after 3 s with a report naming its bwrap and sleep processes,
leaving nothing running.

It did not see the programs wine starts (2026-12-12). Preparing the push
evidence of a verified commit, the Windows SDK check's build of an actor
program under wine was stopped for "no CPU for 60 s" at load 115, with
memory pressure near 30 percent, while its Rust compiled: the report
named only `exn.exe`, reading a pipe. The same check had passed in the
commit's verification an hour before. Wine forks twice to start a
program, so `cargo.exe` and every `rustc.exe` it ran had left the
command's tree for the nearest subreaper (the sandbox's first process),
and the idle limit, which counted the CPU of the tree, saw none of
theirs. A healthy build failed whenever the compiler worked for a minute
without output reaching `exn.exe`, which a busy host makes likely. A run
of `wine cmd /c ping` with the check's wine showed it: `cmd.exe` and
`ping` had the subreaper as their parent and kept the command's process
group and session.

The command already has a process group of its own, which the stop
kills, so the idle limit now counts the group's processes too: each
second it walks the command's tree and the group's processes found
outside it, and only when those used no CPU does it pass over `/proc`
for more of the group, which costs about half a second of CPU on a host
of 3,400 processes and little in a sandbox. A process it finds counts as
progress once, when found, and the stop's report lists the group's
processes with the tree. Two controls in
[tests/m1/deadline.sh](../../tests/m1/deadline.sh) hold it, through
`run` and through `progress-limit.sh`: a command that only waits for an
orphan that does six fixed amounts of work a second apart runs past a
3-second idle limit, which the earlier limit stopped after 4 s, and a command whose orphan waits too is
stopped at the idle limit with the orphan in its report, which the
earlier report left out.

### Direct compilation of the bound rescue list

The instruction row after `NativeBoundRescueList.unadmitted/0` measures
a native program which prints `body`, divides nine by zero and prints the
rescued arithmetic error. Its entry, two callees and main function have
byte-identical generated Rust in both builds. The independent compiler
includes 246 module names for undefined function errors here. The earlier
build included 1,759 names from the VM code path. The executable also
drops an unused list implementation.

Three Linux AMD64 runs of the original executable counted 70,823 to 70,867
instructions in the default configuration and 70,822 to 70,866 in the safe
configuration. Direct compilation gave 49,786 to 49,820 and 49,785 to
49,820 respectively. Each run checked both stdout lines and empty stderr.
The first reading in each configuration sets the new row. The comparison
against Elixir and both budget bounds remain in force.

### Compiling the fallback validator's VM wrapper

The first row of `stdlib-differential` runs `stdlib/struct_rename.exs`.
It compiles the stdlib loader and the loader's sibling modules, including
`parser.exs`. Its result after the fallback check was 19.46% above the
historical 3,024,906,528 instruction baseline.

To separate the cost of the wrapper from the earlier changes above,
run the checked `struct_rename.exs` fixture with the pinned VM and the
instruction counter. Use an empty environment with the test's scheduler
settings and a separate working directory per run. Require the URI
struct preservation message every time. The Linux AMD64 counts were

| Frontend sources | Run 1 | Run 2 |
| --- | ---: | ---: |
| Before the policy | 3,335,726,300 | 3,333,015,733 |
| Replace only parser.exs | 3,620,548,517 | 3,625,446,428 |
| Complete policy | 3,592,817,112 | 3,587,767,038 |

The new wrapper includes Mix project discovery and checks for cached
sources. Compiling it accounts for the increase even though this test
does not run Mix. The independent compiler has no such wrapper in its
build. Keep the existing instruction limit on the differential check.

### Sharing diagnostic code and fixing worker counts

An uncaught actor function clause failure needs the same argument
values and attempted clauses as a native failure. In the Logger startup
example with the default handler disabled, generating argument formatting
at each of 28 sites grew the Rust source from 1,242,981 to 1,467,061
bytes. The Rust build retired 107,100,650,054 instructions, above its
61,813,948,117 baseline and the 25% allowance.

The emitter now generates one formatter per requested composite layout,
including nested layouts. The same program takes 1,142,192 source bytes.
Its Rust build retired 32,964,116,911 instructions by default and
33,013,206,015 with the safe preference. The program still agrees with
the OTP lifecycle output with one, two and four workers. The independent
Erlang comparison checks the uncaught argument report on both targets.

Seven project measurements also depended on the builder's CPU count.
With no worker setting the actor runtime uses available parallelism.
To isolate the effect, run the program from the caught stacktrace
project check with each worker count set explicitly, without rebuilding
between launches. All runs reproduced BEAM's source frames. The Linux
AMD64 instruction counts were

| Workers | Default | Prefer safe |
| ---: | ---: | ---: |
| 2 | 7,682,050 | 7,775,154 |
| 16 | 8,965,326 | 9,047,247 |
| 128 | 46,879,881 | 46,496,983 |

The two-worker measurements now specify that count at launch in the
stacktrace, metadata, environment, environment snapshot, exception and
Logger export checks. Native launches still use only the unavailable
PATH. Other worker configurations and the runtime default are unchanged.

The largest reduction was in the native primary Logger configuration
check. Its Rust compilation retired 23,456,474,205 instructions against
the default baseline of 1,041,128,979,225. The corresponding safe counts
were 23,444,976,097 and 1,041,339,614,303. The source in the check shrank
from a baseline of 5,378,736 bytes to 1,252,867. A separate before and
after comparison of generated source found the same set of reachable
functions, with 95 occurrences of `inspect_sequence(` in place of 25,061.
The primary Logger comparison still checks every output against the VM
for both targets at one, two and four workers. The budgets retain the
same two-sided factor of 1.25.

### Compilation from project source, 2026-12-17

The 59 standalone project scripts exercised 77 compiler invocations.
On Linux AMD64 the default instruction total for those commands fell
from 484,047,326,879 to 278,193,113,218. The safe build went from
484,062,690,626 to 278,192,230,660. A first Rust implementation consumed
935 billion instructions in the default build. Profiling identified
repeated reconstruction of the complete definition table during library
expansion. Sharing the table removed that repeated work.

Another 21 project scripts exercised 33 compiler calls. Their totals fell
from 378,269,914,358 to 118,325,900,963 in the default build and from
378,193,520,562 to 118,326,483,058 in the safe build. Both profiles passed
the command, generated source size and work checks. These measurements
exclude Cargo, program execution and separate reference commands.

The shell command labels are unchanged for ordinary compiler
calls. A Rust-only compilation produces no frontend VM reduction count.
Only explicit Mix controls still report one. The acceptance bounds and
existing wall-clock backstops remain unchanged.

### StringIO callback requests

The scanner comparison grew from 19 to 29 observations. On the same
compiler the prior fixture passed both profiles with the original
budgets. Adding the ten observations took emit from about 5.015 to
5.228 billion instructions. The three program runs now take 12.86 to
13.35 million instructions each. Record the measured counts from both
profiles for those four commands. Keep the existing compiler, generated
byte count, reference, backstop and threshold checks.

The initial implementation of mixed batches generated 171 versions
of the recursive helper in a nested output probe. Joining accumulator
types before recurring reduced that to ten in the same probe. The
device fixture keeps mixed batches alongside other writes and reads.
Its generated main source dropped from 2,919,420 bytes to 1,495,365
bytes and both profiles pass its original budgets.

### Windows application cross-builds from Linux

The Windows host check uses the packaged Linux AMD64 compiler. It
sets the Elixir, frontend and parser overrides to unavailable paths.
The Wine comparison runs pinned Elixir separately. This checks debug
and release Windows executables for AMD64 and ARM64, including PE
headers and imports. Only the AMD64 executable runs under Wine.

The check still measures all 33 commands. Twelve of the 26 development
compiler commands previously reported BEAM reductions as well as
instructions. The new compiler handles those commands in Rust. Their
combined instruction count fell from the previous table's 61,478,509,973
to 45,930,234,112 on Linux AMD64. The remaining 14 commands reject
invalid options before reading source. Their total rose from 1,551,594
to 2,585,318.

To isolate the startup cost, run both compiler binaries with an empty
command path and compare `--about` with a rejected actor cross-build.
Three runs of the old binary retired 102,097 to 103,241 instructions
for `--about` and 123,014 for the rejection. The packaged compiler
retired 168,851 to 169,317 and 189,678 to 190,821 respectively. The
increase is already present at startup. Both emitted the same JSON
diagnostic for the rejection.

The first of three complete measurements sets the 26 new instruction
baselines. All three checked the same commands and reported instruction
counts within 5% of the first. The bounds, seven other instruction
baselines and original hang backstop are unchanged.
