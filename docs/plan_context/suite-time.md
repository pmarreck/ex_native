# Suite time

Why `./test` takes as long as it does, measured on 2026-11-28, and what
shortens it without skipping a required check.

## What a run builds

- Each configuration (default and prefer-safe) built about 1,040
  derivations, about 994 of them cargo builds of programs that the
  compiler generates from test fixtures: 4,544 s of build time in one
  configuration, a median of 3.4 s and a maximum of 56 s per program.
- Every generated program takes the compiler as an input, so a compiler
  change regenerates and rebuilds all of them, although most programs'
  generated Rust comes out byte for byte the same. Of 475 stored versions
  of one program's generated source, 210 were distinct; four other
  programs showed the same ratio, 40 to 45 percent.
- In the baseline, after both configurations, the host checks ran one
  after another, including SDK builds under emulation; a full run on a
  quiet machine had not measured them separately.
- Nix ran at most 16 jobs at once (`max-jobs = 16`, `cores = 8`). With
  small, mostly serial program builds, that keeps 16 of the 128 cores
  busy: 994 builds at about 5 s each in 16 slots is about 310 s, against
  444 s measured for the default configuration.

## The build revision in every program's inputs

The compiler embeds its build revision, `rN-abcdef`, which a commit's
clean checkout has, while a working tree and CI's checkout, without Git's
commit count, embed `revision unavailable`. Since every generated program
depended on the labeled compiler:

- every commit, even one that changed only documentation or tests,
  rebuilt every program;
- the clean-commit suite could not reuse the builds of the same content
  made while developing in a working tree;
- CI could never reuse the suite's builds. It reused working-tree builds
  only when their content happened to match the commit, which kept its
  runs between 111 and 542 s. For `a66d114`, whose frontend changed after
  those builds, CI rebuilt everything and stopped at its 30-minute limit
  after 18 of 70 checks, about 2,100 store paths in.

Since r451 the checks and the programs they generate use the compiler
built without the revision (`labeled = false` in `compilerFor`), which is
the one a working tree and CI build, and only the public package and its
exported archive carry the revision. No check asserts the revision's
value.

## Further options

1. Early cutoff: content-addressed derivations for the generation step,
   so that a program whose generated Rust is unchanged reuses its build
   and test result after a compiler change. This would have skipped 55
   to 60 percent of program builds over the stored history, and more for
   changes confined to the standard library. It needs the experimental
   `ca-derivations` feature here and on CI. The owner approved it on
   2026-12-11 (below).
2. Parallelism: more concurrent jobs with fewer cores each does not help.
   The owner is a trusted Nix user, so `./test` can pass `--max-jobs` and
   `--cores`; the r450 suite at 64 jobs and 2 cores took 1,014 and
   1,043 s for the two configurations, against 444 and 420 s at 16 jobs
   and 8 cores earlier the same day for the same workload of about 1,050
   derivations. Program builds were not the limit: their median rose only
   from 3.6 to 4.0 s. The critical path is the project-loading check,
   which waits 317 s for its inputs and then runs about 38 builds of Mix
   projects one after another inside its sandbox (684 s at 2 cores); each
   gets only the job's cores, so fewer cores per job lengthened it while
   the extra slots idled.

## Owner decisions, 2026-12-11

- Early cutoff: yes. `ca-derivations` is one of Nix's experimental
  features, and the machine's Nix enables `nix-command` and `flakes`
  alone. What enabling it takes, from the source of the installed Nix
  (2.35.6):
  - A build cannot ask for it. The daemon ignores the experimental
    features a client sends, even a trusted one (`src/libstore/daemon.cc`,
    `ClientSettings::apply`), so the feature goes in the daemon's own
    configuration, which the client reads too.
  - The store database gains one table and its index (migration
    `20251017-ca-derivations`). Nothing else changes, and turning the
    feature off later leaves them unused.
  - With it on, the daemon records a row per output of every build on the
    machine. Nothing becomes content-addressed unless its derivation
    declares it.
  - The migration needs exclusive access to the store. A daemon restarted
    with the feature before the migration has run makes every new Nix
    command wait until every build in flight has ended. So the migration
    runs first, on its own (`nix store info --store local` as root with the
    feature), which holds no lock while it waits, and the daemon restarts
    after; running builds survive the restart.
  - Both need the owner's admin password, in a window the owner attends.
    The other builders run Nix 2.34, whose migration differs, and the
    binary cache cannot serve content-addressed outputs yet, so the flake
    keeps content addressing opt-in, and early cutoff is proven on one
    machine's daemon before anything relies on reuse across machines.
- A push confined to the parser is verified by the parser checks,
  frontendParser and projectScheduler; CI runs the full suite after it,
  and a failure there blocks the next push. This needs the generated
  sources in the parser corpus first, so the parser checks see every file
  a check compiles, then the push gate's change and a project-level
  contract recording the exception.
- A stack of commits may be verified once, at its tip: each commit's
  message says so. The push gate still verifies every required check at
  the pushed tip.

## Early-cutoff pilot, 2026-12-11

