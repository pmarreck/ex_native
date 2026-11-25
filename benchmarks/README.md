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
