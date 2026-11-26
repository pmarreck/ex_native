# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## M3

- [ ] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors.
- [ ] Extend M3 control flow to nested binding expressions, closures, and exception handling.
- [ ] Match or improve pinned Elixir diagnostics in the supported subset, including exception messages, argument values, failed clauses and guards, and source locations (context: docs/plan_context/diagnostics.md).

## M6

- [ ] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types.
- [ ] Extend `Kernel.inspect/1` to remaining typed values and native protocol implementations.

## M9

- [ ] Extend actor exit reasons to other source exceptions and resolve ambiguous anonymous function frame identities.

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report.

## Networking and benchmarking

- [ ] After scoped compatibility, benchmark representative workloads against pinned Elixir under matched conditions, then profile and optimize prime counting, binary record decoding, and mailbox round trips.

## Platform delivery

- [ ] Build and qualify `exn` for macos-arm64, linux-arm64, linux-amd64, and WebAssembly.
- [ ] Qualify `exn` delivery on mswin-arm64 and mswin-amd64 when supported by the pinned toolchain and available verification hosts.

## README

- [ ] After scoped compatibility and benchmark-guided optimization, document verified scope, usage, delivery, measured performance, reproduction commands, advantages, tradeoffs, and the MIT license in `README.md`.
