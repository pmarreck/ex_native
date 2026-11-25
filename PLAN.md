# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M3

- [ ] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors.
- [ ] Extend M3 control flow to nested binding expressions, closures, and exception handling.
- [ ] Match or improve pinned Elixir diagnostics in the supported subset, including exception messages, argument values, failed clauses and guards, and source locations (context: docs/plan_context/diagnostics.md).

## M6

- [ ] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types.
- [ ] Extend `Kernel.inspect/1` to remaining typed values and native protocol implementations.

## Numeric portability

- [ ] Implement reached OTP `:math` functions with a pinned backend, verify cross-libc and cross-architecture output bits, and compare accuracy and errors with independent oracles.
- [ ] Publish a runnable Elixir example and measured TSV demonstrating transcendental output differences in stock glibc and musl OTP builds.

## M9

- [ ] Extend actor exit reasons to other source exceptions and resolve ambiguous anonymous function frame identities.

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report.

## Portable builds

- [ ] Make the shipped `exn` compiler, application build pipeline, and generated executables independent of Nix and its store.

## Networking and benchmarking

- [ ] Implement and qualify actor `:gen_tcp` sockets, including the passive binary operations needed to serve HTTP (context: docs/plan_context/networking-and-benchmarks.md).
- [ ] Implement and qualify actor `:gen_udp` sockets against pinned Elixir.
- [ ] Qualify an ExNative HTTP workload and compare it with an equivalent Phoenix endpoint under the same client and server limits.
- [ ] After scoped compatibility, profile prime counting, binary record decoding, and mailbox round trips, then optimize against pinned Elixir.

## Platform delivery

- [ ] Build and qualify `exn` for macos-arm64, linux-arm64, linux-amd64, and WebAssembly.
- [ ] Qualify `exn` delivery on mswin-arm64 and mswin-amd64 when supported by the pinned toolchain and available verification hosts.
- [ ] Add native application output for the supported desktop and server platforms, and define and qualify a WebAssembly application target.
