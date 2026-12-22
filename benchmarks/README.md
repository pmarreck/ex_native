# Compare ExNative with Elixir

Run from the repository on Linux.

```sh
./bm
./bm --samples 9 --cores 128 --json /tmp/exnative-benchmark.json
```

The suite builds the native and actor workloads with the same Rust
compiler that `nix build` packages. This includes the pinned math sources
for trigonometric sums. Elixir runs the benchmark driver and the two
reference modes.

The suite builds standalone `--fast` executables and runs the same workloads
with pinned Elixir from source and from precompiled BEAM files. The default
takes five fresh samples for each launch mode with affinity to one and up to
twelve logical CPUs. `--cores` sets the second count. All three use the same
CPUs and worker or scheduler count. Each sample must return the expected
warmup and work checksums. `--json` records the raw samples, executable sizes,
arguments, and exact CPU sets in a new file.

First output is measured from launching the process to observing its first
stdout line. It includes program loading, startup, and stdout delivery.
Elixir starts the VM in both modes and either compiles the source at launch
or loads the precompiled modules. These are fresh-process timings with
ordinary filesystem caching. Native builds and the separate BEAM build
finish before the measurements. Each program then does warmup work in the
same process. The warmed interval runs from the warmup checksum to the final
checksum. It excludes warmup and includes the output observation latency.

Build wall times are reported separately: one `exn build` invocation per
workload, and one `elixirc` invocation for all unique source files together.
They include process startup, frontend and toolchain work, linking, and any
artifact-cache lookup. Existing caches are not cleared, so these are not
controlled cold-build measurements or comparable per-module compile costs.
The JSON records the build CPU allowance. Workload builds run sequentially.
Cargo and Nix can build independent dependencies concurrently; actual internal
worker counts are not measured. The generated `--fast` Rust profile currently
uses optimization level 3, one code-generation unit, and fat LTO. More code-
generation units or different LTO settings may improve compilation parallelism
at a cost to execution speed or size; that tradeoff has not been qualified.

The workloads count primes by trial division, sum 2D distances with
`:math.sqrt/1`, split and assemble UTF-8 packets, decode fixed-width binary
records, exchange messages between two actors, and distribute Mandelbrot
rows across 128 actors. The distance check compares the final IEEE 754
bits after summing 2,000,000 point distances. The speedup
column divides Elixir's warmed median by ExNative's, so a value below
`1.00x` means ExNative took longer. ExNative's scheduling is cooperative.
CPU-heavy actors can occupy a worker until they yield.

The suite also measures repeated binary appends, dispatch on literal binary
prefixes, and record decoding from an unaligned binary view. List
pipelines (map, filter, reduce, append, reverse, comprehension, flatten) and
updates to a four-level nested map, `put_in` and `update_in` paths, list sorting and summing, integer loops with bit operations, large maps, and trigonometric sums are measured too. Set
`EXN_BENCH_COMPILER` to an absolute compiler path to compare compiler snapshots
with the same harness, source, inputs, and CPU settings. The default is `exn`.

The record benchmark decodes 45,000 packets of 128 records per measured
launch. The longer interval reduces the effect of stdout observation
latency on the checksum timing.

