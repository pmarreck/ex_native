# ExNative

ExNative compiles a statically analyzable subset of Elixir to standalone
executables. Use it for command-line programs, numeric and binary workloads,
and concurrent services whose reached calls and data layouts can be resolved
at build time. The resulting program starts directly on its target platform.

The compiler uses pinned Elixir 1.20.5 and Erlang/OTP 28.5.0.8 to expand source
and macros. It analyzes the expanded program, emits typed Rust, and builds the
application with the locked toolchain. The linker inputs include the runtime
features and libraries reached from the entry point. Regular Elixir code can
call reached library definitions and native operation adapters.
[Specification](docs/ExNative-SPEC.md) · [Compatibility matrix](docs/compatibility.md)

## Build and run

On a Linux AMD64 development host, build with Nix. The build writes a regular
executable at `./bin/exn`.

```sh
./build
./bin/exn version --verbose
work=$(mktemp -d)
./bin/exn build examples/binary-codec.ex --native --small --out "$work/codec"
"$work/codec" roundtrip café
./bin/exn run examples/binary-codec.ex --native --small -- roundtrip café
```

`exn build` creates an executable. `exn run` builds and runs the program and
passes arguments after `--` to `System.argv/0`. Sources can use `.ex`, `.exs`,
or `.exn`. The compiler accepts a unique public `main/0`. An `.exs` or
`.exn` script can also end with a direct zero-argument call to a module
defined in that file. Use `--entry Module.function/0` to choose explicitly.
The `.exn` extension can identify source that uses APIs such as ExNative FFI.
[Runnable examples](examples/README.md)

The development compiler invokes Nix during application builds. The
portable SDKs bundle the frontend, toolchain, and supported libraries for
offline builds on hosts without a Nix installation.
Linux SDK builds and standalone deployment have been tested with the Nix
store unavailable. A development build can publish an output link into the
Nix store. To copy that application for deployment, copy the executable
bytes with `cp -L`.

Use `--release` for an optimized build. On supported Linux targets, `--small`
uses a compact Rust standard library. `--fast` optimizes for execution speed
and uses mimalloc, with a possible increase in executable size.
Linux applications link musl by default. The Linux AMD64 `--dynamic` option
uses the host's glibc loader and enables shared-library FFI.

## Compatibility

| Area | Verified scope |
| --- | --- |
| Language | Macro expansion, selected built-in and custom sigils, default arguments, lexical closures, pattern matching, guards, `with`, comprehensions, and the listed exception and tail-call forms. |
| Data and libraries | Checked integers with overflow promotion, IEEE floats, portable `:math`, byte and bitstring layouts, Unicode, PCRE2, typed `Enum` and `Stream` operations, and finite protocol dispatch. |
| Concurrency | Cooperative actors, selective receive, links and monitors, supervision, worker controls, and passive IPv4 TCP and UDP. |
| BEAM interoperability | Framed ETF messages with typed payloads. Opaque PIDs, references, and functions can travel back to BEAM with their original bytes. |
| C interoperability | Declared scalar and struct calls, borrowed binary buffers, selected callbacks, static linkage, and the supported Linux AMD64 dynamic loader. |

The matrix names the supported APIs, layouts, profiles, and differential
fixtures. Dynamic code evaluation, distributed Erlang, ETS, process
dictionaries, native ports and transparent NIF loading are outside the
version-1 scope. General Mix and OTP applications can reach unsupported
operations. Reached incompatibilities produce source diagnostics.
The suite runs 234 selected cases from pinned Elixir’s own tests
against native builds.
[Supported APIs and limits](docs/compatibility.md)

ExNative uses the same `:math` implementation across both Linux link
modes. Stock OTP uses the platform math library. The linked Elixir example
shows six inputs with a one-ULP result difference between pinned glibc and
musl builds. [Runnable libc comparison](examples/math-libc.md)

## Actors

```sh
./bin/exn build examples/parallel-mandelbrot.ex --actor --fast --out "$work/mandelbrot"
EXN_WORKER_THREADS=1 "$work/mandelbrot" 2048 360 256
EXN_WORKER_THREADS=128 "$work/mandelbrot" 2048 360 256
```

