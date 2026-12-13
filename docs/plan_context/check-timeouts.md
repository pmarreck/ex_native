# Check timeouts

## 2026-12-02 actor networking rejection under CPU pressure

The default networking check's full `passive-tcp.ex` native-target
rejection exceeded its 30-second watchdog during `./test`. The report
showed the compiler waiting on the frontend pipes, two runnable BEAM
scheduler threads, load 142.46, and 51.65 percent CPU pressure over the
previous ten seconds. The exact failed compiler and fixture still issued
the expected `EXN-TARGET` diagnostic in 3.21 seconds in isolation.

The single-file entrypoint eagerly loaded the Mix project and Erlang
translation frontend before the exchange selected single-file mode. It
now loads only the standard library frontend in that mode. Interleaved
checks on two fixed CPUs took 2.83 to 2.85 seconds before the change and
2.23 to 2.24 seconds after it, with byte-identical diagnostics. In a
separate controlled test, putting the compiler and its frontend under 11
percent of one CPU reproduced exit 124 on the old path. The new path
returned exit 1 and the same diagnostic in 28.09 seconds with the same
watchdog. The watchdog ran outside the resource cap.

The M1 exchange test poisons the project loader in an isolated copy and
requires two byte-identical single-file frames. All Elixir helpers come
from the directory selected for that invocation, so the isolated check
loads each module once. The old entrypoint hits the poison. Both
networking comparisons and all 74 Nix and five host checks passed in the
corrected `./test` run in 575 seconds. The networking comparison and
negative cases use the original fixtures and deadlines. Raw evidence is under
`docs/local/20261202-supervised-otp/networking-deadline/`.

## 2026-11-28: preferSafe-projectLoading, env-unknown-app

During a local `./test` of the runtime optimization branch, rebased onto r428,
the prefer-safe configuration's project check failed:

```
ExNative project check failed: expected exit 1, got 124 from exnative check
/build/exnative-project-.../env-unknown-app --native --diagnostics json
```

The command printed nothing on stdout or stderr before its 90 s deadline.
Its default-configuration twin passed in the same run, and `exnative check` is
analysis only, so the safe/unsafe runtime choice cannot affect it.

Evidence gathered:

- 60 direct runs of the same command with the same compiler (exit 1, no
  anomaly), about 3.5 s each, while the machine was under the same load.
- A full rerun of the failed derivation passed (600 s).
- When the check failed, the machine was shared with other projects' Zig and
  Node test suites and a file indexer, with 25 to 27 of 31 GB of swap in use,
  ZFS's cache at 48 GB, and IO pressure "full" at 14 to 22 percent, meaning
  all non-idle tasks were stalled on IO that share of the time. Concurrently,
  r428's exact-commit checks and debug compiler builds were running.
- The frontend runs through `Command::output()`, which closes stdin and
  drains stdout and stderr concurrently. The compiler reports their contents
  only after the frontend exits, so empty logs cannot locate the stall.

Not established: where the 90 s went. GNU timeout signaled the whole process
group, so nothing recorded the processes' states.

Response: `tests/cli-helpers.sh` now runs each command under a wrapper that
timeout signals alone (`--foreground`). Before ending the command's
processes, the wrapper prints the process tree with start identities, and
each thread's scheduling state, kernel wait channel, CPU ticks and major page
faults. It also records machine load and pressure. The threads' wait channels
can locate the wait within a process. A single snapshot supplies accumulated
counters and a point-in-time state, so it cannot establish how long a thread
held that state or prove deadlock.

On 2026-11-30, syscall tracing showed the compiler worker polling the
frontend pipes while the main thread waited on a futex. Both the current
and reconstructed historical compilers reported the expected `EXN-CALL`
for an isolated copy of the fixture. The historical reconstruction used the
recorded runtime optimization source with its pinned Elixir and OTP. The
original failed derivation was unavailable and the reconstructed build had a
different derivation path.

A controlled stall held ExNative's frontend at a private FIFO. The old
watchdog reported only the main thread's wait channel and a thread count.
The revised watchdog showed the main thread's futex, the compiler worker's
pipe poll and the frontend's FIFO wait. The M1 regression signals the
watchdog after the frontend announces readiness and verifies that the
snapshot identifies both processes and the compiler worker. The synthetic
stall establishes the diagnostic distinction without reproducing the
historical incident.

On 2026-11-30, the owner deferred active investigation. The PLAN item stays
open until the cause is understood and addressed, with verification that
distinguishes the faulty behavior from the correction.
Passing reruns can describe an observed rate; they cannot explain or close an
intermittent failure. Do not normalize this incident with retries, longer
deadlines, skips or weaker assertions.

## 2026-12-01 runtime configuration build deadline

The default project-loading environment check timed out in Cargo while
building `env-runtime-entry`. The snapshot showed `rustc` accumulating
about 85 seconds of CPU before the 90-second deadline. The generated native
source was 1.56 MB. Explicit and inferred entry selection produced identical
Rust, manifests and lockfiles in the reconstruction.

Compiling that generated program with optimization level 1 and LTO off
took 65 seconds. Disabling LLVM optimization as well took 18 seconds, and
both binaries returned the same expected output. The fixture uses the
latter flags for both entry paths. It compiles, links and runs each
generated package and compares the runtime configuration with Mix.
Other suite checks use the shipping optimization profiles.

Both project-loading configurations passed with the revised build flags.
The full `./test` passed all 74 declared Nix checks and five host checks
in 11m12s with the original deadline.

Later on 2026-12-01, the owner set an interim five-minute deadline for Cargo builds
in the project-loading checks. `tests/project/common.sh` applies it only
while building a generated package. Compiler checks, Mix commands, and
execution of generated programs in those fixtures use 90 seconds. The
shared watchdog records a process snapshot when either limit expires.
An isolated control observed `5m` for the build and `90s` for the next
command. The default and prefer-safe project-loading checks both passed.

## 2026-12-02 Erlang project loading with an inferred entry

Both configurations of the List conversion suite reached the 90-second
deadline while emitting Rust for the Erlang dependency fixture. The
watchdog showed the Rust driver waiting on BEAM and a BEAM dirty CPU
scheduler with more than 60 seconds of CPU time.

The frontend used all 53 root functions to discover dependencies when
the caller omitted `--entry`. The walk examined 11,024 definitions
over 16 waves and loaded libraries used only by other entry points. The
compiler later selected the one public `main/0`. Instrumented runs of
the old inferred path took 61 and 80 seconds. The latter used r468,
before the List conversions. An isolated syscall trace of the staged
compiler took 83 seconds.

The frontend now identifies the single public `main/0` in the root
applications before capture. The runtime configuration loader and
application callbacks remain roots. An inferred entry and the same
explicit entry each walked 16 definitions in one wave and finished in
about three seconds. Their reachability reports, Cargo files, and
generated Rust matched after normalizing the two fixture paths.

The Erlang project test requires capture to include the dependency
`:erl_helper` and exclude `GenServer`, which unrelated project functions
reference. This assertion fails with the old frontend and passes with
early entry inference. The check keeps its 90-second deadline. Local
traces and the old failure logs are in
`docs/local/20261201-collection-milestone/timeout-erlang-project`.

The corrected r469 stage passed both project-loading configurations
and the full `./test`. The Erlang sections finished in 110 and 109
seconds, including the native programs, BEAM comparisons, and
generated Cargo builds.

## 2026-12-02 native capture through OTP process services

