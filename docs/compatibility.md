# Compatibility and acceptance

The matrix tracks full requirements and gates. The [M0 report](m0.md) records the linux-amd64 bootstrap results. The [M1 report](m1.md) records compiler and application evidence for the hello-world subsets of G00, G01, and G07. The [M2 report](m2.md) records current G02 and G03 value and numeric evidence. Those gates have a broader version-1 corpus.

## Requirements

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| R01 | implemented | The M1 Elixir-to-Rust slice passes the native execution fixtures. Frontend fidelity across the static subset remains G01 work. |
| R02 | implemented | Checked small arithmetic, overflow promotion, demotion, and separate Cargo graphs pass the M2 integer fixtures. G03 includes further numeric operations. |
| R03 | planned | G07 and G08, with native and Tokio actor applications |
| R04 | planned | G08–G10 with deterministic receive, lifecycle, and supervisor fixtures |
| R05 | implemented | M1 prunes unreachable direct definitions and omits their dependencies. G07 covers the later fixed-point and indirect dispatch cases. |
| R06 | planned | G04–G05 with the required language corpus and comprehension fixtures |
| R07 | planned | G06 with actual `become`, a dispatcher, and measured stack/state bounds |
| R08 | implemented | Finite unions, typed dynamic-key maps, tuples, proper lists, and struct literals pass differential checks. Reached `@spec` contracts check arguments and returns for the admitted forms. |
| R09 | implemented | M1 has human and JSON source diagnostics, source mappings, and capability paths. G01 includes the broader expansion provenance cases. |
| R10 | planned | G00–G11 through the complete `./test` and an Elixir differential oracle |
| R11 | planned | Deployment independence under G07 and runtime qualification under G08–G10 |
| R12 | verified | The M1 hello-world graph, selected features, build trace, generated Rust, and deployment tests pass. |

