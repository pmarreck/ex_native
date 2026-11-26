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

The workloads count primes by trial division, split and assemble UTF-8
packets, decode fixed-width binary records, exchange messages between two
actors, and distribute Mandelbrot rows across 128 actors. The speedup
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

One Linux amd64 run on an AMD Ryzen Threadripper 3990X used nine launches
per endpoint and CPU count, 250 warmup requests and 2,000 timed requests
per launch, and a dedicated client CPU. All 72,000 timed responses passed
validation. These are medians across launches.

| Server | Server CPUs | First ready line (ms) | Requests/s | p50 (ms) | p99 (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| ExNative | 1 | 3.357 | 6,691 | 0.126 | 0.419 |
| Phoenix | 1 | 349.097 | 3,614 | 0.236 | 0.855 |
| ExNative | 12 | 4.450 | 6,770 | 0.134 | 0.212 |
| Phoenix | 12 | 364.501 | 3,744 | 0.230 | 0.736 |

Other work was active on the host. On one CPU, ExNative startup ranged
from 2.9 to 9.8 ms and Phoenix startup from 340.9 to 372.8 ms. The
corresponding throughput ranges were 6,270 to 7,407 and 3,496 to 3,813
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