The next collection suite hit the 90-second deadline while emitting
Rust for `EnvEntrypoint.main/0` and while checking the expected actor-only
diagnostic for `NeedsActors.start_server/0`. The Rust compiler worker
used fewer than three CPU seconds before the watchdog fired. The slow
work was in the frontend before any Cargo build.

The environment loader captured 4,177 reachable library definitions in
16 waves, including the application controller and distribution. The
small actor-rejection fixture reached about 4,000 library definitions.
It also spent 23 seconds repeatedly scanning the lowered definitions to
select native helpers. Native analysis already recognized the process
services and either adapted them or diagnosed that they required the
actor target.

The frontend now uses the selected target when asking the compiler
where to stop following library calls and named function captures. It
indexes helper references in one walk. In isolated integrated runs the
environment fixture went from 46.0 to 7.3 seconds and the actor rejection
from 64.4 to 3.8 seconds. The generated environment Rust matched after
normalizing absolute paths, and the actor diagnostic matched exactly.

Both project fixtures now assert which entry modules capture keeps and
which OTP modules it skips. The assertions fail with the previous
compiler and pass with the corrected capture, independently of elapsed
time. The deadline stays at 90 seconds. Local evidence is under
`docs/local/20261201-collection-milestone/project-loader-r474-timeouts`.

## 2026-12-02 live timer differential

The same suite compared successful cancellations of two live timers
and observed 60,000 and 59,999 milliseconds. Both outcomes were valid
because the calls ran at different times. The timer probes now schedule
each fresh timer at a known monotonic deadline. A successful read or
cancellation is comparable only after its integer falls within the
interval implied by time samples around that operation. OTP rounds the
remaining time down, so a fractional millisecond before the rounded
end sample adjusts the lower bound by one. An invalid observation
fails even if both sides return it. Fixed-clock tests exercise both
valid endpoints, including that rounding, and reject values outside the
interval. Other results and outputs retain their existing comparisons.

The standalone standard-library differential passed its positive suite
and mutation controls. The final full `./test` passed both Nix
configurations and all five host checks in 10m19s, including both
project capture regressions and the fixed-clock timer control.

## 2026-12-03 cold Erlang project exception fixture

The 179-check file metadata suite failed after 30m35s on staged tree
`479dc7168c6d2c32bd81e13f5c1a4f45376ec148` based on `a79745c`.
The prefer-safe exception check hit its 90-second deadline emitting
Rust for `Raising.built/0` in the cold Erlang dependency fixture.
BEAM had used about 1.6 CPU seconds and its scheduler threads were
waiting. No major page faults were reported for the compiler processes.
The other preference and all five host checks passed.

The failing compiler and its last full-green counterpart emit identical
Rust, Cargo files, and entry reachability for a successful cold run in
the same preference. A traced cold host run finished in seven seconds.
Four groups of diagnostic Nix builds completed 270 cold compiles without
recurrence. The full exception assertions also passed under both
preferences with process tracing and with failure-time-only crash capture.

The isolated crash capture control verified exit 124 and preserved a
complete BEAM shutdown dump identifying the waiting process. The warmed
and cold diagnostic suites kept all assertions and both 90-second
exception deadlines. They each passed all 179 Nix checks and five host
checks in 8m53s and 21m38s, respectively. The staged metadata paths also
match pinned BEAM in the focused Linux checks and in two Windows time
zones under Wine. The original timeout remains unexplained.

The cold `Raising.built/0` command now opts into a BEAM stack snapshot
when the same deadline fires. The watchdog uses an isolated crash dump
path, checks the VM's ancestry, start identity, and environment, and
reports bounded stack information before the existing failure cleanup
finishes. The M1 control triggers the watchdog only after BEAM announces
that its stack is waiting. It requires exit 124 and the waiting stack
in the report. This preserves evidence for diagnosing a recurrence.
[Local evidence](../local/elixir-stdlib-prerequisites/raising-build-watchdog/)

Two concurrent frontend VMs sharing a temporary directory reproduced
an adapter-query file collision. Their VM-local counters gave them the
same pathname. After the first compiler finished, the second got a
source error because its query file was gone. The frontend now includes
the OS process ID, acquires files exclusively, and removes them after
both successful and failed queries. The project check verifies query
ownership and cleanup on both outcomes. The timed-out Nix fixture used
its own temporary directory, and its timeout remains unexplained.

The real compiler watchdog was also exercised by holding the cold
`Raising.built/0` fixture in `Process.sleep/1` during Mix compilation.
After BEAM confirmed that it was waiting, the control signaled the
watchdog. The watchdog reported the waiting stack and a complete dump,
preserved exit 124, and produced no generated Rust.

The exact staged file metadata tree passed all 179 Nix checks and five
host checks in 31m09s with both reliability changes. Its default
exception check built fresh in 113 seconds for the full check. The
prefer-safe exception check used the same Nix output as the preceding
focused run, which built that check in 116 seconds. The individual
compiler commands retained their 90-second deadline. Both metadata
preferences matched pinned BEAM on 1,181 POSIX time results and 173
file metadata results in each of two time zones. The metadata patch
remains staged while the original incident stays open.

A separate Nix sandbox exercised the original failed compiler and cold
fixture with the same 90-second deadline. Twelve samples each used the
original VM options, one scheduler, balanced schedulers, two I/O poll
threads and pollsets, four schedulers with four poll threads and pollsets,
or one dirty I/O scheduler and one async thread. All 72 finished in three
to four seconds and produced byte-identical Rust source, Cargo manifests,
and lockfiles. The controlled changes did not reproduce the stall.
[Matrix evidence](../local/elixir-stdlib-prerequisites/raising-build-watchdog/scheduler-matrix.samples.tsv)

