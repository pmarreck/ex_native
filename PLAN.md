# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).

## Test and build tooling

- [ ] Replace all Python test runners and build helpers, use Bash for CLI checks, and verify the complete Nix suite with no direct Python dependency.

## M3

- [ ] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors.
- [ ] Extend M3 control flow to nested binding expressions, closures, and exception handling.

## M6

- [ ] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types.
- [ ] Extend `Kernel.inspect/1` to remaining typed values and native protocol implementations.

## M9

- [ ] Extend actor exit reasons to other source exceptions and resolve ambiguous anonymous function frame identities.

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report.

## Portable builds

- [ ] Make the shipped `exn` compiler, application build pipeline, and generated executables independent of Nix and its store.

## Script entry points

- [ ] Infer a unique public `main/0`, support a trailing static script entry call, and document the `.exs` and `.exn` source conventions.

## Benchmarking

- [ ] Add `./bm` for median time to first output and warmed math, binary and string, and actor comparisons against pinned Elixir.
- [ ] Qualify an ExNative HTTP workload and compare it with an equivalent Phoenix endpoint under the same client and server limits.

## Platform delivery

- [ ] Build and qualify `exn` for macos-arm64, linux-arm64, linux-amd64, and WebAssembly.
- [ ] Qualify `exn` delivery on mswin-arm64 and mswin-amd64 when supported by the pinned toolchain and available verification hosts.
- [ ] Add native application output for the supported desktop and server platforms, and define and qualify a WebAssembly application target.
