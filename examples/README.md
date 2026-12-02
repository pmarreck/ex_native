# Run the examples

From the repository root, build the compiler and create a directory for the
example executables.

```sh
./build
work=$(mktemp -d)
```

Compare ExNative and Elixir startup and warmed execution with [`./bm`](../benchmarks/README.md).

The [math libc comparison](math-libc.md) runs an ordinary Elixir script with two pinned OTP builds and shows their exact float input and output bits.

The [LiveView counter reference](phoenix-counter/README.md) adds a PostgreSQL-backed
interactive page to a generated Phoenix application. It currently runs on BEAM
as a reference for future ExNative compatibility; native Mix/Phoenix compilation
is not implemented.

## Native executable

A source file can use `.ex`, `.exs`, or `.exn`. In `.ex` and `.exs`,
top-level statements take precedence over a unique public `main/0`.
In `.exn`, `@entry` immediately before a public zero-argument function selects
it, followed by a unique public `main/0`, followed by top-level statements.
The statements run with the application's arguments. An explicit `--entry`
takes precedence.
Use `.exn` to identify code that calls ExNative-specific APIs such as FFI.

The binary codec encodes and decodes a packet with a bit-packed header and a
checksum. Build it once and run the resulting executable directly.

```sh
./bin/exn build examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 \
  --native --small --out "$work/codec"
"$work/codec" roundtrip "hello world"
"$work/codec" checksum
```

The round trip prints the packet size, flags, and the original text. The
second invocation prints `bad_checksum`. The native executable has a
self-contained musl runtime.

Use `exn run` to build and launch in one command. Everything after `--` goes
to the Elixir program.

```sh
./bin/exn run examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 \
  --native --small -- roundtrip "hello world"
```

### Rust crate through C FFI

Build the musl archive and link it with the Elixir example on Linux amd64.

```sh
rust_archive=$(nix build .#rust-crate-archive --no-link --print-out-paths)
./bin/exn run examples/ffi-rust.ex --entry ExNativeRustRanks.main/0 \
  --native --release --link-static "$rust_archive/libexnative_byte_ranks.a"
```

The Rust function reads an Elixir binary for the duration of each call and
returns the sum of the sorted bytes weighted by their ranks. The example
prints successful results and the `UINT64_MAX` sentinel for oversize input.
`nix build .#rust-crate-example` packages the complete executable.

### BEAM-supervised jobs

Build the native worker and run the BEAM supervision example with the pinned
Elixir toolchain.

```sh
prime_worker=$(nix build .#prime-job-worker --no-link --print-out-paths)
nix develop --command elixir -r examples/job-runner.ex -r examples/prime-job.ex \
  tests/etf/job-runner.exs "$prime_worker"
```

The example sends requests across a framed ETF Port. It verifies the replies,
forces a worker exit, and verifies that the supervisor's replacement can run
another job. See the [benchmark](../benchmarks/README.md#supervised-prime-job)
for the warmed round-trip measurement.

### WebAssembly command

Build a WASI Preview 1 command and run it with a WASI runtime.

```sh
./bin/exn build examples/binary-codec.ex --native --release \
  --platform wasm32-wasip1 --out "$work/codec.wasm"
wasmtime run "$work/codec.wasm" roundtrip "hello world"
```

The Linux amd64 SDK contains the Rust target and C libraries needed to build
this without Nix. The output uses WASI for arguments and standard I/O.
Without `--out`, the compiler adds `.wasm` to the source basename. This
target accepts `--release` and `--debug` with `--native`. Use the WASI
runtime directly to launch the module. Actors and ExNative C FFI require a
host application target. [Wasmtime command options](https://docs.wasmtime.dev/cli-options.html#running-webassembly-cli-programs)

## Actors

The actor example starts a worker, exchanges a request and reply through its
mailbox, and stops it explicitly. The root waits for the worker's confirmation.

```sh
./bin/exn run examples/actor-lifecycle.ex --entry ExNativeActorLifecycle.main/0 \
  --actor --release
```

It prints `worker ready`, `hellohello`, and `worker stopped`.

### Parallel Mandelbrot

Each actor computes an independent set of rows in a Mandelbrot image. The
main process adds the escape-time counts into a checksum. The three arguments
specify the square image side length, iteration limit, and actor count.

```sh
./bin/exn build examples/parallel-mandelbrot.ex --entry ExNativeParallelMandelbrot.main/0 \
  --actor --fast --out "$work/mandelbrot"
EXN_WORKER_THREADS=1 "$work/mandelbrot" 2048 360 256
EXN_WORKER_THREADS=128 "$work/mandelbrot" 2048 360 256
./bin/exn run examples/parallel-mandelbrot.ex --entry ExNativeParallelMandelbrot.main/0 \
  --actor --fast --workers 128 -- 2048 360 256
```

All three runs print `339227251`. Use the standalone executable to time the
work without including compilation. With one worker, the main thread runs
the root and its children. Higher counts start that many worker threads
alongside the main thread. The OS schedules them on the available CPUs.

For an actor build, `--workers N` sets the executable's default. During
execution, the first applicable setting wins.

1. `exn run --workers N`, before the application's `--` separator.
2. `EXN_WORKER_THREADS=N`.
3. An explicit positive Erlang scheduler count, for example `ERL_FLAGS="+S 8:4"`
   for four workers. The lookup order is `ERL_ZFLAGS`, `ERL_FLAGS`,
   `ELIXIR_ERL_OPTIONS`, then `ERL_AFLAGS`. ExNative reads the forms
   `+S N`, `+S N:M`, and `+S :M`.
4. The legacy `TOKIO_WORKER_THREADS` environment variable.
5. The build's default, followed by automatic detection of available CPUs.

### HTTP over passive TCP

Run the loopback server with a port and a connection count. Port zero lets
the OS assign a port. The server prints the bound port and exits after the
requested number of connections.

```sh
./bin/exn run examples/http-loopback.ex --actor --release -- 8080 2
```

In another shell, request the root and a missing path.

```sh
curl -i http://127.0.0.1:8080/
curl -i http://127.0.0.1:8080/missing
```

The server assembles request headers from TCP reads, sends a fixed
`200 OK` or `404 Not Found` response, and closes the connection.

## Exchange ETF with Elixir

The worker handles integer requests over a framed port. The Elixir peer
checks the responses and sends an opaque value containing a PID, reference,
and functions. It also checks that its supervisor replaces a failed worker.

```sh
./bin/exn build examples/etf-worker.ex --entry ExNativeEtfWorker.main/0 \
  --native --release --out "$work/etf-worker"
nix develop --command elixir tests/etf/peer.exs "$work/etf-worker"
```

See the [ETF worker formats](../docs/compatibility.md#beam-interoperability)
for additional schemas and the framing details.

## Call C

The FFI example declares the C `abs` prototype in Elixir and prints `42`.

```sh
./bin/exn run examples/ffi-abs.ex --entry ExNativeCAbs.main/0 --native --release
```