The original timeout recorded BEAM's final I/O poll thread as PID 115
and the sandbox PID allocator at 117. In four separate traced Nix
sandboxes, the next two IDs after that thread went to `inet_gethost`
and its worker, which both exited. The first adapter query consistently
used the third ID after the thread. The original snapshot therefore
points to a stall before the first adapter process started.
[PID traces](../local/elixir-stdlib-prerequisites/raising-build-watchdog/pid-budget-probe.summary.tsv) [Linux PID allocator field](https://github.com/torvalds/linux/blob/master/fs/proc/loadavg.c)

The first CPU phase probe overrode `EXN_FRONTEND` with the source
directory used by the test's direct Elixir commands. The failing compiler
uses the Nix-built frontend in its embedded `EXN_FRONTEND` setting. Its
first loader reads `load_bootstrap.exs` and loads eleven precompiled BEAM
modules, including `Bindings`, `Closures`, and `EnumerableDelegates`.
The exact compiler derivation and all four PID traces confirm this path.
The prior timing that associated 158 ticks with those helper source
files applies to the source frontend override. The original stall
requires calibration against the packaged frontend.
[Nix bootstrap builder](../../nix/compile-frontend.exs)

The precompiled-helper experiment demonstrates an alternative for the
source frontend. It bypassed a controlled source-loading wait and
produced identical Rust and Cargo files. Its 110-second prefer-safe
exception check still entered the packaged bootstrap on the first
loader and therefore cannot establish that the test avoided packaged
startup. The 90-second deadline applies throughout the investigation.
[Source-mode controls](../local/elixir-stdlib-prerequisites/raising-build-watchdog/precompiled-startup-watchdog-control.summary.tsv)

In four corrected runs using the packaged frontend, `EnumerableDelegates`
was loaded by 58 CPU ticks and the Mix compile call began at 131–146.
The root Erlang compiler returned at 144–164 ticks and the root Elixir
compiler returned at 181–210. The original 158-tick snapshot therefore
points toward early Mix compilation. The four controls generated the
same Rust and Cargo files as the unmodified compiler.
[Packaged phase measurements](../local/elixir-stdlib-prerequisites/raising-build-watchdog/phase-cpu-packaged-mix.summary.tsv)

Four separate packaged runs traced the bootstrap loader, verification,
and Mix compile tasks under different scheduler policies. All loaded
eleven BEAM modules and made seven Mix lock calls from the main process
against one build path. Each completed without entering the lock wait.
The actual waiting process in the original run is still unknown.
[Mix trace summary](../local/elixir-stdlib-prerequisites/raising-build-watchdog/startup-verifier-trace-mix.summary.tsv)

The Erlang path dependency trace distinguished source scanning from
bytecode generation. Each used a separate BEAM worker, and both
returned before the fixture proceeded. Four cold runs with normal Mix
locking and four with the lock disabled for diagnosis produced the
same Rust and Cargo files as the unmodified control. All retained the
90-second watchdog. None entered a lock wait or reproduced the
original stall. [Path dependency trace](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-dependency-lock-probe.summary.tsv)

A follow-up trace sampled the BEAM CPU counter when it observed the
dependency scanner and compiler calls. Across eight cold runs, scanning
began at 154–172 ticks, bytecode compilation returned at 157–176, and
the root Elixir compiler began at 162–181. The observer sampled each of
these events within 1.9 ms of the VM trace timestamp. With normal Mix
locking, the corresponding ranges were 163–172, 166–176, and 171–181.
The timings overlap or approach the original 158-tick point around the
dependency work. Trace overhead and run-to-run variation limit the
precision of that inference. The runs emitted identical artifacts, and
the missing failure-time stack remains the evidence needed to locate
the original wait. [Compiler event and CPU samples](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-dependency-cpu-probe.summary.tsv)

The next trace joined the task-stream messages by worker PID, stream
reference, and item ordinal. All eight cold runs showed both Erlang
workers receiving their work, sending results that reached the Mix
caller, and triggering normal exits that the stream monitor relayed.
The caller stopped each stream monitor and received its normal exit.
The scanner's full handoff took 5.7–8.6 ms and the compiler's took
16.5–20.0 ms. After the worker sent its result, the monitor's exit
reached the caller within 90 microseconds in all 16 handoffs. All eight
runs retained the 90-second deadline and emitted the same Rust and
Cargo files as the uninstrumented control. Removing the recorded
result-receive event made the trace checker fail. The original stall
did not recur, so these traces show how the handoffs complete in
successful runs while the original wait remains unexplained.
[Task stream trace summary](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-task-protocol-probe.summary.tsv)

A Nix experiment kept the failing compiler and bundled frontend as
inputs and added a separate precompiled layer for its Mix project
loader. Loading that layer removed eight frontend module verification
passes before Mix ran. User and dependency compilation still ran in
Mix. In paired traces, the first Erlang dependency compiler began at
83 BEAM CPU ticks with the layer and at 164 with the original frontend.
Six fresh runs per configuration had median wall times of 2.62 and
3.35 seconds respectively. Each emitted the same Rust and Cargo files.
The full exception fixture passed in 99 seconds for the experimental
layer, including its native and actor checks, with the existing
90-second limit on each frontend command. The layer is a diagnostic
prototype. It removes a startup path from the experiment, and the
cause of the original stall remains unverified.
[Paired startup measurements](../local/elixir-stdlib-prerequisites/raising-build-watchdog/precompiled-project-layer-comparison.summary.tsv) [Exception fixture output](../local/elixir-stdlib-prerequisites/raising-build-watchdog/precompiled-project-layer-full-exceptions.output/)

A host comparison used the same Nix-built compiler and byte-checked
fixture with the watchdog outside its CPU quota. With no added quota it
emitted Rust in 2.86 seconds. At eight percent of one CPU it finished in
60.87 seconds with identical Rust and Cargo files. At two percent it hit
the 90-second deadline with 173 BEAM CPU ticks. One scheduler was runnable
and its stack was checking the frontend's `Project` module. The original
snapshot had 158 BEAM CPU ticks and both schedulers were sleeping. The
forced timeout reproduces the deadline exit and a similar CPU count
while showing a different scheduler state. The original cause remains
open. [CPU quota comparison](../local/elixir-stdlib-prerequisites/raising-build-watchdog/cold-quota-native-2pct/)

The two-percent control also produced a crash dump with usable stacks
and no closing marker. The watchdog now reports incomplete dumps
explicitly. The M1 regression exercises both a complete dump with the
waiting stack and a deliberately truncated dump from a live BEAM VM.
Both still require exit 124. Running that fixture with the previous
helper fails on the missing incomplete-dump report. Repeating the
two-percent quota control with the updated helper produced exit 124
and the incomplete-dump report from the actual cold compiler command.
The full suite passed all 175 Nix checks and five host checks in 9m41s.
The two exception fixtures finished in 115 and 116 seconds and kept
their per-command deadlines.
[Complete and truncated dump check](../local/elixir-stdlib-prerequisites/raising-build-watchdog/incomplete-dump-control-exact-previous.output/) [Quota comparison summary](../local/elixir-stdlib-prerequisites/raising-build-watchdog/cold-quota-comparison.summary.tsv)

The exact staged file metadata tree, including the updated watchdog,
passed all 179 Nix checks and five host checks in 9m32s. Both exception
fixtures finished in 113 seconds. This establishes that the diagnostic
change integrates with the staged metadata work. The original timeout
remains unexplained.
[Combined suite receipt](../local/elixir-stdlib-prerequisites/raising-build-watchdog/milestone-metadata-with-complete-and-partial-dump-checks.log)

An external sampler and process trace placed the normal hostname
resolver's exit at 26–37 BEAM CPU ticks in four sandbox runs. The
helper lived for 4.2–5.2 ms. Providing an explicit domain in a private
`inetrc` bypassed that helper in four additional runs. All eight used
the original compiler and emitted identical Rust and Cargo files.
The original 158-tick snapshot falls well beyond the observed resolver
phase. This narrows the investigation to later startup behavior.
[Resolver measurements](../local/elixir-stdlib-prerequisites/raising-build-watchdog/resolver-stage-all-thread-children.summary.tsv)

The Nix frontend builder precompiles the eight project-loader
modules in a separate layer and loads that layer only for Mix projects.
In an isolated copy with the project helper source files deliberately
poisoned, the previous package failed and the new package emitted
byte-identical Rust and Cargo files to the original clean run. A second
control poisoned the project entry in the new package and verified
that single-file compilation still emitted identical artifacts.
With a five-percent quota on one CPU, the original cold compiler hit
the same 90-second deadline and the new package finished in 74.42
seconds. The earlier prototype also passed at five percent, while both
builds hit the deadline at four percent. These controls verify a
reduction in startup work under CPU pressure. The original incident
remains open.
The full suite passed all 175 Nix checks and five host checks in 23m13s.
The complete cold exception fixtures finished in 102 and 100 seconds
with the existing per-command deadlines.
[Packaged frontend regression](../local/elixir-stdlib-prerequisites/raising-build-watchdog/canonical-project-frontend-check.output/) [Packaged quota control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/cold-quota-packaged-precompiled/) [Full suite receipt](../local/elixir-stdlib-prerequisites/raising-build-watchdog/canonical-precompiled-project-frontend-full.log)

A separate pinned BEAM process held the fixture's real Mix build lock
while the original compiler opened the same project. Releasing the lock
after the compiler reached `Mix.Sync.Lock.await_close/1` let it emit
identical Rust and Cargo files to an uncontended build. In the held
control, a trace confirmed entry to `await_close/1` before the test
signaled the watchdog. The diagnostic preserved exit 124 and a complete
dump with that stack. Both schedulers were asleep at 147 BEAM CPU ticks,
which is similar to the original snapshot at 158. The controlled wait
had an independently verified lock holder. The original fixture started
from a fresh temporary directory and its saved evidence identifies no
holder. CPU ticks and kernel thread states alone cannot distinguish this
wait from an unrelated parked BEAM task.
Leaving the holder in place for a separate run let the 90-second timer
fire naturally. It again returned exit 124 and captured
`Mix.Sync.Lock.await_close/1`, with both schedulers asleep at 148 CPU
ticks.
[Mix lock wait controls](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-wait-retained-trace.output/) [Full-deadline control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-full-deadline.output/)

The watchdog summary also records each process's initial call, spawning
process, mailbox length, and monitor or link relationships. These fields
let a future capture tie a waiting stack to a specific worker and show
whether messages were queued. The summary excludes message contents and
caps the additional fields separately from stack lines. The M1 check
uses a registered process with one queued message and a live monitor.
The previous helper fails this assertion and the updated helper passes
it with both the complete and truncated dump controls intact. The real
Mix lock fixture also preserved exit 124 and its lock stack at the same
90-second deadline with the richer summary.
All 175 Nix checks and five host checks passed in 9m15s. The two cold
exception fixtures finished in 102 and 101 seconds.
[M1 negative control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-process-state-before.output/) [Real Mix lock snapshot](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-process-state-mix-lock.output/) [Full suite receipt](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-process-state-suite-verified.log)

A separate control inserted an empty include into the cold Erlang path
dependency. The regular include let the original compiler finish in
three seconds. Replacing it with a FIFO and opening a writer let the
scanner continue to its expected `espipe` encoding error. Holding the
FIFO until the real deadline produced exit 124 and no generated Rust.
The main task was in `Task.Supervised.stream_reduce/7` with an empty
mailbox. The monitor and spawning records connected it to the worker
in `epp:wait_epp_reply/2` and the parser in `file:path_open_first/4`.
Both ordinary schedulers were idle at 149 BEAM CPU ticks. The dirty
I/O thread opening the FIFO was parked in `wait_for_partner`. All ten
dirty I/O threads in the original failure were parked in futex waits.
The controlled include wait provides a distinct signature for a blocked
scanner file open.
[Erlang include wait controls](../local/elixir-stdlib-prerequisites/raising-build-watchdog/erlang-include-wait-checked.output/)

The pinned Mix scanner and Erlang compiler use unordered task streams
with an infinite per-task timeout. An isolated control used those same
stream options to scan and compile the fixture's real Erlang module.
Each scheduler configuration started eight concurrent callers from a
message barrier. All 9,216 single-item streams joined their workers and
returned the same parsed forms or compiled bytes as the direct calls.
The run covered one, two, and four schedulers with empty stderr. Each
caller preserved its original links, monitors, and mailbox, including
an unrelated queued message. It exercises the task handoff without
starting a fresh Mix project for each item. The original cold compiler
stall remains open.
[Erlang task handoff control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/erlang-task-handoffs-mailboxes.output/)

The watchdog now checks the final dump marker before extracting stacks
and skips the literals, binary data, and atom table after the relevant
sections. The stack reader stops early when it reaches the existing
4,096-line budget during deep stack extraction. By then OTP has written
all of the process metadata. The M1 mutation with the old helper fails
because it reports completeness after scanning. The new helper passes
with both complete and incomplete BEAM dumps.

A syscall count on a captured dump confirmed that the old scan read
all 3,360,547 bytes and the bounded scan read 1,966,080. A second input
filled the stack budget before a large synthetic heap section and
reduced the scan from 3,978,517 to 786,432 bytes. In both cases the
printed stacks and process details matched byte for byte.
[Deadline regression](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-dump-order-capped.output/) [Stack scan byte counts](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-dump-read-volume-cap.output/)

The four-minute Phoenix constant-entry observation previously returned
exit 137 during watchdog cleanup. Classifying the dump before reading
its stacks preserved the incomplete status on the next run, which also
returned 137. With the stack reader's early stop in place, the same
observation returned the intended exit 124 in 241.220 seconds. It
reported a complete dump and retained the `Capture.replay_origins/3`
stack. The four-minute observation limit and cleanup allowance stayed
the same. The Phoenix observation is a separate workload from the
intermittent 90-second Mix exception fixture.
[Incomplete Phoenix capture](../local/elixir-stdlib-prerequisites/phoenix-leaf-bounded-crash-dump.output/) [Phoenix capture with bounded stack extraction](../local/elixir-stdlib-prerequisites/phoenix-leaf-stack-cap-crash-dump.output/)

The final helper also preserved exit 124 and a complete
`Mix.Sync.Lock.await_close/1` snapshot when the controlled lock holder
waited for the real 90-second limit. The control ran the original cold
compiler and fixture. The holder was intentional, and the original
intermittent incident still has no identified cause.
[Held Mix lock at the real deadline](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-dump-stack-cap-real-mix-lock.output/)

The exact candidate passed all 175 Nix checks and five host checks in
8m50s. The complete cold exception fixtures passed in 103 and 104
seconds with their existing per-command deadlines.
[Full suite receipt](../local/elixir-stdlib-prerequisites/raising-build-watchdog/beam-dump-stack-cap-suite.log)

Sixteen further cold runs used the original compiler derivation, fixture,
and 90-second watchdog. They emitted the same Rust and Cargo files as the
uncontended reference in 3.216–3.468 seconds. Linux I/O pressure `some`
averaged 7.63–16.51 percent over the ten seconds before those runs. The
original failure recorded 8.17 percent at the deadline. These samples
show that comparable host I/O pressure can coexist with a successful
cold compile. The original wait remains unidentified.
[Cold compiler and I/O pressure samples](../local/elixir-stdlib-prerequisites/raising-build-watchdog/cold-mix-ambient-io.output/)

The first cold exception command now asks the watchdog to read the
fixture's Mix build-lock records before requesting the BEAM dump. The
report reads the active slot of each pinned Mix switch file, reports its
port and recorded PID, and gives the filesystem probe one second. The
held-lock control reported the actual independent holder's PID and
preserved exit 124 and the full `Mix.Sync.Lock.await_close/1` stack at
the 90-second deadline. The parser checks also cover a released slot,
invalid and truncated records, and symlink targets outside the lock
directories.

A separate control pointed a stale record at a listening port that
never sent the Mix handshake. The compiler closed that connection after
5,000 ms and finished in 8.248 seconds with byte-identical artifacts.
The final record showed port zero and no PID. A live port in a lock
record therefore needs supporting socket or BEAM stack evidence when
diagnosing an acquisition wait.
[Held lock attribution](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-attribution-real-deadline.output/) [Stale lock and unrelated peer](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-stale-lock-peer.output/) [Lock record boundary checks](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-report-boundaries.output/)

A compile alias added for a separate control held the build lock while
awaiting a task that requested the same lock. The command returned 124
at the real deadline. The recorded owner PID matched the frontend VM,
and the complete dump showed the owner waiting in `Task.await_receive/3`
and the worker waiting in `Mix.Sync.Lock.await_close/1`. The original
fixture has no such alias, and the successful trace of that fixture
showed all seven lock calls in one BEAM process.
[Same-VM lock control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-in-vm-lock-await-receive-control.output/)

The full `./test` passed all 175 Nix checks and five host checks in
8m40s. Both simple project checks identified the released record
written by Mix. The complete cold exception checks passed in 101 and
99 seconds with the same 90-second per-command deadline.
[Full suite receipt](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-attribution-suite.log)

A trace of the original packaged compiler joined 139 I/O requests to
their replies by monitor reference and client/device PID. It covered 33
requests during the Erlang source scan, 34 during bytecode compilation,
and two from Mix's Erlang compile notice. Their longest round trips
were 265, 67, and 76 microseconds, respectively. The compiler emitted
byte-identical artifacts to the untraced control. Deleting one recorded
reply made the checker fail. These measurements describe a successful
run and give a baseline for interpreting any I/O wait in a future dump.
[I/O handoff trace](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-io-handoff-pinned.output/) [Joined trace summary](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-io-handoff-pinned.integer-summary.tsv)

The exact staged tree `ff25ee7`, combining the file metadata patch with
`8e22794`, passed all 179 Nix checks and five host checks in 25m47s. Both
preferences matched pinned BEAM on 1,181 POSIX time results and 173 file
metadata results per time zone. The complete cold exception checks
passed in 108 and 103 seconds with the 90-second per-command watchdog.
The original stall did not recur, and its cause remains open.
[Combined suite receipt](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-metadata-suite.log)

The archived compiler start tick and failed Nix log's modification time
are about 90.05 seconds apart. Two journal records from the same boot
give the same monotonic-to-wall-clock offset. The duration agrees with
the watchdog having reached its deadline. A separate replay used the
original absolute fixture path and sourced the failed derivation's own
project setup, including its Cargo environment. Four runs used the old
watchdog and four used the current snapshot settings. All eight finished
in 3.23–3.43 seconds and emitted identical Rust and Cargo files.
[Historical elapsed time](../local/elixir-stdlib-prerequisites/raising-build-watchdog/original-elapsed.summary.tsv) [Exact fixture replays](../local/elixir-stdlib-prerequisites/raising-build-watchdog/exact-cold-fixture-replay.summary.tsv)

Elixir 1.21.0-rc.0 fixes two incorrect `Code.ensure_compiled/1` replies
after releasing a compile-time deadlock. On the pinned OTP, the two
published cases compiled successfully with both Elixir versions. Elixir
1.20.5 gave the mutual-wait case different answers at concurrency one
and two, and reported a missing module as available in the later-wait
case at both concurrency two and three. The release candidate returned
`{:error, :unavailable}` for those waits. The published bugs reproduced
as incorrect replies and completed within the 90-second deadline.
[Elixir issue 16220](https://github.com/elixir-lang/elixir/issues/16220) [Elixir issue 16169](https://github.com/elixir-lang/elixir/issues/16169) [Pinned and release candidate results](../local/elixir-stdlib-prerequisites/raising-build-watchdog/upstream-parallel-compiler-cases-checked.output/)

In a successful trace of the original fixture, the compiler ran the
eight root source files at concurrency two. Two soft struct waits and
one hard module wait all resolved as `:found` without invoking the
deadlock resolver. Adding two files that explicitly wait for unavailable
modules made the same tracer record the resolver and two `:deadlock`
replies. The unmodified traced fixture emitted byte-identical Rust and
Cargo files.
[Original fixture trace](../local/elixir-stdlib-prerequisites/raising-build-watchdog/parallel-compiler-resolver.events.summary.tsv) [Resolver control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/parallel-compiler-resolver.calibration.summary.tsv)

The original compiler and project setup also completed two fresh runs
at each of OTP's ten modified-timing levels. The VM used two schedulers
and the compiler kept its 90-second watchdog. Modified timing changes
the scheduling of spawns and reduction checks inside BEAM. The twenty
runs took 3.109–6.267 seconds and emitted byte-identical Rust and Cargo
files. The original stall did not recur under those scheduling changes.
[Modified-timing samples](../local/elixir-stdlib-prerequisites/raising-build-watchdog/cold-fixture-modified-timing.summary.tsv)

The original compiler completed in 3.204 seconds while another Mix VM
held a genuine lock under an unrelated key. A separate control copied
that VM's live lock record to the compiler's expected key to model an
abandoned record whose port was reused by another project. The compiler
then reached the same 90-second watchdog. The snapshot showed two keys
with the same port and owner PID and a wait in `Mix.Sync.Lock.await_close/1`.
A valid Mix handshake plus a recorded PID can therefore identify a live
listener even when the record points at another project's lock. The
original cold fixture had its own fresh lock directory, and its cause
remains open.
[Cross-key lock control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-key-alias-checked.output/)

An isolated group leader forwarded the original compiler's Erlang compile
notice to the real I/O device and received its acknowledgment. Passing the
reply back let the compiler finish in 3.174 seconds, with the same Rust,
Cargo files, and diagnostics as the 3.247-second unmodified run. Holding
that one reply produced exit 124 at the 90-second deadline. The complete
dump linked the recorded compiler process to the group leader by monitor
and showed `io:execute_request/3` in `Mix.Compilers.Erlang.compile_entries/6`.
Removing its I/O frame made the snapshot check fail.

Both schedulers were asleep at 148 CPU ticks, close to the original 158.
The lock record named the waiting VM as the owner because it was inside
the protected compile operation. Both this control and the historical
snapshot also had two allocated PIDs beyond the last BEAM poll thread.
The controlled I/O wait and the held-lock control can both produce that
coarse signature. The original snapshot lacks the BEAM stack needed to
distinguish them.
[I/O reply controls](../local/elixir-stdlib-prerequisites/raising-build-watchdog/compiler-io-reply-gate-paired.output/) [Snapshot mutation](../local/elixir-stdlib-prerequisites/raising-build-watchdog/compiler-io-reply-gate-paired.mutation.log)

A trace of the same notice in a successful cold compilation followed the
compiler caller, `:user`, `:user_drv`, and `:user_drv_writer`. The writer
acknowledged its request in 32.362 microseconds. The caller received the
original I/O reference after 71.096 microseconds. Removing just the
writer acknowledgment from the trace made the checker fail. The sampled
compiler emitted the same Rust, Cargo files, and diagnostics as the
untraced control.
[Terminal trace](../local/elixir-stdlib-prerequisites/raising-build-watchdog/compiler-tty-handoff-run.output/events.tsv) [Timing](../local/elixir-stdlib-prerequisites/raising-build-watchdog/compiler-tty-handoff-checked.summary.tsv) [Trace mutation](../local/elixir-stdlib-prerequisites/raising-build-watchdog/compiler-tty-handoff-checked.mutation.log)

Redirecting the original compiler's frontend stdout to a deliberately
full pipe triggered exit 124 in 90.339 seconds. Both ordinary schedulers
were asleep at 146 BEAM CPU ticks. The snapshot showed a dirty I/O
scheduler blocked in `anon_pipe_write`, consistent with the pinned
terminal writer calling `writev` on a dirty I/O scheduler. All ten dirty
I/O schedulers were in futex waits in the original timeout. A pipe that
remained full at the deadline would have left a different snapshot.
[Full-pipe control](../local/elixir-stdlib-prerequisites/raising-build-watchdog/compiler-stdout-backpressure-run.output/) [Pinned terminal writer NIF](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/nifs/common/prim_tty_nif.c)

A paired replay used the archived default and prefer-safe compilers and
ran the full original exception checks in separate workspaces within one
Nix sandbox. Each retained the 90-second compile deadline and its BEAM
comparisons. The cold `Raising.built/0` commands took 3.229 and 3.286
seconds, with 3.229 seconds of overlap. Both full exception checks
passed. This replay exercises simultaneous starts of the two historical
compilers under light pressure. The original stall remains unexplained.
[Paired exception checks](../local/elixir-stdlib-prerequisites/raising-build-watchdog/paired-original-exception-checks-run.output/)

### Reuse of a released Mix listener port

Commit `a75b3a8` adds the loopback socket inode and its presence in the
recorded process's file descriptors to the watchdog's Mix lock report.
It also reports records that name the same port. The regression uses a
real Mix listener, a second record pointing to it, a live process with
no matching descriptor, and the released socket. The old reporter fails
that regression. In the separate 90-second cross-key control, the new
report identified both records pointing to the same live socket, and the
dump showed `Mix.Sync.Lock.await_close/1`. The unrelated-key control
finished in 3.399 seconds. [Diagnostic regression](../local/elixir-stdlib-prerequisites/raising-build-watchdog/listener-attribution.output/) [Cross-key deadline evidence](../local/elixir-stdlib-prerequisites/raising-build-watchdog/listener-attribution-real-deadline.output/)

A normal first acquisition in pinned Mix hard-links its `port_N` file
to `lock_0`. Unlocking changes the active record to port zero and
leaves both names on that inode. If a later acquisition receives port
`N` again, writing the port file also rewrites `lock_0`. Mix connects
to its own listener and waits for it to close.

Forcing the kernel's port selection after an ordinary release reproduced
the deadline in the archived compiler's cold `Raising.built/0` fixture.
The compiler exited 124, its dump showed `Mix.Sync.Lock.await_close/1`,
and the watchdog identified the listener in the waiting BEAM process.
BEAM used 166 CPU ticks. The historical sample used 158 and lacks the
socket and BEAM stack evidence needed to attribute that particular run.
The same-port control also blocked pinned Mix directly. Elixir
1.21.0-rc.0 acquired and released both locks. [Cold fixture trace](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-port-bind-sequence.output/) [Port-reuse comparison](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-self-port-reuse-checked.output/) [Upstream fix](https://github.com/elixir-lang/elixir/commit/b703302cd1fc91dd1b2df51659daf9b8d6053776)

The backport unlinks the old port filename before writing its new record
and skips a probe of the current listener's port. It retains the Elixir
1.20.5 lock directory and handoff protocol. Separate tests confirmed
acquisition after a normal release and an abandoned record. They also
confirmed that a patched and an unpatched Mix process take turns on the
same lock with either process as holder. The normal cold compiler check
still runs in both runtime preferences. Each configuration also compiles
and runs the fixture from a fresh copy under forced port reuse and records
the repeated port in its output. The immediate predecessor of the
backport also times out on the forced reuse, with its own socket
identified in the watchdog report. [Standalone backport tests](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-backport-standalone.output/) [Mixed-version handshake](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-mixed-versions.output/) [Focused compiler builds](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-backport-focused.log) [Predecessor deadline](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-backport-predecessor.output/)

Commit `112260b` passed all 175 Nix and five host checks in 35m44s.
The exact combined tree passed all 179 Nix and five host checks in
32m27s. Both preferences on both trees reused the recorded port and ran
the generated application successfully. The macOS SDK derivation was
evaluated with the patched Elixir input. The staged metadata patch was
carried forward with identical inserted and removed lines. [Primary suite](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-backport-suite.log) [Combined suite](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-backport-metadata-suite.log) [Cold compiler receipts](../local/elixir-stdlib-prerequisites/raising-build-watchdog/mix-lock-backport-cold-receipts.tsv)

On recurrence, save the failing Nix derivation and its log before
rerunning. The watchdog identifies the frontend's OS PID and records
the locked port, BEAM process stacks, and monitor links. Start with the
frontend's waiting stack and follow its monitor links to the worker.
Use a lock record to attribute ownership if the stack shows a lock
wait. The record can also describe a lock held during ordinary
compilation. An I/O wait calls for inspecting the caller's device monitor,
the `:user_drv_writer` stack, and the dirty I/O wait channels. Preserve
whether the dump was complete when comparing the result with the saved
controls.

## 2026-12-08 project-loading deadlines under build memory pressure

A changed-checks verification of a packaging stage built 354 changed
Nix checks with 16 concurrent builds of 8 cores each. Four
project-loading derivations exited 124; every other check and all five
host checks passed. The stage changed only notices and license
metadata, and its base had passed the same checks with the same
compiler. The watchdog reports show memory starvation:

- logger-app-disabled-default: the BEAM frontend had finished. The
  `exnative emit-rust` process was runnable but used 1.1 s of CPU
  before the 90-second deadline. Memory pressure was 42.37 percent and
  IO pressure 26.09 percent over the previous ten seconds.
- logger-primary, twice: `cargo build` passed its five-minute deadline
  with rustc at 317 and 321 s of CPU and 81,748 and 39,647 major
  faults, reading pages back from swap. Memory pressure stayed between
  12 and 19 percent.
- application-concurrent: BEAM used 85 s of CPU in 90, 61 s of it on a
  dirty CPU scheduler, with no major faults, at load 95.

Every Nix build runs in the nix-daemon's cgroup, which has MemoryHigh
48 GiB, MemoryMax 64 GiB and MemorySwapMax 8 GiB, on a host with 128
threads and 125 GB. Builds are throttled and reclaimed at the daemon's
limit while the host still reports free memory. The Mechatron Prime CI
ledger shows an ExNative CI attempt from 23:20 to 23:37 EST, which
reached its own execution timeout, and three dirtree runs in the
incident window. The same session was generating the parser's
token-text vectors. The kernel logged no OOM kill. A follow-up at 00:43,
with about 53 GiB available on the host, saw the daemon's memory.events
high count rise by 459 in three seconds and its full memory pressure at
16 to 19 percent. This shows reclaim under the daemon's limit, not how
much each build used during the incident.

Rerun alone at load 5, the four checks passed: 61 s for
application-concurrent, 60 s for logger-app-disabled-default, and 134
and 135 s for the logger-primary builds, each the whole check. The
complete verification then passed again.

The first two are starvation: a runnable process without CPU, and a
compiler paging from swap. The application-concurrent CPU growth is
inferred, not measured. Reclaim done for an allocating thread is
charged to that thread as system time, which would add CPU to the dirty
scheduler's large garbage collections without major faults. The report
summed user and system time, so it cannot confirm this.

The watchdog now reports user and system time apart, each process's
resident and swapped-out memory, the build's cgroup, and the host's
available memory and swap. A build cannot read its cgroup's limits or
memory.events, because the sandbox has no /sys. Those come from the
host, as in the follow-up above. The M1 deadline test requires each new
field, and checks that user and system time add up to the total.

Do not run memory-heavy work beside a verification that builds
hundreds of checks. Mechatron Prime proposes running the next heavy
verification that is needed anyway with `--max-jobs 4 --cores 4`, with
coverage and deadlines unchanged. That run should record deadline
results, wall time, the daemon's memory.current and peak, memory.events
deltas, and memory, swap and IO pressure.

[Failed receipt](../local/elixir-stdlib-prerequisites/notices-1.koinNC/changed-verification.0x8iFD/) [Watchdog reports](../local/elixir-stdlib-prerequisites/notices-1.koinNC/timeouts/) [Isolated rerun](../local/elixir-stdlib-prerequisites/notices-1.koinNC/timeouts/rerun.log)

### Later verifications the same day

A second changed-checks verification that day built 381 changed checks
with `--max-jobs 4 --cores 4`. It failed logger-app-disabled-default
the same way, while heavy work from this project ran beside it, against
the rule above:

- a `nix build --rebuild` of the CORE-MATH port's oracle check, which
  repeats 20 functions' comparisons on every core;
- a parser sweep round, with four BEAMs generating inputs;
- an `emit-rust` comparison of 146 programs, eight at a time.

At the deadline, `exnative emit-rust` was waiting on the BEAM frontend.
BEAM had used 61 s of CPU (50 user, 11 system) in 90 s, with no major
faults, and one dirty CPU scheduler was runnable. Load was 128 on 128
threads, memory pressure 26.55 percent over ten seconds, and the host
had 44 of 131 GB available. This time the cause was CPU contention, not
paging. Alone, the frontend's work fits the deadline with about a third
to spare (60 s of 90). Contention like this exhausts that margin.

The next verification, of the same change with one more fix, ran with
nothing else beside it. It built 385 changed checks in 2 h 21 min, and
all 398 required checks passed. logger-app-disabled-default ran in 63 s
and 61 s (default and safe configurations). Load peaked at 89 and memory
pressure at 6.49 percent.

The same evening a third verification (the raising-call stage, 379
changed checks, `--max-jobs 4 --cores 4`) failed
logger-app-disabled-default once more, at its 90 s deadline in the
default configuration. This time nothing of this project ran beside it.
Other projects' builds shared the daemon: several CORE-MATH port test
builds (one per branch revision) and another project's gate build. At
the deadline BEAM had used 54 s of CPU (44 user, 11 system) with 7
major faults and one dirty CPU scheduler runnable. Load was 103 to 111
on 128 threads. The daemon's cgroup sat at its 48 GiB MemoryHigh, with
all 8 GiB of swap in use, full memory pressure 15 to 40 percent over ten
seconds, and the high-event count rising by about 20,000 a minute.

The change under test touched only the Rust compiler's analysis and its
tests, not the BEAM frontend where the 90 s went. With the daemon at
7.7 GiB, load 27 and memory pressure under 1 percent, the same
verification was run again. Nix rebuilt only the three failed
derivations.

It failed the same check again. The frontend had finished this time
("Generated native_logger_boot app"), and `exnative` was finishing its
own work: one thread runnable, 2.2 s of CPU (0.9 user, 1.3 system). Load
had risen from 27 to 83 within two minutes as other projects' builds
started. Over those two minutes the daemon's cgroup grew from 8 to 35
GiB, below its 48 GiB MemoryHigh and with no new high events, yet full
memory pressure stayed at 33 to 43 percent. The host had 22 GB of swap
in use. Its buddy allocator had no free blocks of order 8 or above, and
since boot it had counted 54 million direct compaction stalls, 99.5
percent of them failed, and 18 million direct reclaim stalls. So this
stall came from host-wide fragmentation and reclaim, not the daemon's
limit.

To rule out the change, its emit step was timed outside Nix, with the
stage's compiler and the base's alternately, four runs each, at load 22
to 35. Stage: 50.7 to 57.4 s wall, 90.0 to 95.1 s of CPU. Base: 50.9 to
59.4 s wall, 87.8 to 98.9 s of CPU. The change does not slow it. About a
quarter of the CPU is system time (23 to 25 s per run).

A third run, started at load 24 with the daemon at 33 GiB (two CORE-MATH
port test builds running), passed. logger-app-disabled-default took 70 s
for the whole part, and the stage was committed. That run also saw load
peak at 117, full memory pressure at 51.5 percent and the daemon at its
48 GiB limit; the check ran between those peaks. Passing was a matter of
timing, which is the problem the next paragraph describes.

A verification must run alone, but the daemon is shared across
projects, so this project cannot ensure that by itself. While the check
needs two thirds of its deadline alone, contention from any source can
fail it. That makes it a flaky check, to be fixed by construction: the
PLAN item finds where the frontend's 90 s of CPU (a quarter of it system
time) goes and removes enough of it to restore the margin, with the
deadline unchanged. Isolating the daemon from other projects' builds,
and the host's memory settings (transparent huge pages, compaction),
are the owner's decisions; they would reduce contention but cannot make
a two-thirds margin safe.

[First raising-call failure](../local/elixir-stdlib-prerequisites/diverge-5.9A7y6Z/changed-verification.b67RNb/) [Second failure](../local/elixir-stdlib-prerequisites/diverge-5.9A7y6Z/changed-verification.rYYj13/) [Passing run](../local/elixir-stdlib-prerequisites/diverge-5.9A7y6Z/changed-verification.nIHTay/) [Emit timings](../local/elixir-stdlib-prerequisites/logger-timing/pairs.log)

### Where the emit step's time goes (2026-12-09)

The step that misses the deadline is `exnative emit-rust` on the
72-line fixture, which captures the Logger application and the parts of
Elixir and OTP it reaches. Timed outside Nix at load 22 to 36:

| frontend VM flags | wall | user | system |
| --- | --- | --- | --- |
| default (128 schedulers, busy waiting) | 52.6 s | 66.6 s | 23.9 s |
| `+S 4:4` | 58.9 s | 48.7 s | 12.4 s |
| `+sbwt none +sbwtdcpu none +sbwtdio none` | 52.4 s | 43.5 s | 11.0 s |
| `+S 1:1` | 53.1 s | 43.7 s | 10.3 s |

Busy-waiting schedulers burn about 37 s of CPU but do not set the wall
time: the work is sequential, one process running throughout. A sampling
profiler in a local copy of the frontend (the stacks of all runnable
processes every 20 ms) attributed it. The largest part, 13 s, went to
deciding which of ExNative's standard library modules the program needs:
for each of the 113 modules, the frontend walked every definition's
whole tree looking for a reference. Gathering the referenced names in
one walk removed it without changing any emitted program.

What remains, from a profile of the fixed frontend (about 39 s sampled):

- translating 95 whole OTP modules the program reaches (`:erl_parse`
  1.9 s, `:unicode_util` 1.3 s, 7.5 s in all), every run;
- compiling, every run, the modules of ExNative's standard library the
  program uses (the profile ran the frontend from its sources, so its
  5 s in spawned compiler processes also includes the frontend's own
  scripts, which the packaged compiler loads precompiled from
  compiledFrontend);
- rebuilding the whole program tree in closure lifting (3.5 s) and map
  path rewriting (2 s), including subtrees with nothing to change;
- formatting clause heads for function clause errors (2.4 s), walking
  reachability (3 s), and encoding the frame as JSON (3 s).

The first two do the same work on every run for a given OTP and
ExNative, so doing them once in the Nix build, as compiledFrontend
already does for the frontend's own scripts, would remove them from
every project check, not only this one.

### Discarded and repeated work in the walks (2026-12-09)

Profiles of the step with the frontend before and after this change,
run back to back on one scheduler, counted these samples in the parts it
touches. An earlier pair agreed: 63 to 23, 26 to 5, and 78 to 61 with
the experiment below added to closure lifting.

| part | before | after |
| --- | --- | --- |
| clause heads for function clause errors | 61 | 21 |
| naming the Erlang translator's fresh variables | 40 | 4 |
| closure lifting | 76 | 65 |

Clause heads were formatted for every clause of every translated Erlang
function and then dropped, since Elixir shows them only for Elixir
modules; they are now formatted only where they are kept. The translator
named each fresh variable through a regular expression; a loop over the
name's bytes gives the same text. Closure lifting sorted each map's
entries with `Enum.sort/1`, which merge-sorts a map in Elixir as a
generic enumerable; `:lists.sort/1` on its entry list gives the same
order.

Rebuilding the program tree, which the earlier profile seemed to blame
for closure lifting and map path rewriting, was not the cost: returning
every term with nothing to change as itself, so that only the paths to
changes were copied, left map path rewriting at 37 of its 38 samples in
the earlier pair. Walking the tree is the cost, so that change was not
kept.

### OTP translations stored at build time (2026-12-09)

The frontend translates each Erlang module a program reaches from its
BEAM file: OTP's compiler lowers the module to Core Erlang, and the
translator converts every function. Compiling to Core Erlang alone was
about 150 samples of a profile of 712 to 809, the largest single cost
left. The work depends only on the module and the translator, so
compiledFrontend now does it once for all 199 modules of OTP's kernel
and stdlib ([nix/translate-otp.exs](../../nix/translate-otp.exs)) and
stores each result with the module's MD5 in `otp/` beside the frontend,
4.4 MB, in about 5 s of build time on two schedulers. The translator
rejects `net` and `shell_docs_markdown` at build time as it does at run
time, so they are not stored.

`ExNative.Frontend.Erlang.from_beam/1` uses a stored result only for a
module of the same name and MD5 and translates any other module as
before: a project's own Erlang modules, other OTP applications, and
every module when the frontend runs from its sources, as the
translator's own checks and the SDKs do. The build fails unless the
frontend finds every stored translation for its module and the slowest
modules of the profile are among them, and the storedOtpTranslations
check fails if the packaged frontend lacks them.

With stored translations a profile counted 21 samples in the
translator. One pair of runs of the step on one scheduler, beside a
verification, took 41.5 s wall and 33.0 s of user CPU without and
34.8 s and 26.4 s with, and emitted the same project. The profile's
earlier 7.5 s for 95 modules overstated the cost: sampling every
process's stack slows the run.

What remains per run is compiling the modules of ExNative's standard
library a program uses: 14 for the Logger program, 2.5 s in all, the
largest `Enumerable` (0.56 s), `List` (0.30 s) and `:lists` (0.29 s).
Storing those needs more than a file per module, since the compiled
module must also be loaded for `Stdlib.own/1` and carry the macro
origins its compilation records, so it stays a separate PLAN item.

Since 2026-12-12 the packaged frontend stores all 25 modules
(`nix/compile-stdlib.exs`, `ExNative.Frontend.Stdlib.store/0`): for
each, its source's MD5, the BEAM to load, the rewritten BEAM and the
macro origins. A run loads a stored module whose source has the same
MD5 and compiles any other, and a stored module that fails to load
stops the run rather than being compiled in silence. In one VM, compiling
all 25 took 1.7 s and loading them 0.03 s. Emitting three programs with
the change's frontend, best of three runs each, took 2.60 to 1.60 s
(`collections`), 2.54 to 1.58 s (`enum`) and 5.19 to 4.09 s
(`option_parser`), with the same Rust.

Two findings shaped it. A first version re-encoded the compile
information chunk compressed, which the loader rejects; the module then
compiled anyway and the runs were no faster, which is why a failed load
now stops the run and the check requires each module to come from the
store. And the rewritten BEAM's term chunks are now encoded
deterministically: in one VM start of four, 15 modules' checker chunk
(ExCk), the same term, came out in other bytes, since a map's encoding
follows the order the VM created its atoms. Eight stores built at one
path were then the same byte for byte. The storedStdlib check loads
every module from the store, compares each with a fresh compile parsed
by ExNative's parser (the store is built without the compiler, with
Elixir's), fails a store whose Keyword entry carries List's rewritten
BEAM, and emits three programs from the store and from a frontend that
compiles each run, which must give the same Rust.

### Schedulers that do not spin, and the step after these changes (2026-12-09)

An idle Erlang scheduler spins on its CPU for a while before it sleeps,
so that new work starts sooner. The frontend's VM starts one scheduler
per hardware thread and mostly runs one process at a time, so on a
128-thread host the spinning cost CPU without shortening the step (the
table in "Where the emit step's time goes"). The compiler now starts
the frontend's VM with `+sbwt none +sbwtdcpu none +sbwtdio none` in
`ERL_AFLAGS`, which a setting the user gives in `ERL_FLAGS`,
`ELIXIR_ERL_OPTIONS`, `ERL_ZFLAGS` or `ERL_AFLAGS` still overrides.

Three runs of the step in each of four configurations, in rotation so
that drifting load falls on all of them, at host load 20 to 36; the
"frontend changes" are the two sections above:

| compiler | frontend | wall | user | system |
| --- | --- | --- | --- | --- |
| before | before | 36.5 s | 51.8 s | 22.4 s |
| quiet schedulers | before | 38.8 s | 31.0 s | 10.2 s |
| before | with frontend changes | 34.9 s | 48.4 s | 22.4 s |
| quiet schedulers | with frontend changes | 35.7 s | 28.0 s | 10.2 s |

Quiet schedulers used 44 to 46% less CPU. At this load they took about
1 to 2 s longer, since a sleeping scheduler wakes more slowly than a
spinning one finds work. In one pair at load 136 to 141, where spinning
schedulers compete with the rest of the host for its cores, the step
took 57.9 s quiet against 69.7 s spinning; the check missed its
deadline under load of that kind.

A second rotation timed the frontend changes one at a time, with the
compiler before them, at load 20 to 41:

| frontend | wall | user | system |
| --- | --- | --- | --- |
| before | 42.8 s | 57.0 s | 23.1 s |
| walks | 38.3 s | 53.6 s | 23.1 s |
| walks and stored OTP translations | 31.3 s | 46.9 s | 21.1 s |

Runs of one configuration differed by up to 6 s of wall time, as much
as the walks change saves, so the profiles measure that change better.
Every run with stored translations used less CPU than any run without.

### logger-primary's cargo build under CPU load (2026-12-09)

The verification of the three changes above failed one check in its
first run: logger-primary's `cargo build` of the generated native
program passed its five-minute deadline. rustc had used 346 s of CPU and
was optimizing its one codegen unit, at host load 116, with memory
pressure at 2 to 3 percent and 330 major faults. On 2026-12-08 the same
build failed at 317 and 321 s of CPU while paging from swap; this time
the host had memory to spare, and the build was short of CPU. The check's
prefer-safe copy passed in the same run (162 s for the whole check), the
frontends before and after the changes emit the same 5.4 MB `main.rs`
for it, and the failed check passed when rebuilt alone at load 20
(142 s for the whole check, two builds and six runs). The verification
then passed.

Its deadline, like the 90-second one, is a wall-clock limit on work
that takes longer whenever the host is busier, so it fails a healthy
build under enough load. [Work budgets](work-budgets.md) describes the
replacement for both, approved on 2026-12-09.
