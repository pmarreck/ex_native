# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).


## M3

- [ ] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors.
- [ ] Extend M3 control flow to nested binding expressions, closures, and exception handling.
- [ ] Lower `:erlang.apply/2` on typed argument lists and qualify functional FizzBuzz currying.

## M4

- [ ] Stabilize recursive argument and result layouts for RLE.

## M5

- [ ] Qualify Unicode grapheme operations and remaining built-in sigils including regex.
- [ ] Qualify regex function replacements, replacement options, and match-limit diagnostics.

## M6

- [ ] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types.
- [ ] Extend `Kernel.inspect/1` to remaining typed values and native protocol implementations.
- [ ] Stabilize recursive nested list results and qualify numbers-to-words.
- [ ] Stabilize recursive result layouts in `Xml.element/2` and qualify the original XML parser.
- [ ] Support typed improper lists and qualify the regex exercise.
- [ ] Compile the original map-based maze and verify seeded output, topology, startup, and traversal time.
- [ ] Survey the remaining Elixir snippets and add differential coverage for compilable workloads.

## M7

- [ ] Extend fixed-point pruning qualification to additional dispatch and typed runtime layouts, and verify binary size and startup time on representative workloads.

## M8


## M9

- [ ] Implement local references, process registration, links, monitors, exit signals, and trapped exits.
- [ ] Verify actor failure isolation and lifecycle races against Elixir under G09.

## M10

- [ ] Implement supervised child lifecycles, restart policies, all three strategies, intensity windows, and escalation.
- [ ] Qualify a request-and-reply service with monitored failure, restart, and cooperative shutdown under G10.

## M11

- [ ] Verify the full acceptance matrix on each claimed platform and prepare the release evidence, runnable examples, and license report.

## BEAM interoperability

- [ ] Extend typed ETF payloads to binaries, atoms, tuples, lists, maps, and arbitrary-precision integers.

## C interoperability

- [ ] Import C declarations at build time, generate direct calls to reachable symbols, and qualify scalar conversions, C layouts, buffers, and owned handles against C fixtures.
- [ ] Support declared shared libraries in a loader-enabled build profile and verify symbol resolution and loader errors.
- [ ] Support C callbacks with explicit lifetimes and thread behavior.

## Upstream Elixir tests

- [ ] Run selected pinned Elixir suites against the supported subset, fix in-scope failures, and retain the upstream cases as regressions.