The application takes the square image side length, iteration limit, and
actor count. The worker count controls the scheduler.
An explicit `exn run --workers N` wins over
`EXN_WORKER_THREADS`, followed by the recognized Erlang scheduler flags,
`TOKIO_WORKER_THREADS`, and the build default. The scheduler detects the
available CPUs when these are absent. It is cooperative, so a long-running
actor can occupy a worker until it yields.
[Worker settings and actor examples](examples/README.md#actors)

The actor runtime handles supported source failures. Standard and
`--fast` builds isolate unwinding Rust panics to the failing actor.
All actors in an executable share its OS process.
A native segmentation fault can terminate that process and all of its actors.
The test suite exercises this with a real fault. C FFI inherits the
process-level fault boundary. [Actor fault model](docs/ExNative-SPEC.md#12-links-monitors-exits-and-failure-isolation)

## Performance

The benchmark run used ExNative `r383-a024c2` on Linux AMD64 with an
AMD Ryzen Threadripper 3990X and the `--fast` profile. Stock Elixir used
Elixir 1.20.5 and OTP 28.5.0.8. Each runtime used the same input and CPU
affinity, completed warmup in the same process, and had to produce both
expected checksums.
The precompiled comparison excludes source compilation from launch.

On one CPU, the prime program first printed after a median 19.07 ms in
ExNative, 418.68 ms in Elixir from source, and 258.03 ms in Elixir with
precompiled BEAM files. Startup varied across pools and with host load.

| Workload | CPUs | ExNative warmed (ms) | Precompiled BEAM warmed (ms) |
| --- | ---: | ---: | ---: |
| Prime counting | 1 | 25.86 | 26.01 |
| UTF-8 split and join | 1 | 45.07 | 73.72 |
| Binary record decoding | 1 | 217.24 | 29.99 |
| Mailbox round trips | 12 | 28.60 | 20.73 |
| Mandelbrot, 128 actors | 1 | 198.49 | 834.76 |
| Mandelbrot, 128 actors | 12 | 24.43 | 95.04 |

These are medians from nine fresh launches. Trial division is at parity
for the default 150,000-candidate run. A separate 600,000-candidate run
measured 172.5 ms for ExNative and 178.4 ms for precompiled BEAM. ExNative
used 3.3% less time for that input on one CPU. Mandelbrot ran 4.2 times
as fast as precompiled BEAM on one CPU and 3.9 times as fast on twelve.
Binary record decoding and multicore mailbox round trips still favor BEAM.

In a later matched run with speed-first compilation, summing two million
2D distances with `:math.sqrt/1` took 48.10 ms in ExNative and 77.95 ms
in precompiled BEAM on one CPU. Both produced the same floating-point bits.
[Profile comparison and checksums](benchmarks/README.md#speed-first-compilation)

The separate HTTP loopback test used ExNative `r376-dc499f` in the standard
release profile and checked 72,000 timed responses. On one server CPU
the ExNative example served 6,992 requests/s and reached its first ready
line in 3.41 ms.
The Phoenix 1.8.17 endpoint using Bandit 1.15.0 served
3,529 requests/s and reached its first ready line in 356.89 ms. This is
plain HTTP/1.1 with a fresh connection per request and one in flight.
It measures the example endpoint and the pinned Phoenix endpoint for that
request pattern.

The stripped Linux AMD64 hello program was 60,992 bytes with `--small`.
The static Linux AMD64 codec was 127,296 bytes with `--small`, 476,288
bytes with `--release`, and 714,032 bytes with `--fast`. All three ran
with only the executable mounted. `--small` aborts on a Rust panic.

```sh
./bm --samples 9 --cores 12 --json /tmp/exnative-performance.json
./bm http --samples 9 --requests 2000 --warmup 250 --cores 12 --json /tmp/exnative-http.json
```

[Startup medians, workload inputs, and benchmark methodology](benchmarks/README.md)

## Delivery

| Platform | Qualified path |
| --- | --- |
| Linux AMD64 | Relocated SDK builds and runs static native and actor apps without Nix. A separate check qualifies dynamically linked GNU apps. |
| Linux ARM64 | The relocated SDK built and ran apps on Apple ARM64 hardware in a hardware-virtualized Linux guest without Nix, a system compiler, or external network access. Separate QEMU checks cover emulated execution. |
| macOS ARM64 | The `r387-2ac91d` SDK built and ran apps on Apple hardware using system Command Line Tools. The test denied access to the Nix store and network. Signed distribution remains open. |
| Windows AMD64 | The relocated SDK built and ran native and actor apps on Windows 10 AMD64 without Nix. Separate Wine checks cover toolchain and runtime behavior. |
| Windows ARM64 | The compiler and cross-built apps run in ARM64 Wine. The pinned Windows ARM64 Rust toolchain also built an emitted application in that guest. The pinned frontend and full hosted SDK remain open. |
| WebAssembly | The `r387-2ac91d` WASI Preview 1 backend emitted Rust from an Elixir frontend frame in an offline test with the Nix store unavailable. The relocated Linux SDK captured source and linked the output. Wasmtime ran the resulting application. |

To build a Linux AMD64 SDK archive, use the development checkout.

```sh
nix build .#sdk-linux-amd64-archive --out-link "$work/sdk-archive"
```

Extract the archive on the destination and keep its `bin`, `lib`,
and `share` trees together. The SDK exposes the same `build` and `run`
commands through its own `bin/exn`.

Use the release checklist for package output names, qualification commands,
and the distinction between hardware and emulator evidence. `./test`
runs the canonical differential and deployment suite. `./test --release`
also requires the complete release matrix, which still has an open G11 row.
[Release checklist](docs/release-checklist.md)

## License

ExNative source is [MIT licensed](LICENSE). The packaged toolchains and
application dependencies carry their own notices.
[Dependency and notice inventory](docs/dependencies.md)
