# Compatibility and acceptance

The matrix tracks full requirements and gates. The [M0 report](m0.md) records the linux-amd64 bootstrap results. The [M1 report](m1.md) records compiler and application evidence for the hello-world subsets of G00, G01, and G07. The [M2 report](m2.md) records current G02 and G03 value and numeric evidence. Those gates have a broader version-1 corpus.

## Requirements

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| R01 | verified | The pinned Elixir frontend captures expanded definitions for Rust lowering. G01 covers lexical resolution, macro hygiene, source locations, and the tagged exchange. |
| R02 | implemented | Checked small arithmetic, overflow promotion, demotion, and separate Cargo graphs pass the M2 integer fixtures. G03 includes further numeric operations. |
| R03 | implemented | The native target passes G07. The Tokio target runs typed actor applications and passes the G08 mailbox and source fixtures. |
| R04 | planned | G08–G10 with deterministic receive, lifecycle, and supervisor fixtures |
| R05 | implemented | G07 verifies that unused functions and modules leave emitted code, dependencies, and binary bytes unchanged for hello and for an application with closures and custom enumerable dispatch. Actor reachability and broader fixed-point coverage remain open. |
| R06 | planned | G04–G05 with the required language corpus and comprehension fixtures |
| R07 | verified | G06 covers native loops, explicit tail transfers, typed dispatchers, and sustained actor transfers with bounded retained memory. |
| R08 | implemented | Finite unions, typed dynamic-key maps, tuples, proper lists, and struct literals pass differential checks. Reached `@spec` contracts check arguments and returns for the admitted forms. |
| R09 | implemented | Human and JSON diagnostics report Elixir source positions and reachable call paths. G01 verifies compiler warnings and compile failures. Runtime traces remain open. |
| R10 | planned | G00–G11 through the complete `./test` and an Elixir differential oracle |
| R11 | planned | Deployment independence under G07 and runtime qualification under G08–G10 |
| R12 | verified | The M1 hello-world graph, selected features, build trace, generated Rust, and deployment tests pass. |