## Gates

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| G00 | verified | On linux-amd64, the locked `r79-2e7d42` source passed `./test`, the canonical compiler and hello builds, and `nix flake check`. A forced rebuild from the exact Git revision confirmed both outputs. `exn version --verbose` reported the build revision, Elixir 1.20.5, OTP 28.5.0.8, both protocol versions, and the pinned Rust target. See the [toolchain report](m0.md#pins-and-build-settings). |
| G01 | planned | The pinned frontend expands macros, preserves hygienic binding versions, and reports syntax and definition errors. Diagnostic tests cover token start and end positions and a source warning whose location is supplied by a compiler stack frame. Broader expansion provenance and tagged-exchange checks remain open. |
| G02 | verified | Differential checks cover the admitted M2 representations, finite unions, and typed dynamic-key maps. Contract and unresolved-dispatch controls verify diagnostic codes and source locations. |
| G03 | verified | Differential checks cover checked integer and float arithmetic, signed bitwise operations, scalar ordering, structural equality, exact numeric map keys, radix conversions, and error paths. The bounded and arbitrary-precision paths have independent Cargo graph checks. |
| G04 | planned | Native `case` and function clauses cover scalar and binary literals, tuples, list tails, maps, structs, aliases, repeated variables, pins, guards, and unmatched-clause errors. Tuple, list, map, and struct patterns project fields across multiple compatible runtime layouts. Tests cover list tails from literal and argv lists, pinned scalar keys, and the struct tag on plain map values. The `with` tests cover ordered evaluation, guarded generators, outer-scope `else` pins, failure values, `WithClauseError`, and `MatchError`. The suite checks guard narrowing, short-circuit behavior, nested bindings, and pipeline order. Native `for` covers list, range, and binary generators, filter bindings, stable reductions, exact uniqueness, custom collector callbacks, and tail delegation from custom enumerables to list and range reducers. The sections below describe verified closures and exception handling. Branch-specific type correlations, further composite key forms, exception values, and general enumerable reduction remain open. [Elixir comprehension tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/comprehension_test.exs) |
| G05 | planned | Integer segment patterns pass 544 differential combinations across widths 0–16, offsets 0–7, both byte orders, and both signedness modes. Runtime construction and matching cover integer, binary, bitstring, float, and UTF segments, with computed sizes, unaligned slices and tails, and source errors. Native binaries preserve arbitrary bytes. Tests cover typed chardata, grapheme operations, text and word sigils, the calendar sigils `~D`, `~T`, `~N`, and `~U`, and boolean matching with regex sigils. A custom macro-defined sigil passes the M1 fixture. Further String and regex operations remain open. [Elixir bit syntax](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#%3C%3C%3E%3E/1) |
| G06 | planned | Native debug and release builds pass ten million transfers per call with a 256 KiB stack and a 32 MiB address-space limit. The limit rules out a retained machine pointer per transfer in these runs. The emitted Rust uses a loop for self recursion, `become` across a compatible mutual cycle in two source modules, and a typed dispatcher for different argument layouts. The suite also covers runtime closure selection and owned argument transfers. Recursive result inference covers base clauses and returns through `if`, `cond`, and `with`. A non-tail source call receives a located diagnostic. An independent non-tail native executable exhausts the restricted stack and succeeds on a larger stack. Suspended actor transfers and their allocation-growth measurements remain open. |
| G07 | planned | Hello-world oracle bytes, dependency exclusions, runtime independence, pruning, and size |
| G08 | planned | Ordered selective receive, timeout boundaries, lost-wakeup and ordering controls |
| G09 | planned | Actor identities, lifecycle, signals, race tests, and panic isolation |
| G10 | planned | Supervisor strategies, restart policies, ordering, intensity, and escalation |
| G11 | planned | Complete verified matrix, platform qualification, licenses, runnable examples, and review |

## Native tail-transfer timing

The `tests/m4/cycles.ex` fixture performs four sequences of ten million transfers and verifies its four output lines against pinned Elixir. On linux-amd64 with both native executables pinned to the same logical CPU, Hyperfine 1.20.0 measured a median of 284 ms before integer fast-path inlining and 154 ms after it, using nine runs and three warmups. The original Rust was identical at `e8d7caf` and `137b406`.

A separate seven-run comparison with two warmups measured 291 ms for the original native executable and 312 ms for precompiled Elixir with one scheduler. Their zero-transfer medians were 1.3 ms and 252 ms. These measurements include process startup and show that sustained native integer-transfer throughput still needs work on this fixture.

Borrowing match subjects and comparison operands reduced the median from 147 ms at `312de47` to 112 ms on the same fixture. Each executable ran on one logical CPU for eleven runs after three warmups with Hyperfine 1.20.0. Precompiled Elixir 1.20.5 with one scheduler took 303 ms, including startup. The zero-transfer medians were 0.39 ms for both native builds and 248 ms for Elixir. The difference between the respective zero-work and full runs still points to faster sustained transfers on Elixir. All three produced identical output for the full workload.

Two closures selected at runtime pass ten million transfers through a typed dispatcher with owned binary captures. The compiler infers the return layout through the forwarding closures. A separate loop constructs and replaces a binary larger than 64 bytes on each of two million transfers. Both fixtures match the Elixir output under the 256 KiB stack and 32 MiB address-space bounds for native executions.

One source function alternates between an atom and a tuple for ten million and ten million plus one transfers. The typed dispatcher keeps both compiled argument layouts and returns the final state. The fixture matches Elixir under the same resource bounds. A non-tail call across the same layouts produces a located recursion diagnostic.

## Pattern errors

The differential tests compare the Elixir exception message for an unmatched `with` else clause, a failed assignment, and a `case` failure that contains nested tuples, lists, binaries, charlists, maps, and structs. Diagnostics render struct fields in declaration order and use a deterministic order for map keys. Native stack traces, custom inspection, and the full range of Elixir's diagnostic formatting remain open.

Typed maps accept fixed-layout tuple keys with scalar leaves. A native map can hold several such key layouts at once. The tests exercise nested keys containing `1` and `1.0`, a pinned key chosen at runtime, a pin inside a tuple key pattern, and reconstruction through `for into: %{}`. Tuple fields with union layouts and other composite key forms remain open.

A pattern alias keeps the layouts that can satisfy its structural pattern. Tests select between two struct types by their module tags and by required field names, then read a field from the alias in each clause.

The pinned-prefix fixture adapts cases from Elixir's binary tests. An inferred-size pinned substring and a pinned `<>` pattern both match a prefix supplied at runtime, including the empty prefix and views that start one bit into their backing storage. Pinned non-byte-aligned bitstrings match their exact bit width and leave the tail intact. Tests exercise an empty tail, a differing prefix of the same length, and a prefix longer than the subject. [Elixir binary tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/binary_test.exs#L262-L294)

The [binary codec example](../examples/binary-codec.ex) encodes a version, flags, payload length, and checksum. The payload begins one bit into a byte. Tests compare a fixed byte vector, arbitrary payload bytes, corrupted and truncated frames, and the 65,535-byte payload limit. Run `exn run examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 --native -- roundtrip café` to try the round trip.

## Cleanup

Native `try/after` runs cleanup after a successful body and after a runtime error. A try `else` clause matches only a successful body result and sees the enclosing scope. Ordered `rescue` clauses can match an exception class, a list of classes, or any supported source exception. They handle errors from the protected body. The tests cover output order, an unmatched `else` that raises `TryClauseError` outside the rescue clauses, and a cleanup error that takes precedence over the body outcome. Explicit `RuntimeError` raises preserve literal and dynamic UTF-8 messages. A `rescue error in RuntimeError` clause binds a typed exception struct with the original message. The tests match its message and compare it to an Elixir struct built from the same input. A bound `ArithmeticError` exposes the original arithmetic message and matches the constructible exception struct after division by zero. Native diagnostics display invalid UTF-8 messages as byte segments. Bindings for other exception classes and other explicit raises remain open. [Elixir `RuntimeError`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/exception.ex#L965-L987)

Native `throw/1` and `exit/1` carry typed reasons. Each catch matches the possible layouts for its kind inferred from the protected body and its reachable calls. A clause can match a thrown reason alone or explicitly match `:throw` or `:exit`. Ordered clauses support guards and preserve the original reason when none match. Tests cover atoms, UTF-8 and arbitrary-byte binaries, partial-byte bitstrings, nested tuple patterns, and interaction with `rescue`, `else`, and `after`. At the native command boundary, `:normal` and `:shutdown` end quietly. A shutdown tuple supplies the low eight bits of its nonnegative integer status on Linux and ends quietly with status zero for other payloads. Other tested reasons print an exit message and return status one. Catch clauses for `:error`, negative shutdown diagnostics, and complete Elixir formatting of uncaught reasons remain open. [Elixir `try`](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#try/1) and [Elixir command status](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/kernel/cli.ex#L127-L152)

## Nested assignments

Assignments in eager operands and `case` subjects use the binding versions assigned by the Elixir compiler. Tests cover reads of the previous binding in a sibling operand, visibility after the expression, a pin in the following `case` clause, and the effect order before a nested match fails. In `with`, bindings created inside the right side of `<-` stay there. Ordinary assignment and effect steps make their bindings available to later steps and the success body. Tests exercise both rules and the outer binding visible in `else`. Bindings within bit syntax, comprehension steps, and conditional guards still need coverage.

List construction with `[head | tail]` shares a persistent tail when all new elements fit its native layout. It evaluates the prefix before the tail, including assignments with bindings visible after the construction. A tail known to be empty supports any typed prefix. Improper lists, construction on argv list views, and changes to the tail's element layout remain open.

## Guard narrowing

The compiler combines type restrictions from both sides of a guard conjunction and keeps the alternatives from a guard disjunction or repeated `when` clauses. The fixtures cover two independently narrowed tuple fields and guard sequences that accept either bytes or partial-byte bitstrings.

`Kernel.binary_part/3` and `:erlang.binary_part/2` support statically typed binary inputs and integer bounds. A negative length selects bytes preceding the position. The result shares the underlying storage, including for an unaligned binary. Out-of-range bounds fail a guard or raise `ArgumentError` in an ordinary expression. The differential tests cover argument evaluation order, nested bit-pattern matching on the result, and the pinned OTP diagnostic text for wide and out-of-range bounds. [OTP binary-part error formatting](https://github.com/erlang/otp/blob/OTP-28.5/lib/kernel/src/erl_erts_errors.erl#L209-L234)

## Function captures

A named capture can be stored, returned, and passed to a function. The tests cover a local private function, a captured `IO.puts/1` adapter, and a tail call through a capture. Anonymous functions retain the values of their lexical captures, including captures used in pins. Fixtures exercise nested closures, multiple clauses and guards, capture shorthand, and exact and loose equality of captured values. A call can choose among several typed targets at runtime if each accepts the supplied arity. It evaluates the receiver before the arguments and evaluates each argument once. A source function can have distinct native bodies for different reachable argument layouts, including separately typed recursive loops. Runtime errors for non-callable values remain open.

## Grapheme segmentation

The native grapheme operations use Unicode 16.0 data from `unicode-segmentation` 1.12.0. Elixir 1.20.5 delegates segmentation to `:unicode_util.gc/1`, and the pinned OTP 28 oracle reports Unicode 16.0 for that module. Tests cover `String.length/1`, `graphemes/1`, `first/1`, `last/1`, `next_grapheme/1`, and `next_grapheme_size/1`. Each malformed byte forms its own grapheme. Slice results share the original bytes, including views into unaligned input. The next-grapheme operations grow the scan window only while the first cluster might continue. Programs that reach these adapters link the segmentation package, including programs that also require arbitrary-precision integers. [Elixir implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/string.ex#L2020-L2158) and [unicode-segmentation version history](https://github.com/unicode-rs/unicode-segmentation/blob/master/README.md)

The [grapheme clipping example](../examples/grapheme-clip.ex) walks the requested prefix with `String.next_grapheme_size/1` and returns a binary slice. The differential tests cover combining marks, emoji sequences and flags, a CRLF cluster, malformed bytes, and limits from negative values to arbitrary-precision integers. Run `exn run examples/grapheme-clip.ex --entry ExNativeGraphemeClip.main/0 --native -- 2 'é👩‍🔬Z'` to clip the sample text to two graphemes.

## Regular expressions

The frontend extracts source bytes and options from literal `~r` and `~R` values. A native program compiles those bytes using a static PCRE2 10.47 library, the version reported by the pinned OTP oracle. Tests cover `Regex.match?/2`, `String.match?/2`, and `=~`, with backreferences, lookahead, Unicode properties, caseless matching, the CRLF newline option, NUL bytes, and invalid UTF-8. The tests also check that binary substring matching omits PCRE2 and that the regex executable has no shared library dependencies. [Elixir modifier translation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L975-L999) and [PCRE2 API](https://www.pcre.org/current/doc/html/pcre2api.html)

`Regex.run/2` returns `nil` or the first match and its captures. Capture results use views of the subject bytes, including views of unaligned binaries. A missing group before a matched group produces an empty binary. Groups after the last match are omitted. The tests cover those cases, empty matches, embedded NUL bytes, and invalid UTF-8. [Elixir `Regex.run`](https://elixir.hexdocs.pm/1.20.5/Regex.html#run/3) and [PCRE2 capture offsets](https://www.pcre.org/current/doc/html/pcre2api.html)

`Regex.run/3` accepts a literal keyword list selecting binary or byte-index results and the `:all`, `:first`, `:all_but_first`, `:none`, and `:all_names` capture modes. A literal list of atom or binary names selects groups in the supplied order. `:all_names` uses alphabetical order. Native named selection requires distinct group names. The offset can be computed at runtime. The first duplicate key takes effect, and evaluation still runs each offset expression in source order. The tests distinguish a missing group from a zero-width match and compare the error messages for offsets outside the option range, outside the subject, and inside a UTF-8 character. [Elixir `Regex.run`](https://elixir.hexdocs.pm/1.20.5/Regex.html#run/3) and [OTP option parsing](https://github.com/erlang/otp/blob/OTP-28.5/erts/emulator/beam/erl_bif_re.c#L358-L367)

`Regex.named_captures/2` and `/3` return a typed map or `nil` for patterns with distinct group names. Values can be binary views or byte-index and length pairs. A match with no named groups returns an empty map. Tests cover unmatched groups and offsets into the subject. [Elixir `Regex.named_captures`](https://elixir.hexdocs.pm/1.20.5/Regex.html#named_captures/3)

`Regex.compile!/1` and `/2` compile runtime binary patterns with default options, a literal string of supported modifiers, or a literal list of supported Erlang options. Interpolation in `~r` uses this path. String and regex interpolation accept binaries, atoms, integers, chardata lists, and typed structs with a reachable source `String.Chars` implementation. Tests select among these layouts at runtime, cover empty text for `nil`, Unicode atoms and charlists, arbitrary-precision decimal formatting, and verify that the custom implementation runs once per interpolation. A missing implementation gives a located protocol diagnostic. The regex tests also cover the compiled struct's source and options, exported equality, NUL bytes, and the pinned PCRE2 error text and byte position for invalid patterns. Runtime modifier strings, dynamic and additional Erlang options, float interpolation, invalid modifier handling, and replacement remain open. [Elixir `String.Chars`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/string/chars.ex#L27-L63) and [Elixir compilation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L206-L237)

`Regex.compile/1` and `/2` accept the same supported options and return `{:ok, regex}` or `{:error, {reason, byte_position}}` for pattern syntax errors. The reason is a charlist. The tests match both forms, check an offset after a non-ASCII character, and use the compiled regex directly through an alias in the success pattern. [Elixir `Regex.compile`](https://elixir.hexdocs.pm/1.20.5/Regex.html#compile/2)

## Custom collectors

For a statically typed struct, `for ... into:` can call a reachable `Collectable.into/1` implementation and invoke its returned function. The accumulator retains its native layout across `{:cont, item}` calls. The tests cover initialization before generator effects, exact uniqueness, finalization of empty input, and cleanup after the body raises. The halt callback receives the initial accumulator. An error in the halt callback replaces the protected error. A finalization error propagates directly. [Elixir compiler implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L156-L190)

## Custom enumerable delegation

A reachable struct `Enumerable.reduce/3` implementation can tail-delegate to `Enumerable.List.reduce/3` or `Enumerable.Range.reduce/3`. Multiple clauses and `case` or `cond` branches may select the source when they all delegate to the same built-in reducer and pass the reduction state and callback through unchanged. Native execution runs the selected source effects once before traversal. Tests cover guarded clauses, source effects, filters, empty input, range traversal, use with a custom collector, and the original protocol function name on a failed clause match. An implementation that reads the reduction state or callback before delegation or performs work after the delegated call receives a protocol diagnostic. Arbitrary state transitions and mixed reduction domains remain open.

## Comprehension generators and reductions

A map can supply `{key, value}` pairs when the compiler can rule out an atom `:__struct__` tag. The tests cover filtering into another map, reduction, empty input, `1` and `1.0` as separate keys, and a non-atom value under `:__struct__`. Map iteration order is unspecified. The tests compare map contents and order-independent reduction results. [Elixir maps](https://elixir.hexdocs.pm/1.20.5/Map.html)

`for ... reduce:` evaluates its outer generator expression before the initial accumulator. A custom enumerable starts its reduction after both are available. The differential tests cover these effects for list, binary, and delegated generators. An accumulator can change among a finite set of inferred layouts. The fixtures transition from an atom to a binary to a tuple and preserve the original atom for empty input. Repeatedly nesting the previous accumulator can exceed the compiler's inference limit and produces a located `EXN-LIMIT` diagnostic. [Elixir comprehension lowering](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L217-L274)

## Outside the version-1 subset

The [specification](ExNative-SPEC.md#24-explicit-non-goals-for-version-1) excludes complete Elixir, Erlang, Mix, and OTP compatibility, BEAM execution, distributed Erlang, remote PIDs, code loading and upgrades, transparent NIFs, ports, ETS, process dictionaries, arbitrary Erlang modules or runtime evaluation, universal terms or package translation, automatic preemption, private heaps, alternate backends, and a stable cross-platform C ABI. Reached exclusions will need explicit diagnostics as the relevant compiler surfaces arrive.
