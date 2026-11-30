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
- The frontend runs through `Command::output()`, which drains stdout and
  stderr concurrently with stdin closed, so a pipe deadlock between the
  compiler and the Elixir frontend is ruled out.

Not established: where the 90 s went. GNU timeout signaled the whole process
group, so nothing recorded the processes' states.

Response: `tests/cli-helpers.sh` now runs each command under a wrapper that
timeout signals alone (`--foreground`). Before ending the command's
processes, the wrapper prints each one's scheduling state, kernel wait
channel, CPU ticks, major page faults and thread states, with the machine's
load and pressure. A recurrence will show whether the processes were stalled
on IO (state D, rising major faults), deadlocked (state S on a futex with no
CPU), or computing (state R with CPU ticks).

The PLAN item stays open until the cause is understood and addressed, with
verification that distinguishes the faulty behavior from the correction.
Passing reruns can describe an observed rate; they cannot explain or close an
intermittent failure. Do not normalize this incident with retries, longer
deadlines, skips or weaker assertions.