## Gates

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| G00 | verified | On linux-amd64, the locked `r79-2e7d42` source passed `./test`, the canonical compiler and hello builds, and `nix flake check`. A forced rebuild from the exact Git revision confirmed both outputs. `exn version --verbose` reported the build revision, Elixir 1.20.5, OTP 28.5.0.8, both protocol versions, and the pinned Rust target. See the [toolchain report](m0.md#pins-and-build-settings). |
| G01 | verified | M0 and M1 verify lexical resolution, custom macro expansion, hygienic bindings, default wrappers, and located compile failures. Two isolated compiler invocations produce identical version-1 frames. The independent decoder checks the exact integer, negative-zero bits, arbitrary binary bytes, source line, and separation from compile-time stdout. |
| G02 | verified | Differential checks cover the admitted M2 representations, finite unions, and typed dynamic-key maps. Contract and unresolved-dispatch controls verify diagnostic codes and source locations. |
| G03 | verified | Differential checks cover checked integer and float arithmetic, signed bitwise operations, scalar ordering, structural equality, exact numeric map keys, radix conversions, and error paths. The bounded and arbitrary-precision paths have independent Cargo graph checks. |
| G04 | planned | Native `case` and function clauses cover scalar and binary literals, tuples, list tails, maps, structs, aliases, repeated variables, pins, guards, and unmatched-clause errors. Tuple, list, map, and struct patterns project fields across multiple compatible runtime layouts. Tests cover list tails from literal and argv lists, pinned scalar keys, and the struct tag on plain map values. The `with` tests cover ordered evaluation, guarded generators, outer-scope `else` pins, failure values, `WithClauseError`, and `MatchError`. The suite checks guard narrowing, short-circuit behavior, nested bindings, and pipeline order. Native `for` covers list, range, and binary generators, filter bindings, stable reductions, exact uniqueness, custom collector callbacks, and tail delegation from custom enumerables to list and range reducers. The sections below describe verified closures and exception handling. Branch-specific type correlations, further composite key forms, exception values, and general enumerable reduction remain open. [Elixir comprehension tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/comprehension_test.exs) |
| G05 | verified | Integer segment patterns pass 544 differential combinations across widths 0–16, offsets 0–7, both byte orders, and both signedness modes. Runtime construction and matching cover integer, binary, bitstring, float, and UTF segments, with computed sizes, unaligned slices and tails, and source errors. Native binaries preserve arbitrary bytes. Tests cover typed chardata, grapheme operations, text and word sigils, the calendar sigils `~D`, `~T`, `~N`, and `~U`, and boolean matching with regex sigils. A custom macro-defined sigil passes the M1 fixture. Twenty-five upstream Regex cases qualify the admitted matching, capture, splitting, compilation, and replacement forms. [Elixir bit syntax](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#%3C%3C%3E%3E/1) |
| G06 | verified | Native debug and release builds pass ten million transfers per call with a 256 KiB stack and a 32 MiB address-space limit. The emitted Rust uses a loop for self recursion, `become` across a compatible mutual cycle in two source modules, and a typed dispatcher for different argument layouts and runtime closure selection. An independent non-tail executable exhausts the restricted stack and succeeds on a larger stack. Debug and release actor builds pass ten million mailbox round trips with the stack limit and a 64 MiB address-space limit. At the initial qualification in `397fc88`, both actor profiles matched their zero-transfer runs at 14,373 bytes of peak requested allocation and 1,608 bytes remaining after shutdown. |
| G07 | verified | On linux-amd64, hello matches Elixir and runs in an empty filesystem root. An unused module with regex, grapheme, and word-splitting operations and an unused actor and wide-integer call leave generated Rust and executable bytes identical. Cargo builds only the application package with no active features. The stripped executable is 384,736 bytes, 12,448 above the matched Rust baseline and within the 93,072-byte budget. |
| G08 | verified | Source fixtures match Elixir for message-major selection, clause order, retained messages, guards, pins, timeout exits, and a parent-child handshake. Virtual-time tests cover arrivals during suspension and after a deadline. Root completion and failure cancel suspended children. |
| G09 | planned | Local references, PID liveness, name registration, monitors, links, and typed exit signals pass source fixtures. Source fixtures repeat registration, monitor cancellation, and unlink races 128 times in each runtime and verify normal and late monitor reasons, name cleanup, unlink-before-exit ordering, at-most-once exit delivery, and sibling progress. Host tests also exercise unlink races and panic isolation. Explicit raises and uncaught throws preserve named origins and supported non-tail caller frames. The captured anonymous raise fixture also matches the BEAM-generated frame name and captured arity. Monitors also match pinned Elixir for failed case clauses, assignments, and try-else clauses, including the original term and source frame. Division and remainder by zero preserve the raw `:badarith` reason, the Erlang operation frame with its operands, and the next Elixir source frame. The frontend can distinguish anonymous functions with equal captured arity when the BEAM line table gives each a unique source position. Other runtime exceptions and overlapping anonymous source positions remain open. |
| G10 | verified | Literal supervisor child specs cover all three restart strategies and policies, ordered transitions, startup rollback, restart intensity and expiry, nested escalation, cooperative shutdown, timed kill, and immediate kill. A request-and-reply service verifies monitored failure, a fresh replacement, and progress in the unaffected child. |
| G11 | planned | The pinned dependency license inventory and tested commands for native executables, actors, ETF, and C FFI are available. Matrix closure, any additional platform qualification, distribution licensing, and final review remain open. [Examples](../examples/README.md) · [Dependency licenses](dependencies.md) |

## Upstream test coverage

The checks run selected pinned Kernel cases and the pinned Bitwise, Integer, Regex, List, String, Kernel.Sigils, Kernel.With, and Inspect atom, number, bitstring, tuple, and list modules in ExUnit. Elixir 1.20.5 passes 262 tests and 461 doctests. Native builds execute 133 selected cases, with ten Bitwise, fifteen Kernel, twelve Integer, twenty-five Regex, twelve List, sixteen String, eight sigil, twelve `with`, and twenty-three Inspect cases. The extractor preserves the assertions and substitutes a native `main/0` for the test runner. The `with` helpers and four Kernel cases use fixed defaults in place of process-dictionary reads. [Bitwise tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/bitwise_test.exs) · [Kernel tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel_test.exs) · [Integer tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/integer_test.exs) · [Regex tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/regex_test.exs) · [List tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/list_test.exs) · [String tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/string_test.exs) · [Sigil tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/sigils_test.exs) · [With tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/with_test.exs) · [Inspect tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/inspect_test.exs)

`Integer.ceil_div/2` rounds signed quotients toward positive infinity and preserves the arithmetic errors for zero or noninteger operands. The tests exercise arbitrary-precision division and promotion at the signed 64-bit boundary. `Integer.to_string/1,2` evaluates its arguments before checking their layouts and reports both invalid operands when necessary. The String suite adds the pinned duplication and Unicode whitespace trimming cases.

The upstream floor division test found that a float caused the compiler to reject the expression before the caller could rescue it. `Integer.floor_div/2` now evaluates both operands before raising `ArithmeticError` for noninteger values. The differential fixture also checks a parameter whose inferred layout can hold an integer or a float. [Floor division fixture](../tests/upstream/floor-div.ex)

`Integer.parse/1,2` parses a signed digit prefix and returns the remaining bytes as a view. The upstream case and a differential fixture cover custom bases, malformed input, integers wider than 64 bits, eager argument evaluation, and validation of the base before the input type. Invalid bases use Elixir's scalar inspection in the error message. [Integer parsing and floor division fixture](../tests/upstream/floor-div.ex)

The list endpoint adapters evaluate explicit defaults before selecting a value or raising `FunctionClauseError`. `List.first!/1` and `List.last!/1` raise `ArgumentError` on an empty list, and a rescue can bind and inspect the exception message. `List.flatten/2` flattens the first list and appends the second as a suffix, preserving nested values in that suffix. `List.wrap/1` preserves proper lists, including recursive list layouts. It returns an empty list for `nil` and wraps other values once. The upstream improper-list case and an added fixture cover finite typed cons prefixes with atom or integer tails, including a runtime choice between proper and improper lists. Native code preserves head and tail evaluation, patterns, exact and loose equality, `hd/1`, `tl/1`, `List.first/1,2`, and default inspection. `is_list/1` accepts these values and `length/1` raises on them. Variable-length improper prefixes and list adapters beyond the verified cases remain open. [List evaluation fixture](../tests/upstream/list-effects.ex)

Interpolated `~w(...)a` works with literals and local bindings whose possible text values can be inferred from the branch results and interpolation parts. The compiler builds the atom lists ahead of time and evaluates the original expression once at runtime. The fixtures cover the order of words and effects, duplicate atoms, Unicode whitespace, the 255-codepoint atom limit, and invalid UTF-8. Text read directly from argv receives a located diagnostic. [Sigil fixture](../tests/upstream/sigils.ex)

`Kernel.inspect/1` renders typed scalar values and unions of their layouts. The pinned frontend supplies the spelling of source atom literals, including quoted atoms, operators, and aliases. Large integers use the decimal representation. Integral floats from 1 through the last representable value below 10¹⁶ use a decimal suffix. Other floats use the pinned OTP shortest representation, including negative zero. The fixture checks malformed binary bytes, partial-byte bits with the default item limit, and one evaluation of the input. Default inspection also supports typed tuples and proper lists, including recursive list layouts and keyword lists. The nested differential fixture compares the shared 200-item limit, the 4,096-character charlist limit, escape sequences, atom keys, and mixed-layout list elements. Structs that use default inspection preserve declaration order and the Elixir spelling of field keys, including exceptions that carry a typed term or message. The frontend uses pinned protocol dispatch to identify those structs. Maps, custom Inspect implementations, and options remain open. [Scalar inspection fixture](../tests/upstream/inspect-scalars.ex)

## Native executable size

The optional `--small` profile uses a shared standard library built from the pinned Rust sources with `panic = "immediate-abort"` and without Cargo's default standard-library features. Both profiles use stripped static musl executables on linux-amd64.

| Executable | `--release` bytes | `--small` bytes |
| --- | ---: | ---: |
| Generated hello | 385,184 | 52,736 |
| Binary codec | 461,824 | 112,864 |

The codec corpus compares both profiles with Elixir. The host test runs the small hello executable in an empty filesystem root and checks an ordinary Elixir arithmetic error under `--small`. Cargo build events distinguish application dependencies from the shared standard library build. A separate single-`write` C hello control measured 13,976 bytes with static musl and 14,344 bytes with dynamic glibc on the pinned Nix toolchains. [Rust panic strategies](https://doc.rust-lang.org/nightly/reference/panic.html)

## Native tail-transfer timing

The `tests/m4/cycles.ex` fixture performs four sequences of ten million transfers and verifies its four output lines against pinned Elixir. On linux-amd64 with both native executables pinned to the same logical CPU, Hyperfine 1.20.0 measured a median of 284 ms before integer fast-path inlining and 154 ms after it, using nine runs and three warmups. The original Rust was identical at `e8d7caf` and `137b406`.

A separate seven-run comparison with two warmups measured 291 ms for the original native executable and 312 ms for precompiled Elixir with one scheduler. Their zero-transfer medians were 1.3 ms and 252 ms. These measurements include process startup and show that sustained native integer-transfer throughput still needs work on this fixture.

Borrowing match subjects and comparison operands reduced the median from 147 ms at `312de47` to 112 ms on the same fixture. Each executable ran on one logical CPU for eleven runs after three warmups with Hyperfine 1.20.0. Precompiled Elixir 1.20.5 with one scheduler took 303 ms, including startup. The zero-transfer medians were 0.39 ms for both native builds and 248 ms for Elixir. The difference between the respective zero-work and full runs still points to faster sustained transfers on Elixir. All three produced identical output for the full workload.

Two closures selected at runtime pass ten million transfers through a typed dispatcher with owned binary captures. The compiler infers the return layout through the forwarding closures. A separate loop constructs and replaces a binary larger than 64 bytes on each of two million transfers. Both fixtures match the Elixir output under the 256 KiB stack and 32 MiB address-space bounds for native executions.

One source function alternates between an atom and a tuple for ten million and ten million plus one tail transfers. The typed dispatcher keeps both compiled argument layouts and returns the final state. The fixture matches Elixir under the same resource bounds. Non-tail recursion also matches Elixir across these layouts and across mutually recursive functions with different result layouts. A mixed cycle keeps a loop for its tail calls and uses ordinary calls where the source has pending work.

When a recursive call uses a provisional result layout, the compiler checks it against the completed function and analyzes its consumers again if the layout changed. Quicksort exercises this with a base clause that returns an empty list and a recursive clause that returns a list of integers. The differential test checks empty input, duplicates, and integers beyond 64 bits.

An empty-list base clause supplies a provisional return layout even when the recursive clause appears first. The original matrix transpose and distance-one edit generator exercise this with nested list construction. The tests compare empty, regular, and ragged matrices, including arbitrary-precision entries. They also compare the generated edit patterns and their matches on ASCII and Unicode inputs.

## Pattern errors

The differential tests compare the Elixir exception message for an unmatched `with` else clause, a failed assignment, and a `case` failure that contains nested tuples, lists, binaries, charlists, maps, and structs. Diagnostics render struct fields in declaration order and use a deterministic order for map keys. Native stack traces, custom inspection, and the full range of Elixir's diagnostic formatting remain open.

Typed maps accept fixed-layout tuple keys with scalar leaves. A native map can hold several such key layouts at once. The tests exercise nested keys containing `1` and `1.0`, a pinned key chosen at runtime, a pin inside a tuple key pattern, and reconstruction through `for into: %{}`. Tuple fields with union layouts and other composite key forms remain open.

Partial-byte bitstrings can be keys, including fields of fixed-layout tuple keys. Tests compare an unaligned view with a literal, distinguish an eight-bit binary from longer keys sharing the same prefix, and replace an entry through an equivalent unaligned key. Literal bit syntax in a map pattern computes the key using Elixir's construction rules, including truncation to the given width.

`is_map_key/2` guards use exact typed key lookup. Tests cover matching and missing bitstring keys and preserve the argument order of both `Kernel.is_map_key/2` and `:erlang.is_map_key/2` in ordinary expressions.

`Map.put/3` and `:maps.put/3` insert or replace entries in typed maps. They evaluate arguments in their original source order and preserve the previous map. The tests widen both key and value layouts, retain separate entries for `1` and `1.0`, and match the resulting map with a pinned tuple key.

`Map.fetch/2` and `:maps.find/2` preserve the distinction between `{:ok, nil}` and `:error`. The tests match the successful result in `with` and verify the argument evaluation order for each API.

Single-key updates with `%{map | key => value}` evaluate the map, key, and value in source order, preserve the original map, and raise `KeyError` when the exact key is missing. Typed maps also support bracket lookup and `Access.get/2,3`. Differential tests cover the maze's tuple keys, eager evaluation of a lookup default, and a missing float key with an integer of the same value present.

A pattern alias keeps the layouts that can satisfy its structural pattern. Tests select between two struct types by their module tags and by required field names, then read a field from the alias in each clause.

The pinned-prefix fixture adapts cases from Elixir's binary tests. An inferred-size pinned substring and a pinned `<>` pattern both match a prefix supplied at runtime, including the empty prefix and views that start one bit into their backing storage. Pinned non-byte-aligned bitstrings match their exact bit width and leave the tail intact. Tests exercise an empty tail, a differing prefix of the same length, and a prefix longer than the subject. [Elixir binary tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/binary_test.exs#L262-L294)

Ordered comparisons read binary and bitstring contents from left to right. When one is a prefix of the other, the shorter value sorts first. The differential fixture checks 144 pairs against Elixir and an independent bit-by-bit reference. It covers aligned and unaligned views, partial bytes, and use in ordered guards.

The [binary codec example](../examples/binary-codec.ex) encodes a version, flags, payload length, and checksum. The payload begins one bit into a byte. Tests compare a fixed byte vector, arbitrary payload bytes, corrupted and truncated frames, and the 65,535-byte payload limit. Run `exn run examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 --native -- roundtrip café` to try the round trip.

## Cleanup

Native `try/after` runs cleanup after a successful body and after a runtime error. A try `else` clause matches only a successful body result and sees the enclosing scope. Ordered `rescue` clauses can match an exception class, a list of classes, or any supported source exception. They handle errors from the protected body. The tests cover output order, an unmatched `else` that raises `TryClauseError` outside the rescue clauses, and a cleanup error that takes precedence over the body outcome. Explicit `RuntimeError` raises preserve literal and dynamic UTF-8 messages. A `rescue error in RuntimeError` clause binds a typed exception struct with the original message. The tests match its message and compare it to an Elixir struct built from the same input. A bound `ArithmeticError` exposes the original arithmetic message and matches the constructible exception struct after division by zero. Native diagnostics display invalid UTF-8 messages as byte segments. Bindings for other exception classes and other explicit raises remain open. [Elixir `RuntimeError`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/exception.ex#L965-L987)

Native `throw/1` and `exit/1` carry typed reasons. Each catch matches the possible layouts for its kind inferred from the protected body and its reachable calls. A clause can match a thrown reason alone or explicitly match `:throw` or `:exit`. Ordered clauses support guards and preserve the original reason when none match. Tests cover atoms, UTF-8 and arbitrary-byte binaries, partial-byte bitstrings, nested tuple patterns, and interaction with `rescue`, `else`, and `after`. At the native command boundary, `:normal` and `:shutdown` end quietly. A shutdown tuple supplies the low eight bits of its nonnegative integer status on Linux and ends quietly with status zero for other payloads. Other tested reasons print an exit message and return status one. Catch clauses for `:error`, negative shutdown diagnostics, and complete Elixir formatting of uncaught reasons remain open. [Elixir `try`](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#try/1) and [Elixir command status](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/kernel/cli.ex#L127-L152)

`ArgumentError.exception/1` creates a typed struct from a binary, an empty keyword list, or a single `:message` keyword with a binary value. The differential checks exercise struct matching, message evaluation order, an unbound class rescue, and the uncaught `ArgumentError` banner.

A bound `WithClauseError` retains the term that missed the `else` clauses. The analyzer infers its layouts from the protected body and resolved calls. The native tests handle atom and tuple terms, match the exception struct, and compare the message with Elixir. `Exception.message/1` also reads the binary message of typed `RuntimeError`, `ArithmeticError`, and `ArgumentError` structs. General term pretty printing and additional bound exception classes remain open.

The `%_{}`, `%module{}`, and pinned module patterns require an atom-valued `:__struct__` field. Tests cover a declared struct, a map carrying a custom atom tag, a non-atom tag, and a missing tag. `Kernel.struct/1` constructs defaults for a literal module with a compiler-generated constructor captured from source or installed BEAM metadata. This also preserves the behavior of `struct/1` on definitions with enforced keys. The runtime module-selection and field-update forms remain open.

Rescue bindings for source `CaseClauseError`, `MatchError`, and `TryClauseError` preserve the original typed `term`, along with the existing `WithClauseError` binding. The differential fixtures exercise a binary and tuple returned by a reached helper, preserve single evaluation, and verify cleanup order when an inner `try` has no matching `else`. The message fixture checks the exception text for these short terms. [Rescue and cleanup fixtures](../tests/m3/cleanup.ex)

## Nested assignments

Assignments in eager operands and `case` subjects use the binding versions assigned by the Elixir compiler. Tests cover reads of the previous binding in a sibling operand, visibility after the expression, a pin in the following `case` clause, and the effect order before a nested match fails. In `with`, bindings created inside the right side of `<-` stay there. Ordinary assignment and effect steps make their bindings available to later steps and the success body. Tests exercise both rules and the outer binding visible in `else`. Bindings within bit syntax, comprehension steps, and conditional guards still need coverage.

List construction with `[head | tail]` shares a persistent tail when all new elements fit its native layout. When a prefix changes the element layout or the tail is an argv view, native code walks the tail once to build a list in the inferred layout. Tests cover choosing between tail layouts at runtime, sharing where the layout agrees, and evaluating the prefix before the tail. Improper lists remain open.

Native `hd/1` and `tl/1` read typed nonempty lists and argv. The tests select between list layouts and a nonlist value at runtime, compare the argument error for an empty list, and verify guard fallthrough. A bitstring construction also computes its segment width through `hd/1`.

## Guard narrowing

The compiler combines type restrictions from both sides of a guard conjunction and keeps the alternatives from a guard disjunction or repeated `when` clauses. The fixtures cover two independently narrowed tuple fields and guard sequences that accept either bytes or partial-byte bitstrings.

`Kernel.binary_part/3` and `:erlang.binary_part/2` support integer bounds and inputs that can be proved or selected from a finite union to be binaries. A negative length selects bytes preceding the position. The result shares the underlying storage, including for an unaligned binary. A nonbinary input or out-of-range bounds fail a guard or raise `ArgumentError` in an ordinary expression. The tests cover argument evaluation order, nested bit-pattern matching, pinned OTP error text, and a `defguardp` used in a disjunction that accepts an unaligned binary prefix or an atom. [OTP binary-part error formatting](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/kernel/src/erl_erts_errors.erl#L209-L234)

`bit_size/1` and `byte_size/1` accept inputs selected from a finite union containing bitstrings. In a guard or a computed pattern width, a nonbitstring fails the match. Ordinary calls report the pinned `ArgumentError`. Tests cover zero width, bounds beyond the input, a width computed from a pinned bitstring, and rounding a three-bit value up to one byte.

## Function captures

A named capture can be stored, returned, and passed to a function. The tests cover a local private function, a captured `IO.puts/1` adapter, and a tail call through a capture. Anonymous functions retain the values of their lexical captures, including captures used in pins. Fixtures exercise nested closures, multiple clauses and guards, capture shorthand, and exact and loose equality of captured values. A call can choose among several typed targets at runtime if each accepts the supplied arity. It evaluates the receiver before the arguments and evaluates each argument once. A source function can have distinct native bodies for different reachable argument layouts, including separately typed recursive loops. Runtime errors for non-callable values remain open.

`:erlang.fun_info/2` with literal `:arity` reports the Elixir argument count for a supported function value. Tests cover captures, closures with lexical state, and a runtime choice between arities. Reading arity leaves an otherwise unreachable function body out of the executable.

`apply/2` invokes reachable captures and closures using typed proper lists. The runtime picks the layout of the actual callable and checks the argument count before invoking it. The fixture compares empty and reversed argument lists, captured state, choices of arity and list layout, and `BadArityError` for a named capture. A direct invocation can also dispatch a union containing a function and another value. It raises `BadFunctionError` if the nonfunction value is selected. [Application fixture](../tests/m3/apply.ex)

## Grapheme segmentation

The native grapheme operations use Unicode 16.0 data from `unicode-segmentation` 1.12.0. Elixir 1.20.5 delegates segmentation to `:unicode_util.gc/1`, and the pinned OTP 28 oracle reports Unicode 16.0 for that module. Tests cover `String.length/1`, `graphemes/1`, `first/1`, `last/1`, `next_grapheme/1`, and `next_grapheme_size/1`. Each malformed byte forms its own grapheme. Slice results share the original bytes, including views into unaligned input. The next-grapheme operations grow the scan window only while the first cluster might continue. Programs that reach these adapters link the segmentation package, including programs that also require arbitrary-precision integers. [Elixir implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/string.ex#L2020-L2158) and [unicode-segmentation version history](https://github.com/unicode-rs/unicode-segmentation/blob/master/README.md)

The [grapheme clipping example](../examples/grapheme-clip.ex) walks the requested prefix with `String.next_grapheme_size/1` and returns a binary slice. The differential tests cover combining marks, emoji sequences and flags, a CRLF cluster, malformed bytes, and limits from negative values to arbitrary-precision integers. Run `exn run examples/grapheme-clip.ex --entry ExNativeGraphemeClip.main/0 --native -- 2 'é👩‍🔬Z'` to clip the sample text to two graphemes.

`String.at/2`, `String.split_at/2`, and `String.slice/3` also return views into the input. Their negative positions follow the respective Elixir rules for indexing and clamping. The native String tests include malformed UTF-8 and graphemes formed by combining marks. A differential fixture checks arbitrary-precision positions and lengths, negative lengths, and eager argument evaluation for a zero-length slice. [Grapheme positioning fixture](../tests/upstream/grapheme-range.ex)

`String.reverse/1` reverses the graphemes within each valid UTF-8 run and preserves malformed bytes between runs, matching pinned Elixir. `String.codepoints/1` and `String.next_codepoint/1` share the input bytes in their results and return malformed bytes individually. The code-point-only build omits grapheme segmentation tables. The upstream cases and a differential fixture cover combining marks, regional indicators, CRLF, surrogates, and truncated UTF-8. [UTF-8 traversal fixture](../tests/upstream/grapheme-range.ex)

Native `String.split/1` implements the byte-level whitespace split used by interpolated `~w` string lists. Tests exercise all 22 breakable whitespace codepoints, the three nonbreaking spaces, malformed bytes, empty output, and unaligned binary views. The split shares the input bytes and omits the grapheme package. [Elixir `String.Break`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/unicode/unicode.ex#L467-L553)

Native `String.trim/1`, `trim_leading/1`, and `trim_trailing/1` share the byte matcher and include nonbreaking spaces. The tests compare leading and trailing behavior independently, malformed and incomplete encodings, all-whitespace input, and unaligned views. The result is a binary slice. [Elixir `String.Break` trim functions](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/unicode/unicode.ex#L494-L547)

The two-argument variants strip repeated exact byte patterns from the requested edges. They preserve unmodified binaries and share the source storage for slices. Tests cover overlapping patterns, malformed UTF-8, an unaligned view, and the `ArgumentError` message for an empty pattern.

Interpolated `~w` with the `c` modifier uses native `:lists.map/2` with the captured `String.to_charlist/1` function. The list adapter accepts statically known unary callables and typed proper lists or argv. Tests cover an empty list, a closure with captured binary state, and the order of evaluating the callback, its input list, and each element. Runtime conversion to arbitrary new atoms remains open. [Elixir word sigil expansion](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/kernel.ex#L6552-L6586)

The pinned sigil cases exercise raw and interpolated string and charlist forms, heredocs, delimiter handling, and newlines. Their lowering uses exact `:lists.member/2` for proper lists and `List.to_charlist/1` for typed chardata. The chardata adapter permits a code point to span adjacent binary segments and reports the failing segment when a continuation is malformed or interrupted by an integer. The built-in sigil fixture also checks literal and interpolated word forms, interpolated `~r`, raw `~R`, and ISO calendar values for `~D`, `~T`, `~N`, and `~U`. [Built-in sigil fixture](../tests/upstream/sigils.ex)

## Regular expressions

The frontend extracts source bytes and options from literal `~r` and `~R` values. A native program compiles those bytes using a static PCRE2 10.47 library, the version reported by the pinned OTP oracle. Tests cover `Regex.match?/2`, `String.match?/2`, and `=~`, with backreferences, lookahead, Unicode properties, caseless matching, the CRLF newline option, NUL bytes, and invalid UTF-8. The tests also check that binary substring matching omits PCRE2 and that the regex executable has no shared library dependencies. [Elixir modifier translation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L975-L999) and [PCRE2 API](https://www.pcre.org/current/doc/html/pcre2api.html)

`Regex.run/2` returns `nil` or the first match and its captures. Capture results use views of the subject bytes, including views of unaligned binaries. A missing group before a matched group produces an empty binary. Groups after the last match are omitted. The tests cover those cases, empty matches, embedded NUL bytes, and invalid UTF-8. [Elixir `Regex.run`](https://elixir.hexdocs.pm/1.20.5/Regex.html#run/3) and [PCRE2 capture offsets](https://www.pcre.org/current/doc/html/pcre2api.html)

`Regex.run/3` accepts a literal keyword list selecting binary or byte-index results and the `:all`, `:first`, `:all_but_first`, `:none`, and `:all_names` capture modes. A literal list of atom or binary names selects groups in the supplied order. `:all_names` uses alphabetical order. Native named selection requires distinct group names. The offset can be computed at runtime. The first duplicate key takes effect, and evaluation still runs each offset expression in source order. The tests distinguish a missing group from a zero-width match and compare the error messages for offsets outside the option range, outside the subject, and inside a UTF-8 character. [Elixir `Regex.run`](https://elixir.hexdocs.pm/1.20.5/Regex.html#run/3) and [OTP option parsing](https://github.com/erlang/otp/blob/OTP-28.5/erts/emulator/beam/erl_bif_re.c#L358-L367)

`Regex.named_captures/2` and `/3` return a typed map or `nil` for patterns with distinct group names. Values can be binary views or byte-index and length pairs. A match with no named groups returns an empty map. Tests cover unmatched groups and offsets into the subject. [Elixir `Regex.named_captures`](https://elixir.hexdocs.pm/1.20.5/Regex.html#named_captures/3)

`Regex.compile!/1` and `/2` compile runtime binary patterns with default options, a literal string of supported modifiers, or a literal list of supported Erlang options. Interpolation in `~r` uses this path. String and regex interpolation accept binaries, atoms, integers, floats, chardata lists, and typed structs with a reachable source `String.Chars` implementation. Tests select among these layouts at runtime, cover empty text for `nil`, Unicode atoms and charlists, arbitrary-precision decimal formatting, and verify that the custom implementation runs once per interpolation. A missing implementation gives a located protocol diagnostic. The regex tests also cover the compiled struct's source and options, exported equality, NUL bytes, and the pinned PCRE2 error text and byte position for invalid patterns. Runtime modifier strings, dynamic and additional Erlang options, and invalid modifier handling remain open. [Elixir `String.Chars`](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/string/chars.ex#L27-L63) and [Elixir compilation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L206-L237)

`Regex.replace/3` accepts a binary replacement with numbered captures and escaped backslashes. The tests compare the original RPN comment cleanup, empty matches, CRLF and Unicode offsets, missing captures, and malformed replacement diagnostics with pinned Elixir. Template errors are reported only if a match exists. [Elixir replacement semantics](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/regex.ex#L809-L973)

`Regex.replace/3,4` also accepts a synchronous typed callback that returns a binary. Its first argument is the whole match and the remaining arguments receive captured binaries, padded with empty binaries when needed. Literal `global: false` options apply to templates and callbacks. The matcher reports match and depth limits as `SystemLimitError` before calling any replacement. Tests verify that a later failed match leaves callback effects unexecuted and that `global: false` stops after the first match. [Replacement fixture](../tests/m5/regex-replace.ex)

`Regex.scan/2,3` returns capture rows for every match and uses the same typed capture selection and byte offsets as `Regex.run/3`. Tests distinguish an empty scan from empty rows, cover missing and named groups, and verify Unicode byte offsets and offset errors.

The native regex scan reuses match storage and validates a UTF-8 subject once on ordinary character boundaries. For two native release builds running on one logical CPU, replacing every `é` in a 16 KiB subject fell from 95.36 ms to 3.60 ms after removing repeated validation. The 64 KiB case fell from 887.49 ms to 8.00 ms. Each median uses five interleaved measurements after two warm-up runs per build, includes process startup and output, and checks the full result.

Native `Float.to_string/1`, `:erlang.float_to_binary/2` with `[:short]`, and float interpolation link the shortest decimal formatter from the pinned OTP source. The differential corpus decodes unaligned 64-bit fields and compares the exact spelling for positive and negative zero, subnormals, finite extremes, and 2,048 seeded bit patterns. It also checks that NaN and infinity fail the float pattern and that regex interpolation preserves the float text. The hello-world fixture omits the formatter. [OTP shortest float conversion](https://github.com/erlang/otp/blob/OTP-28.5.0.8/erts/emulator/ryu/d2s.c)

`IO.puts/1` writes formatted floats from a stack buffer. The same corpus checks direct output and a runtime choice between integer and float layouts.

`Float.parse/1` returns the parsed float and a slice for the remaining bytes, or `:error` for an invalid prefix. Differential tests cover signed zero, incomplete exponents, underflow, overflow, non-UTF-8 remainders, and 256 seeded decimal prefixes. `round/1` rounds ties away from zero and promotes results that exceed a signed 64-bit integer. `elem/2` on a union with a tuple member reports the Elixir argument error when the runtime value belongs to a non-tuple member.

`Regex.compile/1` and `/2` accept the same supported options and return `{:ok, regex}` or `{:error, {reason, byte_position}}` for pattern syntax errors. An invalid literal modifier string returns `{:error, {:invalid_option, suffix}}`, where the suffix starts at the first unknown modifier. A tuple pattern such as `{:ok, regex}` narrows the compiler's tagged layouts to the success value, including across a function return. The reason is a charlist. The tests match both forms, check an offset after a non-ASCII character, and use the compiled regex directly through an alias in the success pattern. [Elixir `Regex.compile`](https://elixir.hexdocs.pm/1.20.5/Regex.html#compile/2)

## Custom collectors

For a statically typed struct, `for ... into:` can call a reachable `Collectable.into/1` implementation and invoke its returned function. The native accumulator can move among a finite set of inferred layouts across `{:cont, item}` calls. Tests cover a transition from an atom to a tuple to a binary, initialization before generator effects, exact uniqueness, and finalization of empty input. The halt callback receives the initial accumulator even after a layout change. An error in the halt callback replaces the protected error. A finalization error propagates directly. An accumulator that nests its previous state can exceed the inference limit and receives a located `EXN-LIMIT` diagnostic. [Elixir compiler implementation](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L156-L190)

## Custom enumerable delegation

A custom `Enumerable.reduce/3` may delegate through reached named three-argument functions when each forwards the accumulator and reducer unchanged. The source proof follows both remote and private calls to the native list or range implementation. The fixture checks runtime selection between direct and helper delegation, one execution of each setup effect, and the original helper names in reachability paths. Effects that run after enumeration still need a cleanup-aware lowering.

A reachable struct `Enumerable.reduce/3` implementation can tail-delegate to `Enumerable.List.reduce/3` or `Enumerable.Range.reduce/3`. Multiple clauses and `case` or `cond` branches may select the source when they all delegate to the same built-in reducer and pass the reduction state and callback through unchanged. Native execution runs the selected source effects once before traversal. Tests cover guarded clauses, source effects, filters, empty input, range traversal, use with a custom collector, and the original protocol function name on a failed clause match. An implementation that reads the reduction state or callback before delegation or performs work after the delegated call receives a protocol diagnostic. Arbitrary state transitions and mixed reduction domains remain open.

Custom list and range delegates may assign the delegated result, run effects that are independent of that result, and return it unchanged. The compiler evaluates the source and captures once, then runs those effects after successful traversal. Differential cases cover an empty source, skipped items, a raising body, a named helper, `Enum.reduce/3`, and nested `Enum.flat_map/2`. Delegates that inspect or modify the reduction result still require general protocol lowering. [Enumerable fixture](../tests/m6/collectable.ex)

`Enum.map/2` uses the same native traversal for typed proper lists, argv, integer ranges, plain maps, and supported custom enumerables. The source expression runs before the callback expression, and traversal invokes the callback once per item. Tests cover a closure with effects, empty input, a captured function, and the effects of a custom `Enumerable` implementation.

`Enum.each/2` runs the callback once per item, discards its values without constructing a result list, and returns `:ok`. Differential tests cover callback creation on empty input, a descending range, and argument order. `Enum.join/1` joins typed binary lists with the default empty separator, including lists produced by `Enum.map/2`.

`Enum.filter/2` uses the same sources and keeps elements whose callback result is truthy. Tests cover `nil` and zero, callback creation on empty input, descending ranges, maps, argv, and custom enumerable delegation. `Enum.reverse/1`, `Enum.take/2`, and `Enum.fetch/2` support typed proper lists and argv. `Enum.min/1` supports scalar elements on those sources, including mixed numeric ties and `Enum.EmptyError` on empty input. List tests cover negative and arbitrary-precision bounds, out-of-range fetches, and `List.duplicate/2` with zero and negative counts.

`Enum.find_index/2` and `Enum.split_with/2` support a known proper list layout or argv. `find_index` stops at the first truthy result. `split_with` visits each item once and preserves order in both result lists. Tests cover the order of source and callback effects, empty input, and zero as a truthy callback result. The quicksort fixture exercises partitioning and ordinary recursion together.

Comprehensions and callback-based enumeration can traverse proper lists whose layout varies at runtime. The loop reads elements from the selected list directly. A differential fixture chooses among an empty list, a linked list of integers, and an argv view. It verifies iteration order, an integer guard, mapping, short-circuit indexing, and partitioning. The quicksort and collection-division fixtures use `Enum.each/2` to print the resulting lists.

When `Enum.join/1` immediately consumes `Enum.map/2` with binary results, the generated traversal appends each mapped value to a byte buffer. This preserves source and callback evaluation order, including empty inputs and mapper errors. Ordinary `Enum.map/2` collects into a temporary vector and materializes a linked list whose tails can share storage.

`Enum.join/1,2` also accepts typed proper lists with `String.Chars` elements. The tests cover binary values, `nil`, atoms, arbitrary-precision integers, floats, Unicode charlists, and a native struct implementation of `String.Chars`. With nonbinary mapper results, the mapping phase finishes before the string conversions run.

`String.split/2,3` accepts a single binary delimiter and literal `parts` and `trim` options. Nonempty delimiters split by byte position. An empty delimiter splits at grapheme boundaries, including the leading and trailing empty pieces when requested. The tests cover repeated delimiters, invalid UTF-8, Unicode clusters, and early termination at the part limit. A known nonempty delimiter omits the grapheme dependency.

`Regex.split/2,3` and the corresponding `String.split` calls accept compiled patterns. The native splitter preserves argument order and supports literal `:on` and `:include_captures` along with `:parts` and `:trim`. `Regex.source/1`, `Regex.opts/1`, and `Regex.names/1` expose the stored pattern, options, and sorted capture names. `Regex.escape/1` escapes the pinned metacharacter bytes without linking PCRE2 and preserves other bytes, including invalid UTF-8. The tests compare retained empty pieces, zero-width matches, Unicode and CRLF offsets, and the remaining bytes at the part limit. Regex splitting shares the native match loop used by replacement and returns slices of the original input.

`String.starts_with?/2` accepts a binary or a typed list of binary prefixes. `String.replace_prefix/3` replaces one matching prefix and can return a slice when deleting it. Both operations compare bytes, including NUL and invalid UTF-8. Tests verify mixed prefix layouts, empty prefixes, matches within a grapheme, and argument evaluation order.

`Map.new/2` runs a callback over a typed enumerable and builds the map directly from its key-value pairs. The tests verify callback effects in source order, replacement of duplicate keys, distinct integer and float keys, and empty input. The original XML attribute extraction uses `Regex.scan/3` and `Map.new/2` together.

`Stream.iterate/2` works with `Enum.take/2` and `Enum.fetch/2` for a finite set of inferred state layouts. Each enumeration starts from the stored seed. Taking zero values and fetching index zero leave the step callback untouched, and fetching a later index retains only the current state. The tests verify step effects, repeated enumeration, layout changes, and errors from a callback encountered during negative traversal. The original streaming Fibonacci fixture compares indexes through 1,000 with pinned Elixir.

`Stream.resource/3` works with the same consumers for typed proper-list batches and `:halt` results. `Enum.take/2` skips startup for zero items. Once started, the resource cleans up the latest state on completion and early termination, and it uses the preceding state if the step callback raises. Tests cover cleanup errors, negative and out-of-range indexes, and empty batches. The original Halton sequence matches Elixir for bases 2, 3, 7, and an arbitrary-precision base.

`Enum.reduce/3` supports the same sources with a known two-argument callback. The source, seed, and callback expressions run in that order before traversal. Tests exercise a callback that matches partial-byte bitstrings and moves its accumulator among atom, tuple, and bitstring layouts, including empty input and a custom enumerable.

## Comprehension generators and reductions

Binary generators can take their full frame width from a pinned runtime integer. The tests cover unaligned sources, widths in bits and bytes, incomplete final frames, and negative or arbitrary-precision widths. A fixed zero-width generator receives a compile-time diagnostic. A computed zero-width frame raises `ArgumentError` in native execution because traversal cannot advance.

A map can supply `{key, value}` pairs when the compiler can rule out an atom `:__struct__` tag. The tests cover filtering into another map, reduction, empty input, `1` and `1.0` as separate keys, and a non-atom value under `:__struct__`. Map iteration order is unspecified. The tests compare map contents and order-independent reduction results. [Elixir maps](https://elixir.hexdocs.pm/1.20.5/Map.html)

The [event index example](../examples/event-index.ex) parses binary prefixes with `with`, skips malformed integer records, and builds a mixed-key map with `for into: %{}`. Tests distinguish integer `1` from float `1.0` and confirm that equivalent spellings of an arbitrary-precision integer coalesce. Run `exn run examples/event-index.ex --entry ExNativeEventIndex.main/0 --native -- int:1 real:one text:label` for the three key types.

`for ... reduce:` evaluates its outer generator expression before the initial accumulator. A custom enumerable starts its reduction after both are available. The differential tests cover these effects for list, binary, and delegated generators. An accumulator can change among a finite set of inferred layouts. The fixtures transition from an atom to a binary to a tuple and preserve the original atom for empty input. Repeatedly nesting the previous accumulator can exceed the compiler's inference limit and produces a located `EXN-LIMIT` diagnostic. [Elixir comprehension lowering](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/src/elixir_erl_for.erl#L217-L274)

Native `Stream.unfold/2` defers each callback until enumeration. `Enum.take/2` and `Enum.fetch/2` accept numeric bounds and indices, including negative values for finite streams. Enumeration stops at `nil` or when a forward consumer has enough values. A malformed callback result raises `CaseClauseError`. Tests cover changing state and element layouts, exact evaluation order, and the original Fibonacci sequence through 100 values. The sibling example is runnable as an Elixir script at `5f9a5e3`. [Unfold fixture](../tests/snippets/stream.ex)

`is_function/2` compares the runtime arity of admitted functions, closures, and stream functions. Invalid arities produce the pinned argument errors during ordinary calls and fail the guard when used as a guard. Tests compare captures, stream wrappers, very large arities, and nonfunction values.

## Real-world snippet regressions

The [snippet fixtures](../tests/snippets/workloads.ex) retain the original modules at `d1542782a574` and add entry points for differential tests. Population count covers every byte and inputs that truncate to a byte, including negative and arbitrary-precision integers. Byte reversal covers UTF-8 and arbitrary bytes. The greeter uses default arguments and joins proper binary lists, empty lists, and argv. Both the recursive and enumerative Fibonacci functions match an independent integer reference. [Source repository](https://github.com/pmarreck/elixir-snippets/tree/d1542782a5742d1e1c31eb0d142abd3e37f23de9) and [fixture license](../tests/snippets/LICENSE)

The `repeat` macro uses `Range.new/2` when its bound comes from argv. The native range preserves the inferred direction and emits the pinned Elixir deprecation warning once on descending ranges. The fixture compares stdout exactly and checks the shared warning message. Elixir also prints a stack trace with the warning.

The original [maze renderer](../tests/snippets/maze.ex) runs natively with a supplied wall map. It exercises tuple-key lookup inside nested range traversals, proper-list concatenation with `++`, recursive flattening with `List.flatten/1`, and byte repetition with `String.duplicate/2`. Native output matches Elixir for three board sizes.

The maze renderer benchmark uses the original `Maze.get/3` to render 500 boards with alternating wall maps, a height of 20, and widths from 20 through 22. The native optimization keeps machine-sized ranges in fixed-width arithmetic even in programs with arbitrary-precision integers and borrows tuple keys for exact map lookups. The range tests exercise the transitions at both signed 64-bit limits.

| CPU affinity | Native startup | Elixir startup | Native render before | Native render after | Elixir render |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 logical CPU | 2.06 ms | 255.85 ms | 141.72 ms | 118.10 ms | 36.58 ms |
| 12 logical CPUs | 1.60 ms | 244.02 ms | 141.34 ms | 117.70 ms | 36.48 ms |

The startup medians use zero boards and include process launch and exit. The renderer medians start at the ready line after 20 warm-up boards and end at the checksum line. Each series uses nine samples after three discarded runs, with one Elixir scheduler per available logical CPU. The native baseline is `r124-a407fb`. Both native builds use `--release`, and the Elixir modules are precompiled on the pinned runtime.

Fusing the two inner `Enum.map/2 |> Enum.join/1` calls reduced the one-CPU release median from 131.35 ms at `r125-3e1620` to 80.57 ms. Precompiled Elixir took 38.52 ms in the same interleaved run. Nine measured samples followed two discarded runs per binary, each with 20 boards of in-process warm-up. All timed runs produced checksum `4223414`.

Borrowing from OTP's private binary append, native bit construction can reuse the backing vector of a uniquely held buffer. Shared binaries and slices supply their bytes through the normal bit writer. Binary collectors hand off their completed vectors without copying the payload. In a separate interleaved run on one logical CPU, the release median for 500 boards fell from 71.92 ms at `r126-aa3aa6` to 60.21 ms with the same checksum. Precompiled Elixir took 36.00 ms.

For lookups with atom and integer tuple keys, the compiler scans tables whose allocated capacity is at most three entries and hashes the key for larger tables. In a separate comparison with buffer reuse enabled in both builds, this cut the 500-board release median from 61.41 ms to 50.03 ms on one CPU. Precompiled Elixir took 36.46 ms.

The [original maze generator](../tests/snippets/maze-generation.ex) also compiles with an explicit integer seed triplet. Its native grid matches pinned Elixir for five board dimensions and seeds, including negative and arbitrary-precision seeds. The check independently verifies the boundary, cell connectivity, and the expected number of passages in the spanning tree. The native target supports legacy `:random.seed/1` and `:random.uniform/1`, discarded `:rand.seed/2` results for `:exs64` and `:exsss` with integer triplets, and list `Enum.shuffle/1`. The random fixture checks both shuffle sequences, seed replacement, and boundary errors against Elixir and checks that unseeded shuffles preserve the input elements.

The separate full generator benchmark varies the width from 20 through 22, fixes the height at 20, and advances the seed on every board. The native release executable and precompiled Elixir both produced checksum `4129450` for 500 boards. Hyperfine 1.20.0 measured seven runs after two warmups on one logical CPU with one Elixir scheduler. Medians included process launch and exit. The zero-board median was 2.30 ms native and 262.70 ms Elixir. The 500-board median was 10.29 s native and 0.93 s Elixir. An instrumented copy-on-write build counted 628,560 wall-map copies containing 308,280,410 total entries.

The compiler uses a shared hash trie when a reachable function updates a map. An update copies the nodes along the affected hash path and reuses unaffected branches. The map fixtures verify that previous snapshots retain their values and that unequal keys with identical hashes remain distinct. Read-only map programs keep the existing hash table. Small literal shuffles also decorate elements on the stack before sorting, preserving the pinned random sequence and leaving the original lists immutable.

| Original maze generator | Copy-on-write table | Shared hash trie and shuffle | Elixir |
| --- | ---: | ---: | ---: |
| Zero boards | 0.661 ms | 0.513 ms | 257.384 ms |
| 500 boards | 11,170.746 ms | 1,217.399 ms | 950.674 ms |
| Stripped native bytes | 520,808 | 514,952 | |

The one-CPU medians use seven measured runs after two warmups in alternating order. Both native executables are size-optimized release builds and the Elixir module is precompiled. The timer includes process launch and exit. Every one-CPU 500-board run checked the same checksum. On 12 logical CPUs, Hyperfine medians from five runs after one warmup were 9.469 s for the old build, 1.179 s for the new build, and 0.936 s for Elixir. The zero-board medians were 0.787 ms, 0.558 ms, and 246.719 ms. Map traversal depends on the hash path and the shuffle uses four elements on this workload, so the changes target copying and allocation.

The `--fast` profile statically links mimalloc 3.5.3 for Rust allocations. It uses the same application optimization settings as `--release`. On the 20-board allocation probe, `strace` counted 2,281 mappings and 2,278 unmaps in the release build, and five mappings and zero unmaps in the fast build.

| Profile | Bytes | Startup, 1 CPU / 12 CPUs | Warmed 500 boards, 1 CPU / 12 CPUs |
| --- | ---: | ---: | ---: |
| `--release` | 514,088 | 0.732 / 0.955 ms | 1,255.948 / 1,251.275 ms |
| `--small` | 159,112 | 0.510 / 0.754 ms | 1,232.475 / 1,218.801 ms |
| `--fast` | 751,728 | 29.615 / 25.428 ms | 438.843 / 432.902 ms |
| Elixir | | 282.965 / 288.947 ms | 706.081 / 698.084 ms |

Each median uses seven measured samples after two warmups in alternating order. The startup run generates zero boards and includes process exit. The warmed run prints the checksum for 20 boards before the timer starts and the checksum for the next 500 boards when it ends. The fast startup samples ranged from about 7 to 73 ms in this series. All three native executables were stripped, linked against musl, and had empty Nix store reference lists.

The small profile uses dlmalloc 0.2.14 for native applications with reachable map updates. Trivial programs keep their existing allocator. In a separate interleaved comparison, the change added 2,376 bytes to the maze generator. Each native executable produced the exact Elixir checksums and had no Nix store references.

| Profile | Bytes | Startup, 1 CPU / 12 CPUs | Warmed 500 boards, 1 CPU / 12 CPUs |
| --- | ---: | ---: | ---: |
| Previous `--small` | 159,112 | 0.624 / 0.774 ms | 1,144.163 / 1,146.656 ms |
| Current `--small` | 161,488 | 0.477 / 0.778 ms | 666.242 / 664.623 ms |
| Elixir | | 262.521 / 249.074 ms | 676.922 / 665.103 ms |

This comparison used seven measured samples per affinity mask, with the same zero-board startup and 20-board warm-up procedures. Small-profile steady-state results were close to pinned Elixir at both affinities.

Build a fast generator with `exn build tests/snippets/maze-generation.ex --entry NativeMazeGeneration.benchmark/0 --native --fast --out maze-benchmark`. Run `./maze-benchmark 500 20` to print a warmup checksum followed by the 500-board checksum.

The `NativeSnippetWorkloads.population_benchmark/0` entry point at `r119-94cd31` sums the original snippet's counts for integers from one through the supplied limit. The native release executable and precompiled Elixir 1.20.5 both printed `7999937` for two million inputs. Hyperfine 1.20.0 measured eleven runs after three warmups on one logical CPU, with one scheduler for Elixir. Build and compilation times are outside these process-runtime measurements.

| Input count | Native median | Elixir median |
| --- | ---: | ---: |
| 0 | 0.38 ms | 244 ms |
| 2,000,000 | 1,679 ms | 327 ms |

The two-million-input run took about 5.1 times as long in native code. The difference between the zero-work and full-run medians is approximately 1,679 ms for native and 83 ms for Elixir.

### Additional snippet survey

The functional FizzBuzz example from sibling commit `ca0fe36` runs natively using its recursive `curry/3` and `apply/2`. It also exercises `Range.new/3` with a runtime endpoint and binary concatenation across a union. The fixtures compare FizzBuzz output through 300, an empty range, range-step errors, and a nonbinary concatenation error against Elixir. [Functional FizzBuzz fixture](../tests/snippets/functional-fizzbuzz.ex)

The original RLE encoder and decoder from sibling commit `b2f43ca` run natively. The compiler preserves the types at the front of a list while retaining its shared storage. In the encoder, the updated run tuple at the head can never match the following integer. Ruling out that branch prevents the compiler from inferring another nested tuple on each recursive call. Tests compare exact encoded runs and decoded values against Elixir and an independent grouping oracle, including 5,000 identical values and a seeded mixed input. [RLE fixture](../tests/snippets/rle.ex)

Pinned Elixir 1.20.5 parses all 57 tracked Elixir files after the repairs at `10cad0f` and `732b255` in the snippet repository. The repairs also cover a UUID guard that previously failed during module compilation and replace the old chunk and partition APIs in two benchmarks and examples. Bounded probes extract the original module declarations where a script includes top-level benchmarks, CLI I/O, or ExUnit tests.

The [additional fixtures](../tests/snippets/additional.ex) compare the original FizzBuzz, both factorial versions, the fixed-point combinator, Damerau-Levenshtein distance, ID3v1 binary parsing, ordered-list check, power-of-two check, and `returning` macro against Elixir and independent expected outputs. ID3 tests place the tag after audio prefixes of different byte lengths and use the pinned size from sibling commit `e9a7e69`. The parser check calls `parse_binary/1` directly. The restored Caesar rotation and UUID validator also run natively. The Caesar fixture supplies input through argv and calls the binary transformation directly. The integer-power fixture calls the original `Math.Integer.algorithmic_pow/2` with zero, signed, and arbitrary-precision inputs.

The original `Collection.divide/2` matches Elixir for runtime bucket counts and input values. The test compares every bucket boundary and value, including empty buckets, duplicate values, and arbitrary-precision integers.

The original printable-binary codec matches Elixir's encoded text and round-trips all 256 byte values. Its invalid-character errors exercise `Kernel.inspect/1` on binary values. The binary inspection tests cover escaped characters, invalid UTF-8, Unicode, and both default output limits. Integer bit segments accept a typed union containing integers and report the segment error when given another value. The tests also check error precedence when the segment size is invalid.

The original Sparkline uses regex splitting, `Float.parse/1`, `Enum.min/1`, `Enum.max/1`, and `round/1`. The fixture compares printed sparklines for integer, fractional, signed, and exponent input. It also checks the error when every value is equal and the numeric representation retained for equal extrema.

The regex exercise from sibling commit `8d6e1ed` runs natively. The compiler retains each literal atom-key field's layout while storing the map in the existing homogeneous table. A pattern can therefore recover the proper list at `:stack` even when `:debug` is an atom. The fixture compares the original scanner's result and debug output, including Unicode character sets, missing delimiters, and malformed sets. [Regex exercise fixture](../tests/snippets/regex-exercise.ex)

The original suffix matcher, Halton sequence, and cookie-header matcher are exercised from sibling commit `5f9a5e3`. The fixture compares UTF-8 suffix matching and truncation, exact rational fractions from `Stream.resource/3`, and clause priority when cookie headers repeat. An independent digit-reversal oracle checks the Halton fractions, including a base wider than 64 bits. [Additional snippet fixtures](../tests/snippets/more-samples.ex)

The original deep-value search from sibling commit `5f9a5e3` runs natively with `Enum.flat_map/2` over typed maps. The differential fixture checks a nested match, a top-level match, and an absent value. The adapter traverses each mapper result before invoking the mapper again. The tests cover mapper effects, empty lists, one-level flattening that retains nested lists, and integer ranges. [Deep-value fixture](../tests/snippets/find-deep-values.ex)

| Snippet | First observed blocker |
| --- | --- |
| XML | Recursive return layout inference in `Xml.element/2` after lowering prefix tests and replacement |

The original numbers-to-words implementation, including its integer-power dependency, compiles with a recursive list layout for nested groups of binary words. The differential fixture compares negative and zero inputs, large groups up to decillions, and the source error beyond its range. It exercises exact and loose nested equality, list length, and flattening with a suffix that retains nested values. Recursive layouts currently cover direct self recursion that returns a proper list with scalar leaves. [Numbers-to-words fixture](../tests/snippets/numbers-to-words.ex)

## M7 reachability and pruning

The [M7 check](../tests/m7/check.py) builds the same filtering entry with and without an extra module that defines a second `Enumerable` implementation, an unused recursive function, and a pipeline that reaches regex, grapheme segmentation, and arbitrary-precision integers. The two builds produce identical emitted Rust, Cargo manifests and lockfiles, and executable bytes. The expanded build still matches Elixir output and reports the original closure and enumerable paths. Selecting the extra pipeline as the entry makes its enumerable path and all three dependencies appear in the reachability report.

Generated Rust includes typed layouts referenced by retained functions and their transitive storage dependencies. The compiler follows layout names from the emitted code through the declarations. It preserves generated line locations after assembling the declarations. The seeded maze fixture checks that every declared layout is referenced, and the specialization fixture verifies that the entry's source map still resolves to the generated function.

The same check exercises an accumulator that starts as an integer and then becomes a tuple. The compiler follows calls in the final typed program from the entry and drops abandoned function specializations before recursion lowering and code generation. The check verifies that only the surviving specialization is emitted, that its source function remains reachable, and that the executable matches Elixir.

For the `r147-d08b38` sources on linux-amd64, the stripped, statically linked musl builds of three sample programs matched precompiled Elixir 1.20.5. The byte counts describe executable files. Each timing includes launching the process, running the example with its default input, and exiting.

| Example | Release bytes | Small bytes | Release, 1 / 12 CPUs (ms) | Small, 1 / 12 CPUs (ms) | Elixir, 1 / 12 CPUs (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Binary codec | 465,024 | 116,160 | 0.450 / 0.628 | 0.427 / 0.543 | 252.251 / 244.693 |
| Grapheme clip | 452,544 | 106,304 | 0.451 / 0.495 | 0.416 / 0.467 | 262.576 / 258.479 |
| Event index | 461,536 | 107,232 | 0.464 / 0.627 | 0.434 / 0.505 | 252.410 / 240.980 |

Hyperfine 1.20.0 measured 15 runs after three warmups for each command, with Linux CPU affinity and the corresponding number of Elixir schedulers. The Rust nightly 2026-11-15 builds use size optimization, full LTO, rust-lld, and symbol stripping. The small profile uses a rebuilt standard library and immediate aborts on Rust panics. For the codec, the `.text` section was 356,790 bytes in release and 84,159 bytes in small. The launch measurements include only a few operations per sample. Sustained processing measurements for individual workloads are listed with their fixtures.

## M8 actor runtime

`exn run examples/binary-codec.ex --entry ExNativeBinaryCodec.main/0 --actor --release` runs the entry on a Tokio 1.48 runtime. An entry using the existing synchronous language subset completes with its ordinary output and exit status. The actor package includes Tokio and its runtime features in the build, and the native package keeps its separate dependency graph. The public CLI check covers argument forwarding, source errors, and normal root return.

`self/0`, `is_pid/1`, PID equality, `spawn/1` with resolved zero-arity functions, `spawn/3` with a literal module, function, and argument list, and `send/2` to a local PID work in actor builds. Each PID identifies its runtime and process. The actor runtime owns weak references to the mailboxes, and sends return their original value. Source fixtures pass PIDs and shared binaries as typed terms. The tests exercise a parent and child exchanging messages through the runtime and check that normal root exit and failure release suspended children.

Each inbox has one receiver. Closing an inbox releases its queued messages. Receives leave unmatched messages in order. A zero timeout scans the queue present at entry. A finite deadline applies to the enqueue time, and incoming nonmatches leave that deadline intact. Virtual-time cases exercise both sides of the deadline after suspension and confirm that an infinite receive resumes from its scan cursor. [Mailbox tests](../tests/m8/mailbox.rs)

Selective receive visits messages in arrival order and tests clauses in source order. After a match, the generated code removes the message and evaluates the selected body with its typed bindings. The compiler derives the message layout from the reachable local sends, including sends found after an earlier function was analyzed. A receive whose result is needed to infer every send site can still fail to lower. The compiler evaluates the timeout expression once and supports zero, finite millisecond, and infinite waits. A queued match can succeed before an invalid timeout reports `:timeout_value`. The tests cover this edge, retained messages, guards, pins, and a parent-child request and reply. [Actor differential tests](../tests/m8/check.py)

Suspending functions propagate through calls, protected regions, resource callbacks, and custom collectors. The timeout fixture verifies ten million self or mutual tail transfers with zero timeouts. The mailbox transfer fixture sends an owned list of binaries between the root and a worker. Both builds check a checksum and an `after` cleanup marker over ten million request and reply cycles with a 256 KiB stack and a 64 MiB address-space limit. A counting allocator observes allocations across Tokio threads. The gate compares peak live bytes and bytes remaining after shutdown against the zero-transfer run in each build profile. [Transfer check](../tests/m8/transfers.py)

Run the actor lifecycle example with `exn run examples/actor-lifecycle.ex --entry ExNativeActorLifecycle.main/0 --actor --release`. The root waits for the worker to become ready, sends a request, prints its reply, and waits for the worker to acknowledge shutdown. [Actor lifecycle example](../examples/actor-lifecycle.ex)

`make_ref/0` allocates a unique local reference. References work in equality checks, message fields, pins, and `is_reference/1`. `Process.alive?/1` looks up the identity in the local process table. The tests cover a live worker and a stale PID from a previous runtime. [Reference fixture](../tests/m9/references.ex)

`Process.register/2`, `Process.whereis/1`, and `Process.unregister/1` manage local process names. The actor table resolves a named send to a PID before posting. A process releases its name when it exits. The tests compare replies and errors with Elixir, including reserved and duplicate names, and exercise simultaneous claims for one name. [Registry fixture](../tests/m9/registry.ex)

`Process.monitor/1` and `:erlang.monitor(:process, pid)` watch local PIDs and deliver typed `{:DOWN, ref, :process, pid, reason}` messages. `Process.demonitor/1,2` accepts literal option lists with `:info` and `:flush`. The source fixture compares the removal of the first matching five-element tuple and the preservation of unrelated messages with Elixir. [Monitor fixture](../tests/m9/monitors.ex)

`spawn_monitor/1` and `spawn_monitor/3` install monitoring before the child can run. They return the child PID and reference together. The tests include an immediately returning callback and a monitored module function with a typed exit argument. [Monitor fixture](../tests/m9/monitors.ex)

`spawn_link/1,3` installs a bidirectional link before the child can run. Repeated `Process.link/1` calls keep one link, and either process can remove it with `Process.unlink/1`. `Process.flag(:trap_exit, boolean)` returns the process's previous setting. `Process.exit/2` sends a typed reason to a local PID. Trapped signals arrive as typed `{:EXIT, pid, reason}` messages and use ordinary selective receive. Only the atoms `:normal` and `:kill` receive their special treatment. The compiler derives the layouts of delivered exit reasons from reachable `exit/1` and `Process.exit/2` calls. [Signal fixture](../tests/m9/signals.ex) · [Typed reason fixture](../tests/m9/reasons.ex)

An explicit `RuntimeError` or `ArgumentError` in a spawned function delivers the exception struct and its source trace. An uncaught throw with a sendable payload delivers `{{:nocatch, payload}, frames}`. The trace retains up to eight frames, matching the default Elixir limit, and coalesces consecutive occurrences of the same call site. Tail positions leave the caller out. The fixture compares monitor and trapped link notifications with Elixir, including the module, function, arity, file, line, and exception metadata. It also checks sibling progress plus rescue, catch, and cleanup in the parent. [Actor failure fixture](../tests/m9/failures.ex)

| Event | Receiver traps exits | Receiver does not trap exits |
| --- | --- | --- |
| Death of an actively linked process with reason `:normal` | Queues `:normal` | Continues |
| Death of an actively linked process with any other reason | Queues the original reason, including `:kill` | Terminates with the original reason |
| Explicit `Process.exit(pid, :normal)` from another process | Queues `:normal` | Continues |
| Explicit `Process.exit(self(), :normal)` | Queues `:normal` | Terminates with `:normal` |
| Explicit `Process.exit(pid, :kill)` | Terminates with `:killed` | Terminates with `:killed` |
| Explicit exit with another reason | Queues the original reason | Terminates with the original reason |
| Attempt to link an absent PID | Queues `:noproc` | Raises an `ErlangError` with reason `:noproc` |
| Unlink wins the registry race against peer exit | Continues without a signal from that link | Continues without a signal from that link |

The registry lock orders link changes, process exit, and signal posting. If peer exit wins the race and converts the signal to a message, unlinking leaves that message queued. A fatal signal wakes a suspended actor and takes effect at the next poll of its task. A task that keeps running without yielding can defer termination. A monitor receives one terminal notification after the process releases its name. Uncaught source exceptions and throws currently report `:error`. [Erlang process reference](https://www.erlang.org/doc/system/ref_man_processes.html#receiving-exit-signals) · [Elixir process tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/process_test.exs#L122-L147)

An unwinding Rust panic in an actor stops that actor with reason `:exnative_panic`. The runtime logs its PID and conceals the panic payload. The host test triggers a real panic after suspension, observes one terminal monitor message, and exchanges messages with an unaffected sibling. Actor builds retain panic unwinding. Aborts and native memory faults can still stop the executable. [Panic isolation test](../tests/m8/mailbox.rs)

## Supervisor trees

`Supervisor.start_link/2` supports literal child specification maps with atom IDs and reached public start functions. Start arguments are evaluated once in the caller and reused to create each fresh child. The adapter accepts `:one_for_one`, `:one_for_all`, and `:rest_for_one`, with literal `:max_restarts` and `:max_seconds` options. A child can use `:permanent`, `:transient`, or `:temporary` restart policy and a shutdown timeout, `:infinity`, or `:brutal_kill`. Duplicate IDs are diagnosed before startup. A start function that returns `{:error, reason}` triggers reverse-order rollback during startup. [Supervision fixture](../tests/m10/strategies.ex)

The runtime counts each restart attempt before starting the affected group. It discards attempts strictly older than the window in monotonic seconds. A shutdown deadline escalates to `:kill` through the cooperative actor runtime. The tests compare nested escalation, startup rollback, restart order, both shutdown mechanisms, and a service that handles requests before and after a monitored failure. Native processes that never yield may delay cancellation. [OTP supervisor implementation](https://github.com/erlang/otp/blob/OTP-28.5.0.8/lib/stdlib/src/supervisor.erl)

## BEAM interoperability

A BEAM supervisor can run a native executable built with `ExNative.ETF.serve_int64/1`. The worker reads requests of the form `{:request, integer, opaque}` and replies with `{:reply, integer, opaque}`. Both integers fit in a signed 64-bit value. The handler receives the request integer and returns the result. The worker passes through the encoded opaque value byte for byte. Standard input and output carry uncompressed standalone ETF with a four-byte big-endian length and a 16 MiB frame limit. [Erlang External Term Format](https://www.erlang.org/docs/28/apps/erts/erl_ext_dist.html)

The BEAM test uses a supervised port, verifies multiple requests, and forces a worker restart with an out-of-range integer. The originating BEAM decodes the returned PID and functions from nested fields, invokes the functions, and sends to the PID. The test also verifies exact encoded bytes and checks malformed frames and output range errors. [BEAM peer](../tests/etf/peer.exs)

Build the example with `exn build examples/etf-worker.ex --entry ExNativeEtfWorker.main/0 --native --release --out ./etf-worker`. Run the peer with `nix develop --command elixir tests/etf/peer.exs "$PWD/etf-worker"`. [Worker example](../examples/etf-worker.ex)

`ExNative.ETF.serve_binary/1` uses the same framing for `{:request, binary, opaque}` and `{:reply, binary, opaque}`. The handler receives arbitrary bytes and returns a binary. The BEAM test exchanges empty binaries and all 256 byte values, then calls an opaque closure returned with the reply. The wire tests check exact preservation of opaque bytes, byte-aligned bit-binary input, and rejection of nonbinary payloads. [Binary worker example](../examples/etf-binary-worker.ex)

`ExNative.ETF.serve_integer/1` passes arbitrary-precision integers to and from the handler within the frame limit. The tests cross both signed 64-bit limits and the 255-byte boundary between ETF's two bignum encodings. They compare exact wire bytes, preserve an opaque PID, reference, and function, and execute the returned function on BEAM. [Integer worker example](../examples/etf-integer-worker.ex)

`ExNative.ETF.serve_atom/2` takes a literal list of accepted atoms and a handler that returns an atom. The worker accepts ETF's UTF-8 and legacy Latin-1 atom encodings and sends UTF-8 replies. Inbound names resolve to the compile-time atom list. The wire tests exercise empty and non-ASCII names, malformed UTF-8, and undeclared atoms. The BEAM test invokes an opaque closure received alongside a transformed atom. [Atom worker example](../examples/etf-atom-worker.ex)

`ExNative.ETF.serve_term/2` takes a literal request schema and a handler. Schemas can use `:int64`, `:integer`, `:binary`, `{:atom, names}`, `{:tuple, fields}`, `{:list, element}`, and `{:map, key, value}`. Map keys require an exact native key layout. The handler can return a separately inferred layout composed of integers, binaries, atoms, tuples, proper lists, and maps. Independently encoded test frames cover malformed arities, improper lists, and duplicate map keys. The BEAM peer sends nested values with a bignum, a compact byte list, binary map keys, and a closure passed through in the opaque field. [Structured worker example](../examples/etf-term-worker.ex)

## C interoperability

`ExNative.FFI.call/2` imports a literal C function prototype and emits a direct call to a linked symbol. It supports signed and unsigned 32-bit and 64-bit integers, C `float` and `double`, and `void` returns. The compiler checks Elixir argument types and C integer ranges. A `void` result becomes `nil`. Each reachable symbol has one prototype, which must match the linked C definition. [Scalar fixture](../tests/ffi/scalars.ex)

Run `exn run examples/ffi-abs.ex --entry ExNativeCAbs.main/0 --native --release` to call musl's `abs`. Pass `--link-static FILE` to `exn build` or `exn run` to link an additional static archive. Nix stages the archive as a build input. The tests compare the executable with a separately compiled musl program and check argument overflow, conflicting prototypes, and omission of unreachable symbols. [C example](../examples/ffi-abs.ex) · [Musl fixture](../tests/ffi/scalars.c)

A `const uint8_t *` followed by `size_t` takes one Elixir binary in the argument list. The compiler supplies the pointer and the binary's byte length for that call. C code may read those bytes during the call. It must release all references to the buffer before returning. The musl fixture checks embedded NUL, empty input, all byte values, and a slice beginning at an unaligned bit position. [Borrowed-buffer fixture](../tests/ffi/scalars.ex)

A literal prototype can include a named C struct definition before the function declaration. A by-value struct takes an Elixir tuple in declaration order. Fixed arrays of 1 through 256 scalar elements are tuple fields. Struct results use the same layout. The compiler rejects conflicting definitions and checks scalar widths inside the tuple before calling C. The independent musl program exercises a mixed integer and floating-point register return and a larger struct containing an array, padding, and a 64-bit integer.

A standalone C array parameter such as `const int32_t values[static 4]` accepts a four-element Elixir tuple. The compiler validates and converts each element, then borrows the array pointer for the duration of the call. The callee may read the temporary array during the call and must release its references before returning.

`ExNative.FFI.with_handle/4` takes an acquisition prototype, an argument list, a release prototype, and a unary Elixir callback. The native target accepts an acquisition returning `struct Tag *` and a release function returning `void` with the same pointer type. A successful acquisition releases the resource on ordinary return, an Elixir raise, a throw, or an exit. A null result raises `RuntimeError` before the callback runs. The callback can borrow the handle in declared C calls. The compiler rejects a handle that escapes in the callback result, a throw or exit payload, or a direct call to the declared release function. The C implementation must honor the declared lifetime. [Struct, array, and handle fixtures](../tests/ffi/scalars.ex) [LuaJIT FFI API](https://luajit.org/ext_ffi_api.html) · [Foreign-call policy](ExNative-SPEC.md#88-standard-library-and-foreign-call-policy)

## Outside the version-1 subset

The [specification](ExNative-SPEC.md#24-explicit-non-goals-for-version-1) excludes complete Elixir, Erlang, Mix, and OTP compatibility, BEAM execution, distributed Erlang, remote PIDs, code loading and upgrades, transparent NIFs, ports, ETS, process dictionaries, arbitrary Erlang modules or runtime evaluation, universal terms or package translation, automatic preemption, private heaps, alternate backends, and a stable cross-platform C ABI. Reached exclusions will need explicit diagnostics as the relevant compiler surfaces arrive.

Literal C prototypes may declare one synchronous callback in `ExNative.FFI.call/2`. The pointer takes `void *` as its first argument, followed by scalar arguments. A second `void *` parameter immediately after the pointer receives the context from ExNative. The Elixir argument list supplies one closure or capture for this pair, and the C function passes the original context on each call.

Callbacks run on the thread that made the outer C call. The C function finishes every invocation before returning. A call from a different thread or a reentrant invocation of the same context receives a zero value and produces an `ArgumentError` at the outer boundary. An Elixir raise, throw, exit, or failed return conversion is saved until the C function returns. Calls after a saved failure skip the Elixir body. A void callback ignores its Elixir return value.

The independent musl fixture compares multiple invocations with captured values, a context-only void callback, and mixed float and double arguments. It also checks exception and throw propagation, overflow, a joined worker thread, and reentry through a second C function. [Callback fixture](../tests/ffi/callbacks.ex)

`ExNative.FFI.call_shared/3` takes a binary library path, a literal C declaration, and an argument list. Use `exn build --dynamic` or `exn run --dynamic` to select the glibc loader on linux-amd64. The release and debug profiles support this flag. The executable uses the pinned Nix glibc loader. Each loaded library stays live for the process lifetime, with symbol addresses cached per thread.

The shared-library tests resolve the same symbol in two different files, retain state across calls, and pass a C struct by value. The loader also supports scoped callbacks on the native target. The tests check the diagnostic for a missing file, missing symbol, embedded NUL in a path, and the missing `--dynamic` option. The public CLI check passes two paths with spaces through `--`. [Shared library fixture](../tests/ffi/shared.ex)
