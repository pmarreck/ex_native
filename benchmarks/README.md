# Compare ExNative with Elixir

Run from the repository on Linux.

```sh
./bm
./bm --samples 9 --cores 128 --json /tmp/exnative-benchmark.json
```

The suite builds standalone `--fast` executables and runs the same source
with pinned Elixir. The default takes five fresh samples for each runtime
with affinity to one and up to twelve logical CPUs. `--cores` sets the second count.
Each pair uses the same CPUs and worker or scheduler count. Each sample
must return the expected warmup and work checksums. `--json` records the raw
samples, executable sizes, arguments, and exact CPU sets in a new file.

First output is measured from launching the process to observing its first
stdout line. It includes program loading, startup, and stdout delivery.
Elixir's launch includes starting the VM and loading the source fixture.
These are fresh-process timings with ordinary filesystem caching. A
precompiled BEAM release has a different startup path.
Compiler and application build times occur before the measurements. Each
program then does warmup work in the same process. The warmed interval runs
from the warmup checksum to the final checksum. It excludes warmup and
includes the output observation latency.

The workloads count primes by trial division, split and assemble UTF-8
packets, decode fixed-width binary records, exchange messages between two
actors, and distribute Mandelbrot rows across 128 actors. The speedup
column divides Elixir's warmed median by ExNative's, so a value below
`1.00x` means ExNative took longer. ExNative's scheduling is cooperative.
CPU-heavy actors can occupy a worker until they yield.

Standard and `--fast` actor builds isolate unwinding Rust panics. A native
segfault can terminate the whole process, including all of its actors.
The same applies to a crash in an Erlang NIF inside the BEAM. A separate OS
process gives native code a memory isolation and restart boundary.
[Erlang NIF crash behavior](https://www.erlang.org/doc/apps/erts/erl_nif.html)

The HTTP comparison with Phoenix is pending an ExNative HTTP endpoint.
The current actor target rejects `:gen_tcp.listen/2`.

## Reference run

These are medians from five fresh launches per runtime on linux-amd64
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
