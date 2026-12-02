# Check timeouts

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