The local build host's daemon has had `ca-derivations` since that day's
maintenance, and the fleet coordinator asked for a pilot on that host
alone. The flake's `applicationTargetWith` takes `contentAddressed =
true`, which makes the generated Rust (`exnative-generated-FIXTURE`,
the output of `exnative emit-rust` that the program's cargo build
consumes) a floating content-addressed output. Off, the derivation
carries no `__contentAddressed` at all, and the checks, packages and
every other derivation are the same as without the option. The pilot
builds hello and the m1 check's test of it, outside `checks`, since an
evaluator needs the feature too:

    nix build --extra-experimental-features ca-derivations \
      .#legacyPackages.x86_64-linux.caPilot.check

The generated tree refers to no compiler path (hello's refers to its
fixtures directory alone), and the cargo build takes the generated tree,
the toolchain and vendored crates, never the compiler, so a compiler that
emits the same Rust can leave the build as it was. Measured on that host,
each step through its daemon:

| Step | Built | Time |
| --- | --- | --- |
| Content-addressed, the compiler before the Prepend parser fix | generation, cargo build, test | 1.48, 2.78, 0.08 s |
| The same with the parser fix, whose Rust for hello is unchanged | generation alone, to the same output path | 1.43 s |
| Input-addressed, with the parser fix | generation, cargo build | 1.47, 2.95 s |
| Content-addressed, the generated Rust changed (a comment appended) | generation, cargo build, test | 1.54, 4.55, 0.08 s |
| The test expecting other output | the test, which fails | |

Nix lists the cargo build and the test as to be built, since it cannot
know a floating output in advance, then builds only the generation step
and resolves the rest to the outputs it has. Generating content-addressed
cost nothing measurable (1.48 against 1.47 s).

Most of what it could save is in program builds. The stack verified that
day built 1,388 programs as derivations of their own, from 1,370
generation steps, nearly all through `applicationTargetWith`, and their
cargo builds took 18,935 s (recorded as a median of 3.8 s and a longest
of 10 s, which cannot both hold with that total, a mean of 13.6 s; 11
programs rebuilt one at a time on 2026-12-12 took 3.6 to 79 s, median
5 s, mean 16 s). Over the
stored history 55 to 60 percent of program builds would have been
skipped. The checks that run those programs mostly call the compiler too,
so they still run. Wider use needs the feature on every evaluator and
builder the checks reach (CI's runners and the Darwin route among them)
and the cache's support for content-addressed build traces; until then
the default stays input-addressed.

The owner approved measuring every program the same way on 2026-12-12.
The required checks then reached 1,614 generation steps, each feeding a
program's cargo build; with generation at 2.5 s on average, the three
builds (cold, a compiler edit that keeps the Rust, one that changes some
programs' Rust) come to about three hours at 4 jobs of 4 cores, which
waits for the CI coordinator to admit it as one run. Sizing it found the
program builds themselves not reproducible: each kept cargo's JSON
messages in its evidence output in the order units finished, and crates
with no dependency between them finish in either order (across stored
outputs of programs with the same dependencies, 487 listed `cfg_if`
first and 75 `static_assertions`), so `nix build --rebuild` failed about
one time in seven although the binary was the same. The builder now
stores the messages sorted; every reader selects them by reason or
target. A content-addressed cargo build would need that too.

The run builds from `legacyPackages.x86_64-linux.caAll`: every required
check of both configurations, named as in `checks`, from a third and a
fourth configuration (`buildWith` with `contentAddressedPrograms`) in
which every program's generated Rust is content-addressed. The default
configurations' derivations are the same as before, and nothing in
`checks` reaches it; evaluating it needs the feature. Only the programs
are built from it: the closure's 1,614 generation steps and the 1,632
program builds that take them, never the checks.

### The run (2026-12-14)

The owner launched the run at 13:40:58 EST, in one 14,400 s scope at
revision 8a74e77b, and it passed. It had three phases:
1. a cold build of every generation step and program;
2. the same after a compiler edit that keeps every program's generated
   Rust (six tokenizer rules that no program's source reaches);
3. the same after one that changes the Rust of the 12 steps that call
   `libm::`.

Parity holds. All 4,878 outputs are the same, by NAR hash, on the
content-addressed and the input-addressed routes: each of the 1,614
generation steps, and each of the 1,632 programs with its evidence. The
CI coordinator matched the hashes independently.

Every phase built what the predictions fixed beforehand said:

| Phase | Generation builds | Program builds | Compiler builds | Steps reused / changed | Wall | Daemon CPU |
|---|---|---|---|---|---|---|
| 1, cold | 1,603 | 1,620 | 0 | | 82.0 min | 21,081 s |
| 2, same Rust | 1,614 | 12 | 2 | 1,604 / 0 | 22.1 min | 4,292 s |
| 3, 12 steps' Rust changed | 1,614 | 26 | 2 | 1,592 / 12 | 22.0 min | 4,418 s |

The 12 program builds of phase 2 are the input-addressed programs, which
rebuild for any compiler. Phase 3 adds the 14 programs whose steps
changed.

After a compiler change the generation steps all run again, about 2.5 s
each. The programs whose Rust is the same are not rebuilt, so wall time
fell to about a quarter of the cold build's and the daemon's CPU to about
a fifth. An input-addressed compiler change would have rebuilt every
program, as in phase 1.

A build of ExNative's overlapped phase 1 for 73 s, so these times are not
isolated measurements. This proves the cutoff locally only: no cache or
CI change follows from it. A change to the frontend alone is measured
apart (below).

### A change to the frontend alone (design, 2026-12-13)

The run's edits change only the compiler's Rust. At its pinned revision,
330 of the 1,614 generated trees named the packaged frontend's store
path, so a change to the frontend alone would have rebuilt those programs
with the same Rust; 7ad34c8f names the frontend's files relative to it.
A separate measurement, which the CI coordinator asked to be prepared but
not run until Monday's results are reviewed, builds one exact revision
containing that commit twice: unedited, as its baseline (Monday's run at
another revision is not one), and with an edit to the frontend alone
that changes no program's output, such as a comment appended to one of
its files. It must show that the frontend's identity changes and nothing
else in the generation steps' derivations; that every generation step
runs once; that each step's whole output (NAR hash and references, so
source maps and evidence too) is the baseline's; and that each program is
reused from the local store, with substitution off and no step realized
before the edited build. A changed-output control must report a required
rebuild.

Controls on a small fixture flake of the same shape showed each judgment
pass or fail for its reason: a comment edit reuses both programs, an edit
that changes one step's output rebuilds its program alone, and drift in
another input, a step realized beforehand, a missing build in the log
and a substitution each fail. They found that Nix builds a
content-addressed step resolved, with its inputs' outputs in place of
their derivations, so the log names another derivation path than
evaluation gave: builds are matched to their steps by name or by their
environment without the output placeholder, never by derivation path.

## Parallel checks

The project-loading check now discovers section scripts in `tests/project/`
and builds each as a separate derivation: simple projects and invalidation,
application environment and runtime configuration, Erlang dependencies,
and exceptions. `common.sh` retains the shared setup and helpers. Each
section must emit programs and retain a reachability report for every one;
`aggregate.sh` measures all their reports, keeping the original minimum of
20 programs and the BEAM comparisons in each section.

`./test` submits both configurations in one Nix build graph, retaining
Nix's configured job and core limits, with `--keep-going` so independent
checks continue after a failure. Two host lanes run alongside that graph,
bounding simultaneous host checks at two. One starts the long ARM64 SDK
check, then runs Windows and the GNU SDK; the other runs compiler deployment
and the native AMD64 SDK. Checks remain sequential inside each lane. This
assignment uses the measured host durations below. Every host check runs even
when an earlier one fails, and the runner waits for every lane and fails
if any fails. Each host check and the combined build graph report their
wall time; these spans overlap and must not be added as elapsed time.

`suiteOrchestration`, declared in both the push and CI manifests, exercises
the actual runner with a disposable Nix boundary fixture. FIFO rendezvous
requires the Nix graph and both host lanes to overlap without a timing
assertion. It verifies the entire check inventory and host set on success
and with injected build failures and failures in either host lane. The
earlier serial runners fail at the rendezvous.
These controls check scheduling; the real Nix and host checks still verify
compiler behavior and deployment.

The concurrent fixture logs each Nix invocation in a unique file and collects
the records after all lanes exit. A shared append log was unsafe: Bash split
the long build-argument record across writes, allowing a host-call record
inside it and causing an intermittent missing-build assertion. The failing
records were preserved; separate files remove that shared writer boundary.
The corrected fixture passed 80 complete control runs (320 scheduling and
failure cases) and its focused Nix check before full-suite verification.

### Focused measurement, 2026-11-30

The default project-loading check passed in 327.6 s wall time, excluding its
shared build-queue wait. With `max-jobs = 16` and `cores = 8`, the four new
section derivations ran concurrently:

| Section | Wall time |
| --- | ---: |
| Simple projects and invalidation | 90 s |
| Erlang dependencies | 167 s |
| Exceptions | 227 s |
| Application environment | 319 s |

The aggregate measured 32 programs, zero original library functions and six
injected definitions, retaining the existing coverage caveats. Another
verification job was building the old revision alongside this run. The
historical 684 s monolithic check used two cores per derivation, so these
observations do not establish a controlled speedup ratio. The full-suite
measurement also includes the remaining prerequisites and host checks.

### Full suite before host parallelism, 2026-11-30

The complete `./test` passed in 1,302.3 s (21m42s), excluding its shared
build-queue wait. All 74 declared Nix checks resolved successfully in one
846 s graph. The default project-loading outputs were reused from the
focused run; the prefer-safe sections ran in 80, 151, 204 and 282 s for
simple projects, Erlang dependencies, exceptions and environment,
respectively. Cached Nix outputs certify earlier checks, not fresh execution
of their tests in this invocation.

Every host check ran during this invocation:

| Host check | Mixed build and execution wall time |
| --- | ---: |
| Compiler deployment | 411 s |
| Windows | 82 s |
| Linux AMD64 SDK | 192 s |
| Linux AMD64 GNU SDK | 40 s |
| Linux ARM64 SDK | 572 s |

The host lane totaled 1,297 s and became the critical path. It overlapped
the Nix graph, so their times must not be summed. Host compilation,
emulation and test execution are not separately attributed by these
measurements. The parallel host change needs its own complete verification
and resource measurement; this baseline does not establish its memory
requirements or gain.

### Exact-commit CI confirmation

CI verified commit `886bc18` (r453) on 2026-11-30: all 74 targets passed
between 22:23:57 and 22:29:09 UTC, 312 s within its 30-minute execution
limit. This includes the previously saved native coverage and revision-label
fixes and the parallel project checks. The local exact-commit default
preflight needed 17 derivations instead of rebuilding the roughly 1,000
generated-program derivations; revision-labeled delivery artifacts still
change per commit. These are cache-reuse observations, not fresh execution
timings for every cached check.

### Two host lanes, 2026-11-30

The full `./test` passed in 637.4 s (10m37s). The Nix graph reused its 74
verified outputs in 14 s; every host check ran in this invocation. The
ARM64/Windows/GNU lane took 532 + 65 + 36 = 633 s, overlapping the other
lane's 169 s deployment and 181 s AMD64 SDK checks. Both lanes were joined
before reporting success. The kernel recorded a 1,410,752,512-byte peak
(1.31 GiB) in the test's resource scope, whose cap stayed 17,179,869,184 bytes
(16 GiB). This is scope memory telemetry, not allocator/leak evidence;
Nix daemon builds have their own resource controls and are excluded.

Cache state and concurrent host load differ from the earlier 21m42s run,
so their wall-time ratio is not a controlled speedup claim. The measured
overlap, complete host inventory and fixed two-lane structure demonstrate
the change without increasing the resource budget or weakening a check.

### Evaluating the small sysroot without building Rust

`git-push-evidence --prepare` evaluates the check graph with import from
derivation disabled. The small sysroot previously read the Cargo lockfile
from the realized Rust toolchain to compute its vendor graph. Evaluation now
reads `nix/rust-std.Cargo.lock`, a byte-for-byte copy from the pinned Rust
commit. Each small sysroot build compares the tracked file with the pinned
toolchain's `library/Cargo.lock` before compiling. When updating the pinned
toolchain, refresh the tracked lockfile from its Rust source revision.

All 74 check derivations evaluate with import from derivation disabled.
Focused builds passed on both Linux SDK architectures under the same
restriction, and the full local suite passed in 19m28s on 2026-11-30.

### A full run after a compiler change, 2026-12-10

The verification of the change that put the parser in the compiler
rebuilt 397 of 406 checks, as every compiler change has since the
checks began depending on the compiler: 164 minutes of wall time at
`--max-jobs 8 --cores 4`. Each derivation's Nix log gives its start (the
file's birth time) and end (its last write):

- 3,857 derivations of the project, 18.9 build-hours, about 7 at a time.
- 1,632 generated programs took 12.1 of those hours: a median of 14 s, a
  90th percentile of 42 s and a maximum of 27 minutes (generated
  references and map access programs, each built in both
  configurations). On 2026-11-28 the median was 3.4 s (PLAN).
- Project loading took 1.6 hours over 172 derivations, the milestone
  checks 0.85 hours, the parser's nine checks 0.33 hours (the
  enumeration 12 minutes).
- The load averaged 97 on 128 cores, other builds sharing the machine,
  with memory pressure stalling some task 9 percent of the time.
- On 2026-11-30 the full suite, then 74 check derivations, took 19m28s;
  `.push-checks` now names 406.

A change confined to the parser rebuilds the compiler, so it costs this
whole run. Early cutoff (the owner decision above) would skip the
program builds whose generated Rust is unchanged, which for a parser
change that keeps every tree the same is all of them.

### Why program builds slowed: the machine, 2026-12-11

Three full runs after compiler changes built the same 1,631 or 1,632
programs at the same `--max-jobs 8 --cores 4`. Measured as above (each
program's Nix log, from its birth to its last write), beside cargo's own
`Finished ... in` time in the same log:

| Run | Load (1 min) | Memory stall | Median | 90th pct. | Total | Cargo's median |
| --- | --- | --- | --- | --- | --- | --- |
| 2026-12-10, ended 17:38 | 97 | 9.1% | 14.0 s | 42 s | 43,431 s | 13.1 s |
| 2026-12-11, ended 07:18 | 65 | 2.9% | 8.0 s | 25 s | 28,429 s | 7.4 s |
| 2026-12-11, ended 17:58 | 22 | 0.1% | 5.0 s | 13 s | 16,810 s | 4.65 s |

The load and memory stall are the means of the nix-daemon samples taken
during each run (some task stalled on memory, over 10 s). The same
programs at the same parallelism took almost three times as long on the
busiest machine, so the slowdown from the 3.4 s median of 2026-11-28 was
mostly other builds sharing the machine, not larger programs. What
remains (5.0 s against 3.4 s) is unmeasured: the jobs had 4 cores
against 8 then, and the programs may have grown. Wall time per program
is under a second above cargo's own (median 0.4 s), for unpacking and
installing.

### What a program build compiles, 2026-12-11

A program's build compiles at most three vendored crates besides its
own: `ibig` (for big integers), `cfg-if` and `static_assertions`. The
runtime is not a crate: the compiler emits the runtime definitions a
program needs into its `main.rs`, which for a median program
(string_byte_slice, 624 KB of Rust) is built with fat LTO, one codegen
unit and `opt-level = "s"`. Rebuilt outside the sandbox with the same
toolchain, flags and vendored crates, four jobs, three times, from
cargo's `--timings` report: 4.75 to 4.95 s in all, of which `ibig` 1.14
to 1.17 s, the two small crates 0.05 s, and the program's own crate 3.42
to 3.48 s, its fat-LTO link included. In the run of 2026-12-11 that
ended 17:58, 702 of the 1,631 programs compiled `ibig`: about 800 s of
the 16,129 s of cargo, 5 percent. A shared prebuilt layer of the
vendored crates would save little, and under fat LTO the final link
optimizes their code again anyway. The program's own crate, the code
and runtime the compiler emits, is most of every build.

### Elixir's own suite, 2026-12-10

For comparison, pinned Elixir 1.20.5's own `make compile` and `make test`,
from a clone of its v1.20.5 tag (the same files as the pinned source),
with Erlang/OTP 28.5 on this machine, nothing else building (load 17 on
128 cores):

- `make compile`: 45 s.
- `make test`: 952 s, 15.9 minutes. It runs the standard library's 7,464
  tests and doctests in 53 s, ExUnit's 456, Logger's 164, EEx's 116,
  IEx's, Erlang's 125 eunit tests, and Mix's 936 in 868 s, nearly all of
  them one after another.
- One Mix test failed: "listening to concurrent compilations", a
  2-second `assert_receive` on a port.
- Its distributed tests start peer nodes, which find each other through
  epmd at the host's address. The machine's shared epmd listens on
  127.0.0.1 alone and the host name resolves to 127.0.0.2, so the run
  used an epmd of its own on loopback (`ERL_EPMD_PORT`).

So Elixir's suite takes about 17 minutes from a clean checkout, where a
full run of ExNative's checks after a compiler change took 164 minutes.
The two are not alike: Elixir compiles to BEAM bytecode in the VM that
runs its tests, while ExNative's checks build native executables of
about 1,600 programs, each in two configurations, and run checks under
emulators for other platforms.

## A read-only audit of the suite, 2026-12-11

At the owner's request another agent audited the suite's cost without
changing anything. Its findings, with what was checked here:

- **CI runs out of time after a compiler change.** CI gives a job 30
  minutes, and a full run after a compiler change takes about 164, so of
  CI's last 50 runs the one that passed found its builds cached, and at
  least seven stopped at 30 minutes. Early cutoff is the largest lever
  (above); the job budget is CI's to set.
- **CI did not build six required checks.** `.mechatron-prime/targets`,
  the list CI builds, lacked parserExnParse, frontendParser and
  projectScheduler in both configurations, and `./test` refuses to run
  when that list differs from `.push-checks`. Checked and fixed: the two
  lists are equal again and declaredChecks now fails when they differ.
- **The evidence checks repeat one shape.** 149 of them, each in both
  configurations, are literal build steps of about 30 lines that differ
  in a fixture, an entry point, arguments and the adapters their
  reachability names; one table-driven helper, `fileStreamEvidenceFor`,
  already serves two. A table would cut the flake by thousands of lines,
  and grouping their programs would cut builds, provided each case keeps
  its oracle run, diff, stderr check and reachability assertion.
- **Programs built more than once.** 55 fixtures are built as a separate
  program for each entry point, 65 extra builds in each configuration.
- **The safe configuration.** About half the suite's work is the
  preferSafe- configuration. A check whose programs' generated Rust is the
  same under both preferences could be shared as the three
  independentChecks are; whether the rest runs on every push or nightly
  is the owner's decision.
- **No unit tier.** The compiler's 137 Rust unit tests run only inside the
  compiler's build, and `./test` builds every check or none. (Since then
  `./test CHECK...` builds named checks and `./test --unit` the tests
  alone.)
- **Each program compiles its vendored crates again.** A shared prebuilt
  runtime layer might cut the median program build. (Measured since: the
  vendored crates are 5 percent of program builds, and the runtime is
  emitted into each program's own crate; see "What a program build
  compiles". cargo-build.jsonl records no times.)
- **Host and emulated checks.** On a cached run the host lanes are the
  critical path; moving all but the native AMD64 SDK and deployment
  checks out of the per-push gate is the owner's decision.

The audit's projections (164 minutes to 60 to 75 after early cutoff,
evidence tables and shared safe checks) are estimates, not measurements.

## Test suite review, December 18, 2026

The static review covered the runner, push checks, suite controls, Nix
build definitions and selected comparison scripts at revision 2ef2963.
The two profiles declared 426 targets with 399 distinct derivations.
Of 212 default and safe pairs, 27 already shared a derivation. The 149
paired Evidence checks are candidates for inspection. Their names alone
cannot establish how much work can be shared.

* Try separating a deterministic reference run from its two evidence
  checks using the existing application fixture pattern. Preserve its
  exact inputs, flags, locale, exit status, stderr policy and timeout.
  Keep host-dependent comparisons inside the original sandbox. Each
  native profile still runs every case and its own output, reachability
  and pruning checks. Verify equal reference derivation paths across
  profiles, rebuild to test reproducibility and count actual reference
  invocations on a cold build. In a negative control, corrupt the
  reference output by one byte and require both comparisons to fail.
* Within a single independent project or application test, try reusing
  Cargo's target directory for compatible dependencies. Generated
  binaries have the same name. Preserve each executable separately
  before building the next program. Count fresh and rebuilt dependency
  artifacts and measure CPU work. Change one generated program in a
  control and require only its output comparison to fail. Check that
  the earlier binary still produces its original output.

Measure CPU work for each proposal. Retain the two configurations, all
worker counts, negative controls, per-entry reports, resource limits
and platform checks. A combined reachability report can hide an adapter
that leaked into the wrong entry point.

### Sharing reference runs in isolation

At 2ef2963, 75 of the 185 pairs with different derivation paths
invoke Elixir inline with `timeout 120 elixir -r` in both profiles.
Eleven use the same command layout as the tuple update check and have
identical reference commands across profiles. Matching command text
cannot rule out dependence on clocks, processes or host state.

For four fixtures with fixed inputs, the pilot moved the exact
reference commands into separate derivations. Nix evaluation checked
each command against both original prefixes and required the same
reference derivation path in both profiles. The two native derivations
remained distinct. A forced rebuild reproduced each reference.

| Check | Reference lines | Reference bytes |
| --- | ---: | ---: |
| tupleUpdateEvidence | 22 | 1,406 |
| iodataEvidence | 206 | 3,606 |
| portableTermHashEvidence | 59 | 2,027 |
| stringSplitOptionsEvidence | 60 | 1,861 |

On an empty cache these four pairs require four reference invocations
instead of eight. All eight complete evidence directories matched their
originals byte for byte. In eight separate controls, appending one byte
to the writable local copy of the reference caused the intended output
comparison to fail. The pilot left the normal suite unchanged. The
operation count alone cannot predict the CPU savings of adding four
derivations to the build graph.

### CPU cost of sharing the four reference runs

Five rounds on Linux amd64 alternated forward and reverse order. Each
round ran both original evidence commands for each pair, then the
equivalent set with one reference and two consumers, or the reverse.
Every output directory matched its original. Bash measured user plus
system CPU time for each command body and its subprocesses. This
includes copying the shared output and running both comparisons.
It excludes Nix setup, scheduling, and storage.

| Round | Original CPU seconds | Shared CPU seconds |
| --- | ---: | ---: |
| 1 | 4.793 | 2.514 |
| 2 | 4.852 | 2.636 |
| 3 | 5.063 | 2.680 |
| 4 | 5.093 | 2.769 |
| 5 | 5.302 | 2.790 |

The median dropped by 2.383 CPU seconds across the four pairs. Keep
the two native checks distinct. A full gate measurement is needed to
tell how much of that saving survives the extra derivations.

### Reusing Cargo dependencies inside one sandbox

A separate pilot used super-native, super-actor, server-interop and
server-unexpected in that order. Each program still ran its own
compiler, reachability checks and frozen offline Cargo build. Both
versions saved a separate executable for each program. The shared
version pointed Cargo at one target directory for this derivation
only. Cargo's compiler-artifact messages distinguish a fresh artifact
from one it rebuilt.

| Target directories | Dependency builds | Reused dependencies | Program builds | CPU seconds |
| --- | ---: | ---: | ---: | ---: |
| Separate | 18 | 0 | 4 | 42.609 |
| Shared | 5 | 13 | 4 | 32.210 |

This is a single paired sample on Linux amd64. Both runs included
artifact collection and a second execution of every saved binary
after the last build. The original runs compared both output streams
to pinned Elixir, including the actor checks with one, two and four
workers. Each replay used one worker and reproduced both streams.

In a third build the harness inserted one extra output line in the
generated Rust for server-interop. All four programs rebuilt, with
the same 13 reused dependencies. Exactly one comparison failed,
on that line of server-interop stdout.

### Cargo reuse across the project source checks

The 206-entry pilot built all 206 applications. Cargo built the five
dependencies once each and reported 470 uses of fresh dependency
artifacts. The 207-entry project comparison then passed with a shared
target directory inside the Nix sandbox. This includes the overloaded
supervisor restart, both output streams and the original actor worker
counts. The four negative builds still use separate directories.

Every program has the same binary name. Before running it, the test
requires exactly one application artifact from the current manifest,
a fresh flag of false and the expected executable path. It copies the
binary to the program's own directory. In the four-program control,
the check rejected a cached application, a different manifest, a
different executable path, a missing record and a duplicate record.
The single-program mutation still changed just the expected output
line. The full comparison establishes parity. The CPU measurement
above covers only the four-program sample.

### How many checks already share a derivation?

On Linux amd64, the 426 declared Nix targets include 212 pairs and
two checks listed only once, declaredChecks and elixirStdlibInventory.
The push and CI lists were byte-identical. Evaluate the drvPath of each
check named in those lists and compare it with the drvPath for the
same name prefixed by preferSafe- when both are required.

Of these 212 pairs, 27 referred to the same derivation. Nix already
shares that work in the single graph used by ./test. The 424 paired
names referred to 397 distinct derivations. The flake also exposes
checks built transitively, so counting all 219 pairs in its check set
would overstate the number of explicit pairs.

The other 185 pairs have different derivations. That alone does not
prove the generated Rust differs. Compare the generated sources,
the dependency and build inputs, and the validation steps before
sharing any more work. Both preferences still need their own
reachability evidence, even when the executables can be shared.

### Sharing fixed reference inputs in the normal suite

The four fixtures from the CPU pilot now use referenceEvidence. The
reference derivation takes pinned Elixir, Erlang, the fixture and its
entry point. Each profile runs its own generated application with the
tool path disabled, compares the full output, verifies the adapter
names and checks that the compiler used no recorded input. Both
profiles retain the original evidence files.

Evaluation against the preceding recipes confirmed four shared
reference paths, eight distinct evidence paths, identical commands
for each reference and unchanged native commands and checks. All four
references reproduced on forced rebuild. All eight directories matched
the originals byte for byte. Adding one byte to the reference in each
consumer caused all eight comparisons to fail at the affected line.
This halves the reference invocations for these pairs. The earlier CPU
sample does not estimate the change in total suite cost.

The next six checks use compareReference for string normalization,
UTF-8, range slicing, binary replacement, splitter patterns and strict
float conversion. The reference commands include all four splitter
modes and all three UTF-8 programs. They require 15 invocations of
pinned Elixir per profile. Sharing the results saves 15 invocations.
Together the ten checks run 19 reference commands instead of 38.
Each application still runs separately in both profiles. This keeps
the adapter and reachability evidence specific to each entry point.
The warning filters, exact warning counts, empty stderr check and
binary comparisons remain in the consumers.

For all ten checks the two profiles selected the same reference
derivation and distinct evidence derivations. The ten references
reproduced on forced rebuild. All 20 evidence directories matched
the preceding recipes byte for byte. Appending one byte to each
consumer's copy of beam.out made every comparison fail at that byte.

For the six additional checks, five rounds on Linux AMD64 measured
user plus system CPU for both old command bodies and for the new
reference plus both consumers. The order reversed every round. Each
timed output matched its untimed counterpart. Median total CPU per
round fell from 25.432 to 14.327 seconds, a reduction of about 44%.
The ranges were 25.309 to 26.176 and 14.184 to 14.456 seconds.
These measurements exclude Nix scheduling and compilation of the
prerequisites. They cover only the six checks.

### Keeping generated executables distinct

The independent builds for standalone files, Mix projects, application
startup, Enumerable, Erlang and the project source corpus now use one
Cargo target directory per sandbox. Each invocation retains its own
manifest, uses a frozen offline build and saves its executable before
the next invocation. Cargo continues to distinguish compiler flags
such as the native libraries needed by individual link steps. No
target directory crosses a sandbox or preference boundary.

The Erlang application check compiled all ten programs in both versions.
The separate directories required five compilations each of tokio and
pin-project-lite. With the helper Cargo compiled each dependency once.
All ten output files matched byte for byte. The project and standalone
checks each compiled 45 applications. The application startup check
compiled another 51. Their original validations still run.

The suite orchestration test supplies a controlled Cargo message stream.
It verifies the two saved binaries after later writes to the shared
path and requires rejection of a stale application, another manifest,
a different binary path, no application record or duplicate records.
Both preference targets passed.

### Rebuilding only affected project references

Previously adding one entry invalidated every Elixir invocation in the
project source reference build. The first hexadecimal digit of the
SHA-256 of each entry name now chooses one of sixteen groups. Each
group receives the original arguments for its members. Changing a file
invalidates every group that uses it. Changing the oracle script or its
pinned tools invalidates every group. Each entry still runs elixirc
and a separate VM. The native build receives the complete ordered list
as before. Evaluation rejects duplicate names before outputs can collide.

The original and grouped 222-entry builds ran the same names and
targets. All 222 stdout files and 222 stderr files were byte-identical.
A one-line change to dead-link kept 15 of the 16 reference derivation
paths. Its group reran 15 entries and the comparison detected exactly
the added line in dead-link.out. Another trial added three entries.
Three groups ran 46 entries. The 444 existing files were unchanged,
and the only new files were the six streams for the new programs.
These are operation counts for those edits, not a cold-build speedup.

### Grapheme break rules

The two runtime preferences share four corpus generators, one
compilation of the Elixir fixture and four runs of that fixture.
Each preference runs the native code over all 306,978 inputs. It
checks both error streams and compares the reference and native
results independently with the expected rows. The reference build
also checks the expected rows before sharing its results.

A forced rebuild reproduced the reference directory. All files in
both evidence directories matched the previous versions. Appending
one byte to each result in isolation tested four corpora, two output
streams (reference and native) and two preferences. All 16 controls
failed at the intended comparison.

Five rounds on Linux amd64 alternated the order of the two original
checks and the three replacement builds. Each instrumented output
matched its uninstrumented counterpart. The median sum of user and
system CPU time for these commands fell from 45.101 to 26.692
seconds. This includes copying the reference files. It excludes
building the compiler and the native applications.

### More Unicode comparisons

The same split covers code points, flat and improper inputs, graphemes
as binaries and character lists, emoji and titlecase. Both preferences
still check bare failures, empty error streams, the non-cluster control
and the reachability of each entry point where the original check
required them. Both read all 1,914 grapheme arguments from the saved
corpus. The emoji reference keeps its progress limit and argument
batching.

With the rule checks included, six distinct reference builds feed
twelve native comparisons. All six reproduced on forced rebuild. The
twelve evidence directories retained the same file modes and all
146 files matched the previous versions byte for byte. Appending one byte to each of eight reference outputs in turn
failed the intended comparison in both configurations. The earlier
ten pairs retained their original derivation paths.

The declared checks now inspect every pair that exposes a reference.
Evaluation requires identical reference derivations and distinct
native checks. Controls rejected a missing reference on either side,
two different reference derivations and a single native check used
for both preferences. The full declaration check verified independent
inputs for 1,626 generated programs and both stock map controls.

### Calendar fixtures with fixed inputs

Eleven more pairs share the Elixir compilation and invocation for
their fixed calendar inputs. The native and safe comparisons retain
the completed marker, empty reference stderr check, both stream
diffs and every reachability requirement. Tests that observe the
current clock continue to run their own reference.

On Linux AMD64 all eleven references reproduced on forced rebuild.
The 22 evidence directories kept their file modes and all 190 files
matched byte for byte. Appending one byte to reference stdout, native
stdout or native stderr in turn failed the corresponding diff for
each preference and each fixture, covering 66 mutations.

Five runs alternated forward and reverse order. Each round compared
the two original evidence builds per fixture with one reference and
two new comparisons. All 275 instrumented outputs matched the normal
outputs. The median sum of user and system CPU time fell from 25.035
to 13.081 seconds for these commands, including copying the reference.
Compiler and application builds are outside this measurement.

### Duration, shift and comparison fixtures

Another eleven pairs use the calendar helper for fixed date parts,
shifts, durations, formatting and comparisons. The date range warning
and day boundary checks still run their additional reference commands
in their original sandboxes.

The same rebuild, directory and corruption checks passed for these
fixtures. All 154 files in 22 evidence directories kept their contents
and modes. All 66 corruptions failed the intended diff. Five rounds in
alternating order reproduced all 275 uninstrumented outputs. Across
the two profiles, the median summed command CPU time for this group
fell from 24.315 to 12.656 seconds on Linux AMD64.

### String and codepoint references

Eight fixed-input checks share one Elixir run per fixture between
the two preferences. Both profiles retain their own native programs,
empty stderr checks, stdout comparisons and reachability assertions.
The edge case check still runs its separate bare executable.

On Linux AMD64 each reference reproduced on forced rebuild. The 16
evidence directories retained all 84 files with identical contents
and modes. Adding one byte to either program's stdout or stderr
failed the corresponding assertion in all 64 controls.

Five rounds in alternating order reproduced all 200 original outputs.
Median summed user and system CPU time for these commands dropped
from 10.773 to 5.678 seconds, including the reference copies. This
measurement excludes compiler and executable builds.

### Calendar construction and configuration

Six more fixtures reuse reference runs for date and time construction,
calendar configuration, ISO days and formatting. Tests observing UTC
now or today still run their own reference. Both profiles keep their
original comparisons and reachability assertions.

All six references reproduced on forced rebuild. The twelve evidence
directories retained all 84 files with matching contents and modes.
Corrupting each output stream separately at the point of comparison
failed all 48 controls. Five alternating rounds reproduced all 150
uninstrumented outputs. On Linux AMD64 the median sum of user and
system CPU time for these commands fell from 13.553 to 7.004 seconds,
including reference copies and excluding application builds.

### Exception, function, regex, registry and task references

Both preferences now reuse the pinned Elixir output for pure actor
exceptions, function metadata, regex inspection, registry key partitioning
and task lifecycle. Each profile still runs its native checks, including
all three worker counts for the registry and task fixtures.

Each reference reproduced on forced rebuild. All 66 files in the ten
evidence directories matched in contents and modes. Appending one byte
to reference or native stdout or stderr failed all 40 controls.

Five alternating rounds on Linux AMD64 reproduced all 125 outputs.
Median summed user and system CPU time for the commands fell from
6.484 to 3.430 seconds. This includes copying the reference results
and excludes compiling the applications.

### Fixed inputs with stdout evidence

Malformed graphemes, capitalization, POSIX and Unix calendar conversions,
duplicate registries and registry listeners use six shared reference
runs. Both preferences keep the existing evidence format. Each now
also rejects unexpected Elixir stderr. Live clock checks stay separate.

All six references reproduced on forced rebuild. All 76 files in the
twelve evidence directories retained their contents and modes. The
first corruption experiment hit read-only reference copies. With
writable copies in the controls, all 48 one-byte corruptions reached
their assertions and failed.

Five alternating rounds reproduced all 150 outputs. On Linux AMD64
median summed command CPU time fell from 8.319 to 4.552 seconds
including reference copies and excluding application builds.

### Actor checks with a separate reference per scheduler count

The map iterator, Erlang match error, I/O write and task start checks
each run a fresh Elixir VM for one, two and four schedulers. Both
runtime preferences now use the same results for the corresponding
worker count. Including three main runs and the map error banner,
this reduces Elixir invocations from 32 to 16. Both native profiles
still check each worker count and their own reachability reports.

Forced rebuilds reproduced all four references. All 142 evidence
files in the eight directories matched in contents and modes. The
122 one-byte corruptions all reached the intended checks and failed.
These covered reference and native stdout and stderr at each worker
count, all three main comparisons and the map error banner.

All 100 timed outputs matched across five alternating rounds on Linux
AMD64. Median summed user and system CPU time for the commands fell
from 22.721 to 11.730 seconds, including reference copies and
excluding application builds.

### Compiled struct, grapheme and exception fixtures

Five more pairs use shared reference builds. The struct test keeps
its compiled modules, the two grapheme tests compile in scratch
directories, and the argument and rescue tests still reject compiler
diagnostics. The Nix evaluation checked the language, Erlang flags
and crash dump settings against both original profiles for each case.

Forced rebuilds reproduced all five references. All 96 files in
the ten evidence directories matched in contents and modes. The
checks rejected one-byte changes to reference and native stdout and
stderr in all 40 controls. Both separate compiler stderr controls
failed at the empty diagnostic check.

All 125 timed outputs matched across five alternating rounds on Linux
AMD64. Median total command CPU time fell from 11.181 to 5.926 seconds,
including copies and excluding application builds.

### Task await, shutdown and yield checks

Nine fixtures keep separate runs for one, two and four workers. The
two profiles share 27 Elixir runs and two compilations. Both still
check every native program, its output and its reachability. Nix
rejects an empty table, duplicate labels and missing grapheme flags.
A graph check confirmed 74 distinct reference derivations, each
shared between two distinct evidence derivations.

Both Task references reproduced on forced rebuild. All 246 files in
the four directories matched in contents and modes. All 216 controls
rejected one-byte changes to either side's stdout or stderr in one
worker run. Forcing Elixir to exit with status 7 propagated that
status. Removing the final completion line for two workers failed
both profiles.

The first measurement script used an incorrect row count. A separate
check compared every timed output again and reconstructed the 50
samples from the command logs. After the label guards and local
argument array went in, a fresh five-round run on Linux AMD64
reproduced all 50 outputs. Median summed command CPU time fell
from 36.073 to 18.444 seconds including copies and excluding
application builds.

### Diagnostics while compiling reference fixtures

Thirty compiled calendar, struct and grapheme fixtures now require
empty compiler stderr. The ISO text fixture deliberately calls
Calendar.ISO.parse_date/1 with an integer. Keep that negative case
and require exactly one warning with the expected type diagnostic.
The color escape after the warning prefix can vary, so the test
counts warning prefixes and checks the message separately.

All 31 reference directories matched the previous contents. Both
profiles selected the same reference for each fixture. Adding a
warning failed all 31 controls. Removing the expected warning or
substituting an unrelated one failed the two ISO text controls.

### Process information and hibernation

Both profiles now share the three fixed reference calls and four
more per scheduler count. This cuts the Elixir runs from 30 to 15.
The worker loops still run every native program for one, two and
four workers. Accounting checks, wake target, alias, monitor,
group leader and reachability assertions stay in each profile.

The reference reproduced on forced rebuild and both evidence trees
matched in contents and modes across 110 files. All 114 one-byte
corruptions reached the intended checks and failed, 38 per worker
count. Five alternating rounds reproduced all 25 timed outputs on
Linux AMD64. Median summed command CPU time fell from 20.443 to
10.334 seconds including copies and excluding application builds.

### Process dictionaries and actor exception messages

Keep the main process dictionary reference and the three monitored
actor invocations. The exception message check retains both scheduler
counts, its compiled modules and the comparison between worker runs.
Sharing the two reference directories removes six Elixir runs and one
compilation. Forced rebuilds reproduced both directories.

All 58 evidence files matched in contents and modes. All 48 one-byte
corruptions failed in the intended comparisons. The 50 timed outputs
all matched in five alternating rounds on Linux AMD64. Median total
command CPU time fell from 8.220 to 4.274 seconds, including copies
and excluding application builds.

### Argument vectors in binary and Unicode checks

One table per fixture supplies each argument vector to both sides.
The binary string cases distinguish no arguments from one empty
argument. Compiled patterns retain the original input order and
append each result only after its individual comparison passes.
Improper Unicode inputs keep the limit on each command. These
three pairs now use ten Elixir invocations instead of twenty.

Forced rebuilds reproduced all three references. All 32 evidence
files matched in contents and modes. The initial control counter
also expected stderr files that these fixtures do not publish.
The corrected check verified all 40 corruptions of the two stdout
streams across ten inputs and both profiles. All 75 timed outputs
matched across five alternating rounds. Median summed command CPU
time on Linux AMD64 fell from 12.415 to 6.486 seconds, including
copies and excluding application builds.

Across the latest 13 pairs the graph removes 63 Elixir executions
and eight compilations when both profiles build from scratch.
All 80 reference pairs share one reference per pair and have two
distinct evidence derivations. The timings above measure individual
groups. A whole-suite CPU comparison is still outstanding.

### Registry startup and typed locks

Both profiles still exercise the main and invalid startup paths and
typed locks with one, two and four workers. Sharing the references
removes five Elixir calls. Both references reproduced under forced
rebuild. All 46 evidence files matched in contents and modes and
all 40 one-byte corruptions failed at the intended comparisons.
All 50 timed outputs matched. Median summed command CPU time fell
from 6.614 to 3.365 seconds over five alternating rounds on Linux
AMD64, including copies and excluding application builds.

Across these six groups of 15 pairs, the two profiles together
avoid 68 Elixir runs and eight compilations on a cold build. An
independent recount verified 588 identical files and 498 rejected
corruptions. Summing corresponding rounds from separate measurements
of these groups gives a median of 95.073 seconds of command CPU
before sharing and 48.782 after. This excludes the rest of the suite.
All 82 converted pairs keep distinct evidence derivations.

### Frontend-only reuse measurement on December 18, 2026

Measure early cutoff for a change to the frontend alone, at a revision after
the source-map fix (7ad34c8f): at the run's pinned revision 330 of the 1,614
generated trees name the packaged frontend's store path, so a frontend edit
rebuilds them even when their Rust is the same, while the run's two edits
change only the compiler's Rust; its reuse figures hold for compiler changes,
and this measurement gives the frontend's before CI's budget is decided on
them. mechatron-prime (2026-12-13): prepare the design and fixture controls
only, then send a separate request at one exact revision once Monday's
results are reviewed, with an unedited baseline at that revision, costed
apart if absent. Done 2026-12-13: the design, and controls on a fixture flake
whose eight judgments each pass or fail for their reason

### Parser push checks on December 18, 2026

Build the parser-only push gate approved on 2026-12-11: a push whose changes
the gate can show are confined to the parser is verified by the parser
checks, frontendParser and projectScheduler; CI runs the full suite on it and
a failure there blocks the next push. The corpus prerequisite landed
(704099ef..c271e74e). The fleet coordinator answered on 2026-12-12: the
fleet's dotfiles implement the tier in git-push-evidence, and the project
keeps its exact paths and checks in a tracked contract of its own, which
PROJECT_CONTRACT.md is since that day (three paths, 30 checks), marked not in
force until the gate enforces it, CI completes and reports a full
exact-commit run, and the shared contract's index names it

### Suite measurements on December 18, 2026

Prioritize test suite improvements without reducing validation. Measure
whole-suite CPU savings for the shared Elixir references and per-sandbox
Cargo reuse. The independent Erlang comparison cut ten dependency builds to
two while retaining ten applications. A change to one project fixture reran
15 of 222 references with all comparisons retained. Preserve every comparison
and failure control.

### Evidence checks on December 18, 2026

Use the inventory below to decide which of the 149 evidence pairs can
share references. If programs are grouped later, preserve each oracle
run, diff, stderr check and reachability assertion. Report the failing
case by name.

### Registry locks, unique keys, process monitors and ETS

The two profiles share seven Elixir calls across four more checks.
Both profiles retain all worker counts, the Registry shutdown output
and each application's reachability assertions. ETS lookup with a
default value still uses the matching scheduler count. Each of the
three stdout fixtures also rejects unexpected reference diagnostics.

Forced rebuilds reproduced all four references. The 84 evidence files
matched in contents and modes. The first control set combined normal
and shutdown errors and some mutations hit read-only copies. With
separate triggers and writable copies in the controls, all 88 one-byte
changes failed at the intended comparisons. Production copies and the
positive controls stayed unchanged.

All 100 timed outputs matched over five alternating rounds on Linux
AMD64. Median summed command CPU time fell from 10.262 to 5.570
seconds, including copies and excluding application builds. The
86 pairs each share their reference and retain two distinct evidence
derivations.

### Actor references and evidence inventory

Both preferences use one reference per fixture for actor map keys,
local nodes, process aliases, spawn options, system information and
unique integers. These six references run thirteen Elixir commands.
The reference and application still use matching scheduler counts for
map keys and system information. The four actor configurations for
system information include two with fewer online schedulers. Unique
integers compare ordering and distinctness, never raw identifiers.

Forced rebuilds reproduced all six references. All 84 evidence files
matched the original contents and modes across both preferences. Some
initial mutations failed at the write to a read-only copy. The controls
used writable copies and checked the identity of each rejected change.
All 86 one-byte changes to output or diagnostics reached the intended
checks. The production copies and the positive controls stayed unchanged.

Across five alternating rounds on Linux AMD64, the median summed
command CPU time for these six pairs fell from 16.853 to 8.779
seconds. The measurement includes the shared reference and copies,
and excludes application builds. All 150 timed outputs matched.
Whole-suite savings remain unmeasured.

The Linux Nix graph has 149 paired checks ending in `Evidence`. For
113 pairs the two profiles share a reference derivation and retain two
distinct comparison derivations. The 36 other pairs below were checked
against the evaluated commands. Names omit the common `Evidence` suffix.

| Count | Check names | Reason to retain or investigate |
| ---: | --- | --- |
| 2 | pathSurface, runtimeCode | These aggregate reports or test compiler diagnostics. Neither runs an inline Elixir reference. |
| 9 | calendarUTCProjections, dateTimeNow, dateTimeUtcNow, erlangClockArguments, erlangTimeOffset, operatingSystemClock, operatingSystemProcessId, processTimer, systemTimeNormalization | Keep live clock, timer and process probes in their original sandbox. Some compare properties of a reading or errors rather than literal values. |
| 17 | changeDirectory, copyFile, fileErrors, fileInfo, fileLinks, fileType, filesystemMutation, findExecutable, listDirectory, pathAbsname, pathLexical, pathWildcard, readFile, renameFile, safeRelativePath, workingDirectory, writeFile | Preserve the shared working directory or filesystem setup, including links, timestamps, search paths and unlinked directories. |
| 8 | cookedFile, dynamicFileModes, fileDescriptorInspection, fileStream, fileStreamCount, publicFileOpen, rawFile, rawFileAlias | Retain the sandbox for file and descriptor state. Any split needs separate proof of equivalent setup, cleanup and error cases. |

Recheck the inventory after changing a fixture. Compare the sorted
unshared names against the table and verify every shared reference
using the derivation paths of both preferences. A separate comparison
must remain for each preference.

### Calendar compatibility, ranges and day boundaries

Each fixture now shares compilation and both reference calls across
preferences. Each profile still checks the missing rollover callback,
the warning about descending date ranges and the actor rescue output
with one and four workers. The reference must exit with status 1
for the missing callback. Compilation must succeed without diagnostics.

All three references reproduced on forced rebuilds. The original 92
references kept their derivation paths. All 88 comparison files matched
in contents and modes, and all 56 one-byte changes to compared streams
or error headers failed at the intended checks. In five alternating
rounds on Linux AMD64, median summed command CPU time fell from 9.418
to 4.893 seconds, including references and copies. All 75 timed
outputs matched. This comparison excludes application builds.

### Atom conversions, string length and path chardata

Both preferences use the same pinned reference for each of these three
fixtures. Keep both string modes, both path argument lists and the
separate actor and native atom entry points. Binary atom conversion
intentionally passes an invalid argument. Require exactly one compiler
warning about the incompatible argument to String.to_atom/1.

All three references reproduced on forced rebuilds. The original 95
reference derivations stayed unchanged. All 56 files across the six
comparison directories matched in contents and modes. Appending one
byte independently to either side of each comparison produced all
24 expected failures. Five alternating Linux AMD64 rounds measured
median summed command CPU of 9.191 seconds before sharing and 4.884
seconds after sharing, including references and copies. All 75 timed
outputs matched. These figures exclude application builds.

### Filename, static apply and Unicode case context

Share the deterministic script output and the generated Unicode inputs.
Each profile still checks the join-only executable, unresolved apply/3
diagnostic and full casing input set. The static apply check invokes
the independent compiler directly. The reference runs separately.

All 98 earlier references retained their derivation paths. The three
new ones reproduced on forced rebuilds. All 34 files in six comparison
directories matched in contents and modes. All 12 one-byte changes to
the compared streams failed. Five alternating Linux AMD64 rounds had
median summed command CPU of 5.357 seconds before sharing and 3.267
seconds after sharing. All 75 timed outputs matched. These figures
include the reference and copy steps and exclude application builds.

### Generated inputs, device I/O and environment comparisons

For each group, the previous references retained their derivation paths
and the new references reproduced on forced rebuilds. Compare contents
and modes for every file across both profiles. Mutations append a byte
to one side of one comparison and must fail at that comparison.
The last two columns give median summed command CPU seconds over five
alternating Linux AMD64 rounds including references and copies. They
exclude application builds. Every timed output matched.

The Jaro comparison passes all 32,258 arguments, including empty
strings, and checks 32,319 output lines. Local calendar inputs use
fixed times in UTC and Eastern time, with the target rejection tests
in each profile. Normalization retains the public corpus. The binary
arity audit reads each profile's own reachability report. Unicode
conversion checks both failures, including status and error headers.

Both environment comparisons start with a fresh environment. Preserve
empty, populated and missing home values as well as invalid bytes in
variable names and values. Each profile still checks the required home.

Stream and binary input tests enumerate the same entries in both runs.
Keep redirected bytes, null inputs, EOF and stream completion checks.
The process tests and I/O option checks use one, two and four workers.
The standard option check uses two.

Binary output includes raw stderr and the sorted actor errors. Standard
input uses fresh named pipes for every runtime and worker count. Each
reader waits until both readiness lines arrive before sending an answer.
The harness compares the replies and verifies empty stderr.

| Group | Cumulative pairs | Files | Mutations rejected | Timed outputs | Before | After |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Jaro, local calendar and normalization | 104 | 56 | 20 | 75 | 61.781 | 54.803 |
| Binary conversions and Unicode errors | 106 | 48 | 20 | 50 | 8.028 | 4.740 |
| Home and environment | 108 | 38 | 20 | 50 | 6.011 | 3.156 |
| Streams, binary input and options | 111 | 192 | 76 | 75 | 24.445 | 12.699 |
| Binary output and standard input | 113 | 216 | 108 | 50 | 29.431 | 14.906 |

A direct dependency audit verified all 226 connections from comparison
derivations to their 113 references. The other 36 pairs match the
inventory above. They cover live state, shared filesystem or descriptor
setup, and two checks without an inline reference. The full suite CPU
comparison, including Cargo reuse, remains open.

### Mix project inputs to the scheduler and expander

Adding the standalone reraise program caused the expander to record
all its references again. The project search only uses direct children
of the fixture directory with a mix.exs. Nix now selects exactly those
directories and retains their full contents, including path dependencies.
The assembly of environment-lifecycle still uses appenv.

All 17 selected directories matched the original inputs byte for byte.
Editing a standalone program preserved the derivations for the scheduler,
expander comparison, oracle and reference recordings. Changing the
environment-lifecycle fixture or adding another Mix project changed
all four. A fresh reference build reproduced all 2,150 files with the
same paths, modes and bytes. The independent comparison matched all 984
modules. These checks establish cache reuse for the tested edits.
Whole-suite CPU savings still need a separate measurement.

### Standalone inputs to the expander

Use the parser's existing Elixir source filter on the expander's own
roots. The same two test runners remain excluded. The original 854
inputs included 91 files outside the discovery set. All 763 Elixir
files retained their paths and contents. A shell runner edit reused
the recording and comparison derivations. Both a change to an Elixir
program and a newly added program invalidated them.

Comparing the fresh output directly against the unfiltered reference
found identical names, bytes and modes for 2,150 files, including the
program and rejection lists and the project recordings. Pinned checks
still cover 984 modules, 178 rejections and 39 programs with warnings.

### Expander reference inputs

The first recording now separates standalone programs and the
standard library from the Mix projects. Editing one standalone
fixture reused all 22 project recordings, saving 44 Mix builds.
Editing a project reused 585 standalone, 178 rejection and one
library recording. Editing the oracle invalidated both groups.
The combined output matched the old recording across all 2,156
files, including modes. The reproducibility check still runs the
whole recorder again in a different directory and compares every
byte. It passed on all 784 recordings, including the two projects
that intentionally fail to compile.

### Alias comparison

Each program still runs in its own VM and working directory.
The alias join loads the packaged reference frontend, avoiding
recompilation of the same support modules in each of 340 VMs.
All 340 node tables were byte-identical. All file tables matched
after substituting the frontend store root alone. Both joins checked
406,425 nodes against 76,719 facts and reported zero conflicts.

For a focused Linux AMD64 comparison take every 42nd entry starting
with the first of the first 336 sorted program names. Over five
alternating rounds with two jobs, median user plus system CPU for
these eight programs was 39.486 seconds from source and 13.326
seconds packaged. All 40 pairs matched under the same path check.
This measures frame collection with the frontend already built.

### CPU cost of reference sharing and Cargo reuse on December 19, 2026

The comparison measured every affected command in the suite inventory
on Linux AMD64 with both default and preferSafe configurations. Each
cell sums user and system CPU seconds inside the Nix build commands.

| Work | Separate | Shared | Saved |
| --- | ---: | ---: | ---: |
| 113 reference groups and their comparisons | 514.643 | 293.353 | 221.290 |
| 10 Cargo sandboxes, default | 3,756.681 | 2,752.604 | 1,004.077 |
| 10 Cargo sandboxes, preferSafe | 3,611.362 | 2,684.574 | 926.788 |
| Total measured commands | 7,882.686 | 5,730.531 | 2,152.155 |

This saves 35.9 CPU minutes, 27.3% of the work measured. The denominator
excludes unrelated tests, building prerequisites, fetching inputs and
the Nix scheduler. It cannot predict end-to-end elapsed time.

For each reference pair run two separately built oracles and both
comparisons, then one shared oracle and the same two comparisons. For
Cargo, change only the target directory between one per application
and one per sandbox. Use the same compiler and inputs on each side,
alternate the build order, and retain the independent profile builds.
The measurements included 791 reference and comparison commands and
40 Cargo commands. All 20 Cargo pairs consumed less CPU with reuse.

The audit checked inventory membership, exit status and matching CPU
models. Recursive diffs and Nix path hashes matched for 452 reference
and comparison output pairs and 40 Cargo product and script pairs.
Two preliminary comparison outputs matched as well. Their timings are
excluded. Every program, worker count and rejection check still runs.

### Fresh application builds on Linux AMD64

The independent test helper shares a Cargo target directory. Each
fixture has to produce a fresh application from its own manifest.
Set `CARGO_INCREMENTAL=0` on that Cargo invocation only. This avoids
writing rustc incremental state while retaining the shared dependency
artifacts and the full development profile. The harness checks the
manifest, executable and freshness for every build. The setup check
uses a distinct failure status so a missing environment setting cannot
satisfy a test for a rejected artifact.

The sample comprises kept-native, module-exports-native,
server-supervisor-choice, server-forwarded-callback,
server-system-replace-wide and server-alias-packets. Use the project
source script and the same compiler in each pair. Each sample starts
with a new target directory shared between its six applications.
Run the old helper, new helper, new helper and old helper in order,
three times per profile. The table sums user and system CPU seconds
for six samples per helper with three Cargo jobs. The percentage
applies to these fixtures only.

| Profile | Prior helper | New helper | Reduction |
| --- | ---: | ---: | ---: |
| default | 252.626 | 196.913 | 22.1% |
| safe | 265.230 | 214.737 | 19.0% |

All 144 builds produced fresh binaries with matching features, debug
assertions, overflow checks and full debug information. Each sample
checked for incremental files in the old build and their absence in
the new one. All actor tests checked both streams with one, two and
four workers. The 144 output and error pairs matched the reference.

### Dependency reuse across fixture directories

The independent test helper chose its Cargo target directory at
invocation. Entering a subdirectory gave the same sandbox another
cache. Choose the directory when sourcing the helper. Every package
still requires a fresh application artifact from the requested manifest
and makes a private copy before another build can replace the binary.

In a Nix comparison with two GenServer applications under different
working directories, Cargo compiled five dependencies for each program
before this change. It compiled five for the first and reused all five
for the second afterward. Both programs rebuilt their application crate.
The dependency identities and output matched. Both private copies ran
again after the second build and kept their distinct results. The
orchestration control rejects the previous directory selection, stale
or foreign applications, wrong executables, missing and duplicate records.

### Entry checks on a single source snapshot

The position fixture changes seven times per target. Each group of
requests shares a Rust source capture for exactly one version of that
project and one target. A new invocation reads the next version. Entry
selection, configuration analysis, arithmetic warnings and target checks
run again for each request. The compiler resets the set of mutable
settings before analyzing each entry.

The internal `analyze-entries` driver emits one JSON record per request,
including its action, entry, status, diagnostics and optional report.
Source and protocol failures stop the batch. The test checks the number
and order of records and the existing module, line, column and diagnostic
expectations. Emitted source and the control-flow join still use the
individual commands. A small differential fixture exercises repeated
entries, source warnings, reachability-dependent warnings, a missing entry
and warning escalation against individual invocations on both targets.

In one Linux AMD64 comparison, the 1,036 requests across both targets
produced identical reports, diagnostics and statuses in both orders. The
comparison parsed the JSON and sorted object keys, preserving arrays.
The four separate checks also passed. Deliberately dropping, duplicating
or reordering reports and changing a column, atom, status, diagnostic,
module or configuration key caused the assertions to fail.

| Optimized compiler CPU seconds | Separate invocations | Shared capture | Reverse order |
| --- | ---: | ---: | ---: |
| Native, 518 entries | 569.993 | 21.520 | 20.514 |
| Actor, 518 entries | 573.777 | 23.985 | 23.417 |

These are user and system CPU seconds for the compiler commands, including
startup and output. They exclude JSON comparison, the four direct checks
and the added warning fixture. The separate invocations used the previous
compiler on the same inputs. This sample measures the position fixture
only. The two packaged compilers occupied 12,588,024 and 13,190,168 bytes
respectively. Generated sources, role tables and streams stayed identical
for the 262 isolated source builds.

### Keeping the position driver internal

The unlabeled GNU test compiler enables the entry-checks feature. The
packaged Linux x86-64 compiler rejects the internal command with exit
status 2. With the adjacent-fragment fix in both builds, disabling
the driver reduced the packaged binary from 13190808 to 12588408
bytes, a difference of 602400 bytes.

All 1,088 position assertions passed with the internal compiler. They
also passed when the individual commands used the packaged compiler
and the multi-entry requests used the test compiler. This includes
normal and strict warning comparisons for native and actor targets.
Across 60 native and 202 actor builds in isolation, the generated
files, source roles, standard output and diagnostics matched the
package with the driver enabled byte for byte.
