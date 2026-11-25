# Run the examples

From the repository root, build the compiler and create a directory for the
example executables.

```sh
./build
work=$(mktemp -d)
```

## Native executable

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

## Actors

The actor example starts a worker, exchanges a request and reply through its
mailbox, and stops it explicitly. The root waits for the worker's confirmation.

```sh
./bin/exn run examples/actor-lifecycle.ex --entry ExNativeActorLifecycle.main/0 \
  --actor --release
```

It prints `worker ready`, `hellohello`, and `worker stopped`.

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
