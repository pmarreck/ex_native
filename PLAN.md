# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).


## M3

- [ ] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors.
- [ ] Extend M3 control flow to nested binding expressions, closures, and exception handling.
- [ ] Lower `ArgumentError.exception/1` for the numbers-to-words example.
- [ ] Lower `:erlang.fun_info/2` for `:arity` on supported closures.
- [ ] Lower `:erlang.apply/2` on typed argument lists and qualify functional FizzBuzz currying.

## M4

- [ ] Support non-tail recursion and qualify factorial, Damerau-Levenshtein, and the fixed-point combinator.
- [ ] Stabilize recursive argument and result layouts for RLE, distance-one edits, matrix transpose, and collection division.

## M5

- [ ] Qualify Unicode grapheme operations and remaining built-in sigils including regex.
- [ ] Lower `Regex.replace/3` and qualify RPN text cleanup.

## M6

- [ ] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types.
- [ ] Lower lazy `Stream.iterate/2` and `Stream.resource/3` through `Enum.take/2` and `Enum.fetch/2`, and verify early termination and resource cleanup against Elixir with the Fibonacci and Halton examples.
- [ ] Lower `Enum.find_index/2` and `Enum.split_with/2`, and qualify printable binary and quicksort.
- [ ] Extend `Enum.join/2` to typed `String.Chars` elements and qualify numbers-to-words.
- [ ] Lower the `String.split/2,3` forms used by sparkline and XML.
- [ ] Support typed improper lists and qualify the regex exercise.
- [ ] Compile the original map-based maze and verify seeded output, topology, startup, and traversal time.
- [ ] Survey the remaining Elixir snippets and add differential coverage for compilable workloads.

## M7

- [ ] Extend fixed-point pruning qualification to additional dispatch and typed runtime layouts, and verify binary size and startup time on representative workloads.

## M8

- [ ] Lower the actor entry and cooperative process primitives, then qualify selective receive, timeouts, and root shutdown.

## BEAM interoperability

- [ ] Qualify a BEAM-supervised ExNative worker using framed ETF requests and replies with typed payloads.
- [ ] Round-trip BEAM PIDs and closures as opaque ETF values alongside transformed native data, including nested fields and verification on the originating BEAM.

## C interoperability

- [ ] Import C declarations at build time, generate direct calls to reachable symbols, and qualify scalar conversions, C layouts, buffers, and owned handles against C fixtures.
- [ ] Support declared shared libraries in a loader-enabled build profile and verify symbol resolution and loader errors.
- [ ] Support C callbacks with explicit lifetimes and thread behavior.
