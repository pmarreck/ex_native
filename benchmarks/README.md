# Compare ExNative with Elixir

Run from the repository on Linux.

```sh
./bm
./bm --samples 9 --cores 128 --json /tmp/exnative-benchmark.json
```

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

The workloads count primes by trial division, sum 2D distances with
`:math.sqrt/1`, split and assemble UTF-8 packets, decode fixed-width binary
records, exchange messages between two actors, and distribute Mandelbrot
rows across 128 actors. The distance check compares the final IEEE 754
bits after summing 2,000,000 point distances. The speedup
column divides Elixir's warmed median by ExNative's, so a value below
`1.00x` means ExNative took longer. ExNative's scheduling is cooperative.
CPU-heavy actors can occupy a worker until they yield.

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
