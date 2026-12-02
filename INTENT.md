# ExNative

ExNative compiles a statically analyzable subset of ordinary Elixir through Rust
to native executables. Use pinned Elixir as the semantic oracle. ExNative is an
independent implementation: what it ships, including its standard library and
the code its frontend expands, contains no original Elixir or Erlang code.
Elixir's and OTP's test suites and pinned BEAM verify its behavior
([decision 0010](docs/decisions/0010-independent-implementation.md)). Use Nix for
repository builds and verification. The delivered compiler and application
build commands work on hosts without Nix, and generated executables deploy
without access to the Nix store.

Prioritize the independent Elixir and Erlang implementation, including
observable OTP behavior, before qualifying Phoenix. The documented subset
and its differential tests define the first acceptance milestone.

The native target should produce small self-contained tools and include only
the dependencies reachable from the application entry point. The optional
actor target should add cooperative actors, selective receive, and
supervision above Tokio. Both targets should preserve the verified subset of
Elixir semantics, including bounded-stack tail calls and arbitrary-precision
integers where used. Deployment should require no BEAM installation.

Once behavior matches, aim to outperform pinned Elixir on representative
workloads, with math as a priority. Minimize executable size and startup
latency. Measure startup separately from warmed execution with matching
program inputs and comparable runtime settings.

The [technical specification](docs/ExNative-SPEC.md) defines the supported
subset, exclusions, milestones, and acceptance evidence.

The [dependency license inventory](docs/dependencies.md) covers the pinned
compiler, application profiles, and test inputs.

The [runnable examples](examples/README.md) cover standalone executables,
actors, ETF exchange with BEAM, and C calls.