Standard and `--fast` actor builds isolate unwinding Rust panics. A native
segfault can terminate the whole process, including all of its actors.
The same applies to a crash in an Erlang NIF inside the BEAM. A separate OS
process gives native code a memory isolation and restart boundary.
[Erlang NIF crash behavior](https://www.erlang.org/doc/apps/erts/erl_nif.html)

## Matched r392 run

ExNative `r392-235b7b` ran with `--fast` on an AMD Ryzen Threadripper
3990X using CPU 32 and CPUs 32 through 43. It matched Elixir 1.20.5 and
OTP 28.5.0.8 in all 324 launches. The 2D distance program first printed
after a median 8.19 ms in ExNative, 413.06 ms in Elixir from source, and
247.53 ms in precompiled BEAM on one CPU.
[Latest warmed medians](../README.md#performance)

```sh
taskset -c 32-44 ./bm --samples 9 --cores 12 --json /tmp/exnative-performance.json
```

## Binary optimization development run

Five optimization snapshots and the final guarded compiler ran sequentially with `--fast`, Elixir 1.20.5 and
OTP 28.5.0.8, and affinity to CPU 32 or CPUs 32 through 43 on the same
Threadripper 3990X host. Each snapshot verified 270 fresh launches across
all nine workloads, both CPU counts, and three runtimes. Each table cell
is a median of five warmed observations in milliseconds. These binary
workloads are sequential; allowing twelve CPUs does not parallelize them.

The baseline compiler was `r392-235b7b`. The intermediate development
compilers reported `revision unavailable`; their binary SHA-256 fingerprints
are retained with the raw reports, rather than assigning them release labels.
The successive changes were private tail-descriptor reuse, retaining constant
field offsets, transferring an exclusively used append prefix, and combining
adjacent fixed-field bounds checks. Literal, guard, and decoder checks stop
bounds combining. Retained or escaping binary aliases keep ordinary values.
The final guard changes prioritize one reuse strategy when input scanning and
output appending coexist, and retain the wide slice fallback when a compact
view offset would overflow. The final run includes those correctness changes.


Allowed CPUs: 1

| Workload | Before | Tail reuse | Constant offsets | Owned append | Combined bounds | Final guards | BEAM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| UTF-8 split and join | 41.75 | 40.68 | 40.27 | 45.58 | 39.96 | 45.93 | 76.95 |
| binary record decoding | 157.60 | 95.74 | 101.79 | 108.50 | 66.59 | 71.10 | 29.74 |
| binary append and checksum | 7679.21 | 8928.21 | 7506.68 | 150.10 | 139.32 | 172.22 | 75.95 |
| binary literal dispatch | 343.69 | 217.74 | 220.38 | 225.69 | 215.93 | 224.49 | 58.37 |
| unaligned binary decoding | 225.94 | 108.16 | 130.10 | 111.18 | 85.42 | 83.85 | 29.80 |

Allowed CPUs: 12

| Workload | Before | Tail reuse | Constant offsets | Owned append | Combined bounds | Final guards | BEAM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| UTF-8 split and join | 41.44 | 40.75 | 40.52 | 45.74 | 40.29 | 40.11 | 76.52 |
| binary record decoding | 158.59 | 96.34 | 101.79 | 117.75 | 66.61 | 77.23 | 32.27 |
| binary append and checksum | 7503.18 | 8217.63 | 7525.32 | 142.24 | 138.73 | 182.34 | 64.89 |
| binary literal dispatch | 345.58 | 218.57 | 240.72 | 237.50 | 216.55 | 218.92 | 60.81 |
| unaligned binary decoding | 224.92 | 106.43 | 101.95 | 108.41 | 85.39 | 83.77 | 30.30 |

The append case constructs 32,768 two-byte fields per packet and consumes all
of them in a checksum, for 150 packets in the measured interval. Its large
improvement includes the decoder changes; the owned-append column isolates
ownership transfer after those earlier changes. The old loop repeatedly
copied its growing prefix. The new loop allows the existing writer to reuse
a uniquely owned buffer. It still pays runtime and allocation overhead.

Constant offsets did not show an independent speed win. They expose fixed
loads and enable the later bounds combining. The final aligned and unaligned
record medians improved by about 2.22x and 2.69x on one CPU. BEAM still led
record decoding, unaligned decoding, literal dispatch, and append/checksum.
UTF-8 split and join remained around 40 to 46 ms in the baseline and final
snapshots. This pass does not establish parity with BEAM's binary handling.

Other builds were active on the host. The intermediate fluctuations, including
the append slowdown before ownership transfer, should not be interpreted as
isolated causal estimates or statistical significance. Reports retain every
sample and each stage's contemporaneous BEAM observations. SIMD was deferred:
these loops retain ordered matching and checked arbitrary-precision arithmetic;
safe vector reductions need additional proofs about effects and integer ranges.

[Baseline](results/2026-11-26-binary/before.json) ·
[Tail reuse](results/2026-11-26-binary/step1.json) ·
[Constant offsets](results/2026-11-26-binary/step2.json) ·
[Owned append](results/2026-11-26-binary/step3.json) ·
[Combined bounds](results/2026-11-26-binary/step4.json) ·
[Final guards](results/2026-11-26-binary/final.json) ·
[Compiler fingerprints](results/2026-11-26-binary/compiler-sha256.tsv)

## Build wall-time observations

The build-timing validation run made one build invocation for each workload,
under active host load with 128 CPUs allowed. This is the CPU allowance, not
an observed internal thread count. Existing toolchain and artifact caches were
not cleared. Timings include frontend startup, Cargo/linking when required,
Nix scheduling or cache lookup, and command overhead. They are single wall-time
observations, not medians or controlled cold-build results.

| Native workload | Build invocation wall time (ms) |
| --- | ---: |
| prime counting | 12734.82 |
| 2D distance sums | 10785.84 |
| UTF-8 split and join | 12352.34 |
| binary record decoding | 11648.35 |
| mailbox round trips | 4311.07 |
| actor Mandelbrot | 3335.27 |
| binary append and checksum | 10177.48 |
| binary literal dispatch | 17408.98 |
| unaligned binary decoding | 15143.13 |
One `elixirc` invocation compiled all three workload source files together in
642.06 ms. That build scope differs from nine independent native executables,
so the table does not imply a per-module compilation speed ratio. Compiling
through Rust has costs that are separate from the resulting executable's
startup and warmed execution. Parallel build scaling and controlled cache
experiments remain on the plan.

[Raw build and validation observations](results/2026-11-26-binary/build-timing.json)

## Earlier r383 run

ExNative `r383-a024c2` ran with `--fast` on Linux AMD64 with an AMD
Ryzen Threadripper 3990X. Stock Elixir used Elixir 1.20.5 and OTP 28.5.0.8.
Each of 270 launches had to print the expected warmup and work checksums
and exit successfully. The one-CPU comparison used CPU 16. The twelve-CPU
comparison used CPUs 16 through 27. Each cell gives the median observation
in milliseconds across nine fresh launches per runtime. Native launches
used a previously built application. Precompiled Elixir launches loaded the
previously compiled BEAM files and still started a VM for each sample.

```sh
taskset -c 16-28 ./bm --samples 9 --cores 12 --json /tmp/exnative-performance.json
```

| Workload | CPUs | ExNative first output | Elixir source first output | Precompiled BEAM first output | ExNative warmed | Elixir source warmed | Precompiled BEAM warmed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| prime counting | 1 | 19.068 | 418.677 | 258.027 | 25.856 | 25.687 | 26.014 |
| prime counting | 12 | 16.078 | 402.312 | 241.636 | 25.621 | 25.602 | 25.862 |
| UTF-8 split and join | 1 | 15.717 | 443.144 | 271.114 | 45.074 | 68.014 | 73.718 |
| UTF-8 split and join | 12 | 14.247 | 516.501 | 300.546 | 45.827 | 71.69 | 76.875 |
| binary record decoding | 1 | 16.072 | 484.723 | 301.607 | 217.243 | 30.532 | 29.991 |
| binary record decoding | 12 | 20.486 | 499.742 | 295.009 | 212.039 | 29.585 | 29.92 |
| mailbox round trips | 1 | 8.354 | 440.008 | 283.165 | 21.523 | 20.254 | 20.163 |
| mailbox round trips | 12 | 27.486 | 445.693 | 269.823 | 28.598 | 20.466 | 20.729 |
| actor Mandelbrot | 1 | 13.899 | 481.161 | 308.68 | 198.492 | 845.011 | 834.756 |
| actor Mandelbrot | 12 | 21.355 | 464.119 | 269.407 | 24.431 | 95.265 | 95.036 |

Other work was active on the host. The previous `r376-dc499f` run
gave one-CPU warmed prime medians of 25.78 and 25.99 ms and twelve-CPU
Mandelbrot medians of 28.51 and 98.57 ms for ExNative and precompiled
BEAM. First-output measurements vary with host activity and CPU affinity.

### What the profiles changed

- The original trial-division loop spent substantial time on generic
  atom equality and signed remainder. Direct equality for typed atoms and
  direct numeric guard comparisons brought 150,000-candidate trial division
  to parity. In a separate one-CPU twelve-sample run with 600,000
  candidates, the optimized executable took 172.5 ms, the prior executable
  took 322.0 ms, and precompiled BEAM took 178.4 ms.
- Borrowed length checks, aligned integer loads, and shared aligned tail
  views reduced 5.76 million record decodes from 510.8 to 227.9 ms in a
  twelve-sample one-CPU comparison. Precompiled BEAM took 29.3 ms. This
  remains the largest warmed performance gap in this suite. A later
  paired test measured 230.4 to 204.7 ms after borrowing the binary tail.
  The executable shrank by 64 bytes and precompiled BEAM took 29.4 ms.
- Scheduling the root actor on a Tokio worker cut cross-thread wakeups.
  An independent twelve-worker comparison measured 528.6 to 28.3 ms for
  mailbox round trips. Precompiled BEAM took 21.8 ms. The original native
  time varied substantially across cohorts. The one-worker path remained
  near parity.

### Speed-first compilation

The reference run above used Rust's size-first optimization for `--fast`.
Rebuilding the same emitted Rust from `r387-2ac91d` with optimization level 3
and the same allocator gave the following one-CPU results. Each cell is the
median warmed time in milliseconds across nine interleaved launches on a
Ryzen Threadripper 3990X. The Elixir column uses precompiled BEAM files from
the same source with Elixir 1.20.5 and OTP 28.5.0.8. Each launch verified the
warmup and work checksums.

| Workload | Size-first Rust | Speed-first Rust | Precompiled BEAM |
| --- | ---: | ---: | ---: |
| Prime counting, 150,000 candidates | 25.57 | 24.79 | 25.62 |
| Prime counting, 600,000 candidates | 168.33 | 166.91 | 174.46 |
| 2D distance sums | 66.35 | 48.10 | 77.95 |
| UTF-8 split and join | 43.29 | 40.42 | 70.73 |
| Binary record decoding | 200.83 | 169.03 | 28.89 |
| Mandelbrot, 128 actors | 191.67 | 151.70 | 776.48 |

The speed-first binaries grew by 4% to 12%. `--fast` now uses level 3.
The `--release` and `--small` profiles retain size-first optimization.
A separate record decoding experiment used the size-first build and removed
one redundant clone of each binary tail. The median fell from 202.89 to
191.81 ms on one CPU and the executable shrank by 64 bytes.

## HTTP loopback

```sh
./bm http
./bm http --samples 7 --requests 3000 --warmup 300 --cores 12 --json /tmp/exnative-http.json
```

The optional HTTP suite compares the optimized ExNative actor example with
a Mix release of a Phoenix endpoint using Bandit. The release pins Phoenix
1.8.17, Bandit 1.15.0, Elixir 1.20.5, and OTP 28.5.0.8. Builds run before
measurement. [Phoenix 1.8.17](https://hex.pm/packages/phoenix/1.8.17) · [Bandit 1.15.0](https://hex.pm/packages/bandit/1.15.0)

The same client sends HTTP/1.1 `GET /` on an ephemeral IPv4 loopback
connection, checks status 200 and the exact three-byte plaintext body, and
waits for TCP EOF. Both servers serve one connection at a time, including
at the multicore setting. The driver uses Linux `taskset` to pin both
servers to matching logical CPU sets and reserves a separate client CPU.
The default runs one CPU and up to twelve server CPUs after reserving the
client. `PERFORMANCE_CPUS` selects a pool using Linux CPU list syntax.

Each fresh server runs warmup requests before the timed interval. Startup
ends when the driver receives the first complete stdout line with the
bound port. The interval includes process launch and stdout delivery.
Latency measures connect through TCP EOF, and requests per second includes
driver-side response verification. The table shows per-run p50 and p99
latencies and rate, followed by medians across fresh runs. The optional
JSON includes raw request samples, CPU masks, release pins, and timing
units. A protocol failure exits with an error before producing a report.

This scope covers a small HTTP/1.1 workload using a Phoenix endpoint and
a minimal ExNative HTTP example, with a fresh TCP connection per request.
TLS, HTTP/2, persistent connections and concurrent request capacity need
different workloads. The default `./bm` suite keeps its existing workloads
and dependencies.

### HTTP reference run

ExNative `r376-dc499f` ran on an AMD Ryzen Threadripper 3990X with nine launches
per endpoint and CPU count, 250 warmup requests and 2,000 timed requests
per launch, and a dedicated client CPU. All 72,000 timed responses passed
validation. These are medians across launches.

| Server | Server CPUs | First ready line (ms) | Requests/s | p50 (ms) | p99 (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| ExNative | 1 | 3.409 | 6,992 | 0.127 | 0.192 |
| Phoenix | 1 | 356.885 | 3,529 | 0.239 | 0.997 |
| ExNative | 12 | 4.569 | 7,030 | 0.131 | 0.178 |
| Phoenix | 12 | 345.099 | 4,014 | 0.229 | 0.329 |

Other work was active on the host. On one CPU, ExNative startup ranged
from 3.1 to 6.1 ms and Phoenix startup from 347.9 to 442.5 ms. The
corresponding throughput ranges were 5,523 to 7,199 and 2,895 to 4,048
requests/s. With one connection in flight, additional scheduler threads
have limited opportunity to increase throughput.

```sh
PERFORMANCE_CPUS=32-44 ./bm http --samples 9 --requests 2000 \
  --warmup 250 --cores 12 --json /tmp/exnative-http.json
```

## Reference run

These source-launch results predate the precompiled BEAM baseline and used
450 packets per record-decoding sample. They
are medians from five fresh launches per runtime on linux-amd64
with an AMD Ryzen Threadripper 3990X. The run used ExNative
`r258-d84509` with `--fast`, Elixir 1.20.5, and OTP 28.5.0.8.
Each pair is ExNative / Elixir in milliseconds.

| Workload | CPUs | First output | Warmed |
| --- | ---: | ---: | ---: |
| Prime counting | 1 | 9.295 / 401.723 | 48.050 / 25.126 |
| Prime counting | 12 | 7.838 / 390.587 | 47.067 / 25.079 |
| UTF-8 split and join | 1 | 6.903 / 400.070 | 50.244 / 66.210 |
| UTF-8 split and join | 12 | 9.943 / 388.664 | 47.173 / 68.061 |
| Binary record decoding | 1 | 8.127 / 400.832 | 5.146 / 0.315 |
| Binary record decoding | 12 | 8.288 / 383.023 | 5.181 / 0.312 |
| Mailbox round trips | 1 | 8.280 / 387.733 | 20.379 / 20.023 |
| Mailbox round trips | 12 | 15.098 / 372.955 | 451.948 / 27.571 |
| Actor Mandelbrot | 1 | 3.965 / 402.035 | 270.595 / 776.398 |
| Actor Mandelbrot | 12 | 8.305 / 376.272 | 29.840 / 90.773 |

The preceding release, `r256-e8f68a`, needed 336.920 ms for the
single-CPU mailbox workload. Running the root and children on the same
thread with one worker reduced that median to 20.379 ms.

A separate five-launch run of `r256-e8f68a` at 128 logical CPUs measured the
Mandelbrot workload at 15.440 / 519.802 ms to first output and 16.708 /
29.957 ms warmed. Its matching single-CPU warmed medians were 278.367 /
784.040 ms.
## Supervised prime job

The [job runner benchmark](job-runner.exs) compares the same trial-division
function on pinned BEAM and through a persistent ExNative worker supervised
by BEAM. Each job counts the 78,498 primes through 1,000,000. The native
measurement includes the synchronous GenServer call and packet-4 ETF round
trip. The benchmark warms each engine three times and verifies every result.
It reports 11 alternating-order samples per engine. Worker startup is outside
the timed interval.

```sh
prime_worker=$(nix build .#prime-job-worker --no-link --print-out-paths)
nix develop --command taskset -c 63 env ERL_FLAGS='+S 1:1' elixir \
  -r examples/job-runner.ex -r examples/prime-job.ex \
  benchmarks/job-runner.exs "$prime_worker"
```

Measured on Linux amd64, AMD Ryzen Threadripper 3990X, Elixir 1.20.5 and OTP
28.5.0.8, with 1 or 12 available physical cores. Each run had one job in
flight. Times are median wall milliseconds with minimum and maximum in
parentheses.

| Cores | Direct BEAM | Supervised native |
| ---: | ---: | ---: |
| 1 | 332.20 (331.54–333.31) | 329.90 (329.47–330.86) |
| 12 | 331.31 (330.51–333.10) | 331.35 (328.88–335.29) |
