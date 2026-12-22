# ExNative's own standard library

Decision 0010 replaces library capture with ExNative's own standard
library, written in Elixir and compiled by the same pipeline as user code.
This note proposes how; it is approved by the owner with the decisions below.

## Public names in the independent compiler

The standard library lives under `frontend/stdlib/`. Each file declares
its public module directly. For example, `map.ex` defines `Map` and
`erlang/lists.ex` defines `:lists`. Both are ExNative implementations
written in Elixir. The Rust expander checks the declaration against the
file name. The compile-time evaluator and the backend receive the same
definitions. Neither walks the resulting terms to translate module names.

This distinction matters for literal atoms. A library function can return
`__MODULE__` alongside `:"Elixir.ExNative.Std.PlainData"`. Only the first
value names the declaring module. The Rust test calls that function
through a second library module and checks both atom values. A separate
test covers `%MapSet{}` within the library's own `MapSet` definition.
The library can use its known struct layout during startup. User modules
still need their own struct declaration.

## Isolation for tests and the optional Mix compiler

Compiling our `Map` or `:lists` directly in a VM could replace a module
the VM uses. The compatibility loader assigns a private name to the
declaration before compiling it. It preserves the distinction between an
alias and an atom so the locations in Elixir's debug information match
the public source. The loader restores only the temporary identity when
exporting the module. The comparison records a fresh expansion of each
module and checks the complete payload against Rust. Tests that load
our implementations alongside the originals use private copies, including
the deliberate mutations that verify the tests can detect wrong results.

The independent compiler embeds the public source directly. This change
covers the standard library. Adapter helpers under `frontend/native_helpers`
still use their separate name table.

## Precedence and retirement

The frontend resolves a module to our implementation first, then to
adapters, and only then to library capture, which is the starting point
of the original-code measure. Once our module covers a captured module's
reachable functions, capture of that module is disabled for good, so a
function we have not written yet fails with a clear diagnostic instead of
silently falling back to original code. Rust fast paths stay as adapters
that take precedence over our Elixir source where measurements justify
them.

## Verification

Each module is verified four ways before its capture is disabled:

1. Elixir's own test suite for the module, extracted as `tests/upstream`
   already extracts several, compiled natively against our module.
2. Differential runs against pinned BEAM on the existing corpus and on
   generated inputs, as the Erlang translation oracle does for translated
   modules.
3. The original-code measure for the module reaching zero.
4. The native coverage check (`stdlibNativeCoverage`,
   `tests/stdlib/native/coverage.exs`): every public function builds
   natively in a program that `stdlibNative` or `upstream` compares with
   BEAM, or `tests/stdlib/native/pending.exs` gives the compiler's reason
   it does not yet. The differential runs our source on BEAM, so it cannot
   show that a function compiles natively; `lists:keymember/3` passed every
   BEAM call and still failed a native build when the list held no tuples.
   The check reads the reachability report of each program's own compile,
   counts calls that Elixir's compiler inlines or rewrites into a counted
   function (`Map.keys/1` into `maps:keys/1`, `Process.monitor/1` into
   `erlang:monitor/2`), and fails when a function is neither counted nor
   pending, when a pending function is counted, and when a pending name is
   not exported. On 2026-11-28, 221 of the 270 functions counted; the 49
   pending are most of Process and timer, four Config internals,
   `lists:keymap/3`, and `Map.from_struct/1`. Writing it found a compiler
   bug: native analysis accepted `Process.whereis/1` through our Process's
   definition, and the emitted Rust named the actor runtime.

   On 2026-12-17, `stdlibNativeCoverage` counted all 529 public functions
   with zero pending. Each count requires at least one supported use. It
   says nothing about other combinations of inputs. The collection check
   also verified 244 arities across 40 native reports with zero original
   code. The pending probe now returns an empty JSON object.

   Removing the Keyword, process information or Logger lifecycle report
   must identify the missing `Keyword.size/1`, `Process.info/1` or
   `Logger.App.stop/0` respectively. Removing the timer report must expose
   missing `Stream.timer/1` coverage. Adding a covered function to the
   pending list must produce a stale-entry error. Adding a nonexistent
   Map export must produce an unknown-entry error. Each control requires
   exit status 1 and its diagnostic.

   Run `nix run .#stdlib-pending-probe` to obtain a JSON report for both
   targets on a representative call for every pending label. It includes the
   current reason and a candidate reason when both targets reject the call.
   Review the candidate before updating `pending.exs`. A probe can fail in a
   dependency or succeed at emitting Rust without a native BEAM comparison.
   Coverage changes require the differential check for that function.

## Order

The collection milestone set on 2026-12-01 covers `Stream`, `Map`, `List`,
`Enum`, and the `Enumerable` protocol. Derive the required public function
arities from pinned Elixir, including default-argument arities. Verify all
four `Enumerable` callbacks on the applicable built-in and custom
implementations. Pin independent comparisons for relevant edge cases and
confirm that none of these paths compile original library code. The native
standard-library coverage check now also derives and reports the pinned
collection inventory, including modules without an ExNative implementation.
The milestone gate reads the reports from the selected collection
programs once their differential checks pass. It checks the complete
inventory and rejects original code or missing provenance evidence.

Pinned Elixir 1.20.5 documents 40 public `Map` arities, 44 `List` arities,
108 `Enum` arities, and 48 `Stream` arities once defaults are expanded.
`Enumerable` declares `count/1`, `member?/2`, `reduce/3`, and `slice/1`.
Both native coverage configurations report this 244-entry inventory.

The 40 verified Map functions establish coverage for a supported call to
each function. `List` is Elixir's module, distinct from OTP's `:lists`.
`Enumerable` is the protocol exercised by `Enum`'s public consumers.

ExNative's own Enumerable implements all four protocol callbacks on typed
lists, ranges, plain maps, functions, and user-defined implementations.
Dispatch between a known custom struct and a plain map can occur at
runtime. The native checks exercise continuation resumption and exhaustion,
empty slicing, large stepped ranges, strict membership, and the order of
reducer calls. The reachability report for this fixture must contain zero
original whole definitions.

The r465 `./test` passed all 74 Nix checks and five host checks. The Nix
lane took 19m29s. Both native configurations match 1,123 BEAM output
lines, including 56 from the Enumerable fixture. Both report 262 of
319 own standard-library exports covered natively, including all four
Enumerable callbacks. The source differential also compares 4,700
Enumerable calls against pinned BEAM. The mixed list/range comprehension
continues to use the native projection and delegate fallback.

At r465, the compiler required proof that a typed dictionary lacked an atom
`:__struct__` tag before it dispatched to ordinary map enumeration. A map
with an unresolved tag was diagnosed instead of traversed as an ordinary
map. Full tagged-map and protocol-error behavior, native Stream sources,
and other built-in implementations were outside that check. Its
whole-definition evidence did not yet measure macro-injected expressions.

The r461 standard-library and upstream reports match 40 Map arities,
12 List arities, one Enum arity, and zero Enumerable or Stream arities.
These counts use the existing native coverage check and its compiler
rewrite rules. Build the milestone gate around direct native
comparisons and their provenance reports.

At r467 both native configurations report 40 of 40 Map arities, 36 of
44 List arities, 22 of 108 Enum arities, four of four Enumerable
callbacks, and zero of 48 Stream arities in these standard-library and
upstream reports. The 28-line Enum fixture uses 22 native adapters and
asserts zero original whole definitions in its reachable code. In both
configurations, the native standard-library differential matches 1,174
output lines. The full suite passed all 74 Nix checks and five host
checks in 10m22s.

The independent List source exports all 44 documented arities and the
pin's undocumented `zip/1`. The source differential compares 2,807 calls
with pinned BEAM. The native fixture matches 359 output lines and covers
36 documented arities, including stable sorting with an arity-two
function or a literal module. The `{:asc, module}` and `{:desc, module}`
sorter forms still need native comparisons. Both native configurations
pass the 1,067-line standard-library differential.

The 64,000-entry keyed sort initially overflowed a normal 8 MiB
process stack. The OTP merge sort now uses the tail-recursive merge
already used by `:lists.merge/3`. The List module sorter and OTP unique
sorts also build their output prefixes with tail calls. The native
fixtures check stable default, function, and module sorting at that
size and exercise large unique sorts against pinned BEAM.

Native List conversions include `to_integer/1,2`, `to_float/1` and
`to_tuple/1` for lists the compiler proves have a fixed length. The
conversion fixture checks runtime digits, radices, invalid text, float
bits including signed zero, and tuple operand effects and order.
Conversion to a tuple whose length is known only at runtime needs a
native representation for that tuple.

At r469 both configurations report 40 of 44 documented List arities
and 106 of 244 required collection arities overall. Each native
standard-library comparison matches 1,246 output lines from pinned
BEAM. The full `./test` passed 74 Nix checks and five host checks in
21m33s.

Native `to_atom/1` and `to_existing_atom/1` share a process-wide
intern table. The compiler seeds it with atoms from captured names
and literals, including literals in unreached definitions. The
comparisons cover UTF-8 names, embedded zero bytes, invalid character
lists, the 255-character limit, and two actors interning the same
name. The static-name comparison runs independently compiled BEAM
code in a fresh VM.

The independent native `List.myers_difference/2` matches BEAM on
16,129 pairs of binary-symbol lists through length six. Separate
cases cover mixed numeric equality, long equal lists, and large
inputs with no matches. At r476, the independent nested
`myers_difference/3` compares 23 native output lines, including
nested scripts, strict numeric equality, callback traces and
exceptions. The Rust edit search separately matches 4,800 pinned
scripts and callback traces. On 2026-12-16 the independent compiler built
`List.zip/1` with a known number of lists and tuples. A tuple-producing
function ran once. The output matched pinned Elixir for mixed elements,
unequal lengths, no inputs and an empty tuple. Runtime-selected row
widths still require a variable-arity tuple representation.

The standalone `Enum.sum/1` fixtures link integer arithmetic for
bounded sums and select arbitrary-precision arithmetic when the sum
can exceed the signed 64-bit range. The bounded fixture retains a
dependency-free reachability report. The two wide results match BEAM.

At r471 both native configurations report 43 of 44 documented List
arities and 114 of 244 required collection arities. Each configuration
matches 1,460 standard-library BEAM output lines and the separate
16,129-pair Myers comparison. The full `./test` passed all 74 Nix
checks and five host checks in 10m49s.

For `Stream`, compare lazy callback order, short-circuiting, suspension and
resumption, finite prefixes of infinite sources, and exactly-once resource
cleanup on completion, early halt, and failure. Use observable effects
compared with BEAM to verify when evaluation and cleanup happen.

The native Stream foundation implements `iterate/2`, `unfold/2`,
`resource/3`, `map/2`, and `filter/2`. A mapped or filtered stream
reduces through the independent Enumerable implementation, and
`Enum.take/2` consumes its finite prefix. The native and actor
fixtures check deferred callbacks, initial halt and suspension,
resumption within a resource batch, natural termination, early halt,
and cleanup after an exception, throw, or exit. The two fixtures
match 149 and eight BEAM output lines respectively and have empty
whole-definition provenance reports.

The snippet check preserves the original `StreamingPi` source from
`elixir_snippets/streaming_pi.exs` and compares its logged
arbitrary-precision state and outputs against BEAM for zero, six, and
52 digits. It checks the digits against a fixed sequence. The added
`StreamingPiResourceReduction` entry consumes the same resource through
the independent Enumerable protocol. Both paths pass the snippet check.
[`StreamingPi`](../../tests/snippets/streaming-pi.ex)

At r470 both native configurations report 111 of 244 required collection
arities and match 1,403 standard-library BEAM output lines. The full
`./test` passed all 74 Nix checks and five host checks in 21m51s.

The next Enum batch implements truth tests, counting and bounded
counting, membership, search, product and mapped arithmetic, filtering,
and `reduce_while/3` through the independent Enumerable callbacks. List
counting retains its typed fast path. The native differential checks 141
BEAM output lines, including mapper and resource cleanup effects.

Stream adds `drop/2`, `drop_while/2`, `reject/2`, `take/2`, `take_while/2`,
and both `with_index` arities. Negative `take/2` returns an enumerable
function, and nonnegative `take/2` returns a stream struct. The comparison
covers both signs of a runtime count, delayed start, early halt, negative
tail lookahead, suspension, resumption, and the three inspection callbacks
of Enumerable. Each sign matches 154 BEAM output lines. Both the Enum and
Stream reports have empty whole-definition provenance.

At r472 both native configurations report 141 of 244 arities, including
42 of 108 Enum and 12 of 48 Stream arities. They each match 1,909
standard-library BEAM output lines. The Mix entry point comparison
also passes. The full `./test` passed all 74 Nix checks and five host
checks in 24m36s.

The r473 comparisons add 18 Enum arities for finite operations and 13
Stream arities for sources, effects, neighboring duplicates, scan, and
periodic drop, take, and map. The Stream checks cover strict duplicate
comparison, deferred generator effects, index promotion beyond signed
64-bit integers, and resumption and cleanup through stateful stages.
The three native fixtures match 342 BEAM lines, with empty
whole-definition provenance reports. Both native configurations reach
172 of 244 required arities and match 2,251 output lines. The full
`./test` passed all 74 Nix checks and five host checks in 27m20s.

The r474 native comparisons add eight Enum arities for frequencies,
grouping, distinct keys, and sorting, and seven Stream arities for
stateful transforms and concatenation. MapSet supplies all four native
Enumerable callbacks. The List fixture verifies both directions of a
literal module sorter, and the ordinary Map fixture verifies that
`Map.from_struct/1` on a literal module uses the native default.
Both configurations reach 187 of 244 documented arities and match
2,486 output lines. The final full `./test` passed all 74 Nix checks
and five host checks in 10m19s after the capture and timer fixes.
`Enum.sort/2` and `Enum.sort_by/3` still need module comparators.

The r475 native checks add seven Enum indexing and slice arities,
five Enum chunking arities, `Enum.reduce/2`, and `Enum.flat_map_reduce/3`.
The Stream checks add five chunking and two distinct-value arities.
The indexing fixtures verify clamping for large negative slice starts,
strict negative fetch bounds, lazy positive reads, and resource cleanup.
The chunking fixtures cover overlap, gaps, finalization, early halt, and
suspension. Both configurations reach 208 of 244 documented arities and
match 2,726 output lines. Full `./test` passed all 74 Nix checks and all
five host checks in 22m18s.

For `Enum.fetch!/2` on an enumerable function, the native diagnostic
describes an opaque function by its arity. The comparison checks the
exception's index, enumerable field, and shared message prefix. For a
list subject it compares the complete message with pinned BEAM.

Use these workloads for the collection milestone. Retain the existing
inputs for existing benchmark cases. Record fixed inputs and expected
outputs for new cases before tuning.

| Library | Workload |
| --- | --- |
| `Map` | Existing `put_in` and `update_in` benchmark on a four-level map, plus the large-map read/write case. |
| `List` | Stable tuple-key sort with repeated keys, verifying that equal-key entries keep their original order. |
| `Enum` | Existing list pipeline with map, filter, reduce, and reverse. |
| `Enumerable` | Direct count, membership, slice, and reduction on an integer range and a custom enumerable. Verify the callback results and consumed elements. |
| `Stream` | A fixed prefix of the original π algorithm and a lazy map/filter/take pipeline that stops early. Preserve the original π fixture's logged state comparisons in the correctness suite. |

The new cases have fixed inputs and checksums from the pinned BEAM
reference programs. The inputs for the existing Map and Enum cases
remain in `benchmarks/run.exs`.

| Case | Inputs | Warmup checksum | Measured checksum |
| --- | --- | ---: | ---: |
| Stable tuple-key sort | `{rem(73 * i + 11, 257), i}` for `i` from 1 to 64,000. Sort by the first field once for warmup and four times for measurement. | 869932887 | 479731527 |
| Enumerable callbacks | For each of 500 warmup and 20,000 measured rounds, run the four callbacks on `i..(i + 63)//3` and a custom enumerable wrapping that range. Check present and absent values, a three-element slice, and the reduction. | 474806726 | 940856984 |
| Lazy early halt | Iterate from 1, map with `3 * x + 1`, filter multiples of five, and take 1,024 or 65,536 outputs. | 299893593 | 800575032 |
| StreamingPi | Consume 512 or 4,096 digits through the original resource and arithmetic, with logging disabled for the timed workload. | 363230711 | 795074074 |

The order-sensitive checksum folds values with
`rem(acc * 33 + value, 1_000_000_007)`. The sort folds `257 * key + i`
and sums its per-sort checksums modulo the same constant. The reference
sort also checks the entire ordering by grouping the unsorted input by
key and concatenating the groups in key order. The seven-workload runner
includes the lazy early-halt pipeline and the original π algorithm.

Compare verified native and pinned BEAM runs with the same inputs and CPU
affinity, interleave the launches, and retain raw samples. The goal calls
for faster warmed execution on these workloads. Measure startup separately.

### r463 baseline

The `--fast` comparison used one matched CPU with pinned Elixir 1.20.5
and OTP 28.5.0.8. Nine interleaved launches per runtime matched the
warmup and measured checksums. Times are medians in milliseconds.

| Workload | Warmed ExNative | Warmed precompiled BEAM | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| List pipeline | 33.56 | 61.75 | 13.26 | 247.86 |
| `put_in` and `update_in` | 80.34 | 40.07 | 36.44 | 255.63 |
| Large maps | 57.79 | 117.22 | 44.71 | 251.71 |
| Stable tuple-key sort | 182.37 | 23.90 | 17.10 | 251.13 |

The stable sort runs once for warmup and four times for measurement.
The ExNative samples range from 178.90 to 186.21 ms. Precompiled BEAM
ranges from 23.64 to 24.36 ms. Raw samples and the runner that extends
the existing benchmark driver are in
`docs/local/20261201-collection-milestone/`.

### r465 baseline and optimization experiments

The `--fast` comparison used CPU 32 with pinned Elixir 1.20.5 and OTP
28.5.0.8. Nine interleaved launches per runtime matched the expected
warmup and measured checksums. Times are medians in milliseconds.

| Workload | Warmed ExNative | Warmed precompiled BEAM | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| List pipeline | 33.12 | 61.58 | 10.15 | 246.67 |
| Stable tuple-key sort | 178.11 | 21.42 | 8.87 | 244.52 |
| Enumerable callbacks | 28.16 | 135.99 | 6.93 | 244.58 |
| `put_in` and `update_in` | 79.70 | 39.63 | 6.50 | 244.54 |
| Large maps | 56.75 | 115.53 | 8.90 | 245.61 |

The isolated stable sort prototype used Rust's stable slice sort on
typed tuples whose first keys are integers. The prototype reached
8.20 ms warmed against 21.19 ms for BEAM in its own comparison. Its
first output was 2.08 ms against 243.51 ms. Big integers, equal-key
order, other key types, other key positions, and empty input have
separate native comparisons.

The same optimized sort path landed in r466. Both native configurations
matched 1,146 output lines with the pinned reference. The full `./test`
passed all 74 Nix checks and five host checks in 20m18s. Other key
positions and layouts use the existing source sort.

The labeled r466 compiler repeated the pinned comparison with nine
interleaved launches on CPU 32. The committed fast path took 8.47 ms
warmed against 21.10 ms on precompiled BEAM, a 2.49× speedup. First
output took 2.13 ms against 245.15 ms.

The isolated `Map.update!/3` prototype looked up the value and wrote it
back through one copy-on-write map slot. Warmed deep updates took
53.21 ms against 39.64 ms on BEAM. First output was 8.75 ms against
247.05 ms. Its native fixture matches the reference for captured aliases,
missing keys, callback order, and raised errors. r468 ships this path
and passes the full suite in 10m15s.

A second map prototype moved small-map child values out of their slots
before applying the callback. It matched the reference behavior and took
74.34 ms warmed against 40.27 ms on precompiled BEAM. The single-slot
prototype remains the faster candidate for deep updates.

The borrow-chain prototype clones only the read leaf or the term on
the exception path. Nine checksum-verified interleaved samples per
runtime on CPU 32 measured the following medians in milliseconds.

| Workload | Warmed r468 | Warmed borrow prototype | Warmed precompiled BEAM | First output r468 | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| Deep `put_in` and `update_in` | 53.70 | 55.59 | 40.11 | 6.62 | 248.17 |
| Large maps | 57.58 | 57.26 | 117.77 | 20.82 | 249.92 |

The borrowed path was 1.89 ms slower than r468 on deep updates. The
single-slot production path remains in place. Raw samples are in
`map-borrow-v1-r468-interleaved.json` in the raw evidence directory.

The v6 Stream prototype ran the public iterate, map, filter and take
pipeline and the original π recurrence with state logging disabled.
Each comparison matched the fixed checksums in all nine launches per
runtime on CPU 32. Times are medians in milliseconds.

| Workload | Warmed ExNative prototype | Warmed precompiled BEAM | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| Lazy early halt | 9.54 | 18.13 | 2.04 | 242.52 |
| StreamingPi | 311.70 | 512.03 | 2.03 | 245.96 |

The labeled r470 build repeated both workloads with the same inputs and
checksums in nine interleaved launches per runtime on CPU 32.

| Workload | Warmed ExNative | Warmed precompiled BEAM | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| Lazy early halt | 18.78 | 18.44 | 2.07 | 249.35 |
| StreamingPi | 319.86 | 523.15 | 8.48 | 252.48 |

The native early-halt samples ranged from 10.91 to 214.06 ms. Aligning
the function order in the prototype and r470 generated Rust leaves
changes to helper names and source-frame metadata. A same-run comparison
with nine samples per runtime on CPU 32 measured 15.88 ms warmed for
r470, 15.46 ms for the prototype, and 19.52 ms for precompiled BEAM.
The earlier gap between the native binaries did not recur. A 142.02 ms
prototype sample shows that individual runs still vary. First output
medians in this comparison were 13.95 ms for r470 and 283.66 ms for
precompiled BEAM. See `r470-stream-production-performance.json` and
`stream-early-r470-v6-interleaved.json` in the raw evidence directory.

Raw samples, checksums, exact compiler paths, and the runner are recorded
under `docs/local/20261201-collection-milestone/`.

The labeled r473 run covers all seven registered workloads in one
comparison. It interleaves nine checksum-verified launches per runtime
on CPU 32 using Elixir 1.20.5 and OTP 28.5.0.8. Times are medians in
milliseconds. The raw report is `r473-registered-collection-performance.json`
in the same evidence directory.

| Workload | Warmed ExNative | Warmed precompiled BEAM | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| List pipelines | 34.35 | 63.09 | 28.56 | 260.08 |
| Stable tuple-key sort | 8.53 | 21.98 | 2.29 | 254.17 |
| Enumerable callbacks | 29.17 | 137.74 | 2.16 | 250.91 |
| Deep `put_in` and `update_in` | 54.01 | 40.18 | 9.35 | 249.33 |
| Large maps | 57.79 | 117.58 | 12.76 | 250.10 |
| Lazy early halt | 14.81 | 18.22 | 11.42 | 247.64 |
| StreamingPi | 318.14 | 515.72 | 11.42 | 248.06 |

An isolated edit to the generated Rust combines the four levels of
each deep update into one copy-on-write descent. On CPU 32, nine
interleaved checksum-verified launches took 21.82 ms warmed for that
experiment, 56.64 ms for r473, and 40.09 ms for precompiled BEAM.
First output took 4.74, 8.00, and 254.89 ms respectively. The raw
samples and generated sources are in `map-fused-path-overlay` in the
evidence directory.

At r476 the compiler fuses typed nested atom-keyed `Map.update!`
paths into one copy-on-write descent. It keeps the ordinary path
for any unsupported layout, effectful callback constructor or
missing key. The 14-line differential checks aliasing, replacement
types, error order and deferred callback construction. The last
compiler preview measured 35.39 ms warmed, against 58.91 ms for r473
and 41.85 ms for pin-matched precompiled BEAM in nine interleaved
launches on CPU 32. The raw comparison is
`map-path-compiler-overlay/v4-deep-interleaved.json` in the evidence
directory.

r476 also adds the five pairwise zip arities across Enum and Stream.
Their 84-line comparison checks short inputs, lazy callback order,
initial halt, suspension and resumption, and cleanup when the mapper
raises. Both native configurations match 2,847 BEAM output lines and
report 214 of 244 documented collection arities. Full `./test` passed
all 74 Nix checks and five host checks in 10m40s. The first complete
run rejected one resolved Myers entry still listed as pending. The
corrected run verified that only unresolved entries remain.

The labeled r476 build beat precompiled Elixir 1.20.5 and OTP
28.5.0.8 on every registered workload. The run used CPU 32 and nine
interleaved checksum-verified launches per runtime with matched
inputs. Times are medians in milliseconds. The raw samples and
file checksum are in `r476-registered-collection-performance.json`
and its companion files.

| Workload | Warmed ExNative | Warmed precompiled BEAM | Speedup | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| List pipelines | 33.735 | 62.559 | 1.85× | 23.944 | 259.587 |
| Stable tuple-key sort | 8.818 | 21.671 | 2.46× | 18.795 | 258.149 |
| Enumerable callbacks | 29.315 | 135.113 | 4.61× | 23.360 | 253.481 |
| Deep `put_in` and `update_in` | 33.681 | 40.223 | 1.19× | 21.424 | 258.551 |
| Large maps | 57.489 | 118.424 | 2.06× | 14.863 | 260.756 |
| Lazy early halt | 16.761 | 18.867 | 1.13× | 10.849 | 252.730 |
| StreamingPi | 317.802 | 557.057 | 1.75× | 35.369 | 251.539 |

r477 adds 26 documented arities. Enum's extrema compare callback
order, tie handling, module comparators, empty fallbacks, ranges
and resource traversal. Random sampling compares seeded legacy and
modern generators, arbitrary integer bounds, and every slot of
128- and 129-item samples through ordered checksums. The slide
cases check reversed and out-of-bounds ranges, negative indices,
and resource traversal before and after validation.

The grouped zip cases check outer enumeration, lazy rows, early
halt, suspension and mapper failure. The tuple-returning forms
require a source count the compiler can determine. Stream cycling
and timer cases check empty sources, restart, zero-delay ticks and
halting an infinite timer without waiting. Both native configurations
report 240 of 244 documented arities and match 3,146 BEAM output
lines. Full `./test` passed all 74 Nix checks and five host checks
in 24m33s.

r478 completes the documented arity inventory. The `Enum.into`
and `Stream.into` fixtures check lists, seeded maps, binary and
bitstrings, MapSet and a custom Collectable. They compare transformed
values, lazy collector setup, suspension, early halt and cleanup
after failure. The module sorter fixture compares ascending and
descending module order, stable equal-key items and one key callback
per item.

Both native configurations match 3,226 BEAM output lines and cover
Map 40, List 44, Enum 108, Enumerable 4 and Stream 48. The coverage
check depends on the successful differential runs. Dropping the
timer report fails with the missing `Stream.timer/1` diagnostic.
Full `./test` passed all 74 Nix checks and five host checks in
24m39s.

r479's collection provenance gate checks 39 native programs in each
configuration after they agree with pinned BEAM. Each report must
contain zero reached original library or adapted definitions, zero
definitions and expressions injected by stock macros, and zero
functions with unmeasured macro expressions. The gate rejects an
actual stock `Kernel.update_in/2` expansion and the existing adapted
String Myers adapter. Additional controls exercise injected, unknown,
and absent evidence.

Both collection configurations match 3,226 output lines. They include
all 59 pinned Map doctests and eight selected Map tests. Their generated
assertion wrappers call independently implemented operations. The
original `StreamingPi` module is byte-for-byte intact and exercised
through direct and protocol-based consumption and its command-line
entry. Resource tests cover laziness, suspension and continuation,
early halt, and exactly-once cleanup on completion, halt, and failure.

Full `./test` passed all 74 Nix checks and five host checks in 11m28s.
The first run caught the isolated struct-renaming fixture's missing
tracer dependencies. The fixture now copies the frontend's sibling
modules into its isolated directory. The final run used Nix's
evaluation cache disabled for that invocation to prevent its SQLite
write lock from serializing the ARM64 host check behind the Nix graph.

### Completed collection milestone

`r479-35a8d3` covers all 244 documented arities and callbacks for the
supported input layouts. The independent frontend and OTP work continues
in PLAN. Collection extensions still open include runtime-selected List
tuple sorters, runtime-width tuples, and further Enumerable dispatch
cases.

The labeled build beat precompiled Elixir 1.20.5 on OTP 28.5.0.8 on all
seven registered warmed workloads. The run used the `--fast` profile and
CPU 32, with nine interleaved launches per runtime. Each launch checked
both the warmup and measured checksums. An independent acceptance check
verified the saved inputs, checksums, affinity, interleaving and medians
against the registered run. Times below are medians in milliseconds.

| Workload | Warmed ExNative | Warmed precompiled BEAM | Speedup | First output ExNative | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| List pipelines | 33.619 | 62.445 | 1.86× | 8.861 | 252.137 |
| Stable tuple-key sort | 8.684 | 21.570 | 2.48× | 9.431 | 251.295 |
| Enumerable callbacks | 30.738 | 134.828 | 4.39× | 10.428 | 250.173 |
| Deep `put_in` and `update_in` | 34.010 | 40.117 | 1.18× | 7.760 | 250.060 |
| Large maps | 57.663 | 117.089 | 2.03× | 12.738 | 250.879 |
| Lazy early halt | 15.898 | 18.512 | 1.16× | 12.493 | 252.064 |
| StreamingPi | 321.268 | 565.559 | 1.76× | 51.934 | 256.295 |

In `docs/local/20261201-collection-milestone/`, the raw run and its
checksum are `r479-registered-collection-performance.json` and
`r479-registered-collection-performance.sha256`. The acceptance output is
`r479-registered-collection-medians-verified.tsv`. The suite transcript,
source checksum, and exit receipts share the prefix
`collection-provenance-and-isolated-struct-suite`.

The earlier order was based on reach. The original-code measure shows the project
fixtures and the Phoenix probe reaching most. The first measure (r421,
31 programs) reached 89 library functions: Erlang's `lists` (54) and
Elixir's `Keyword` (22) lead, then `Integer` (6), `Config` (3), and
`timer` (2), plus 6 definitions that `Kernel` injected. So `lists` and
`Keyword` come first, then `Enum`, `Map`, `List`, and `String` as the
Phoenix probe's measure shows them. Each module is one or a few commits.

## Decisions (owner, 2026-11-27)

1. The interim `ExNative.Std.` prefix, mapped back to the public names on
   export, is accepted. When ExNative's own frontend replaces Elixir's
   compiler, the modules are renamed to their public names
   (`defmodule Enum`) and the frontend's name mapping is deleted.
2. A captured module is removed as soon as ours covers the corpus's use of
   it, with no flag to bring it back, so a function we have not written is
   a compile error rather than a silent fallback to original code.
3. Malformed input outside a function's documented contract raises where
   Elixir raises, with the same exception module, so `rescue` clauses
   behave as on BEAM. Messages that Elixir documents or its test suite
   checks match exactly. Other crash messages, such as a
   FunctionClauseError naming one of Elixir's private helpers, may name
   ours instead; each such difference is listed in the module's notes.
4. Each replacement covers the module's entire public API, checked
   mechanically against Elixir's exported functions, before the captured
   module is removed.
5. The examples in a module's documentation count as test-suite material
   when Elixir's test file runs them with `doctest`, as `keyword_test.exs`
   does with `doctest Keyword`. They are extracted as tests and never
   compiled into programs.

## How the frontend uses it

`frontend/stdlib.exs` compiles each file once per frontend run and
rewrites the resulting BEAM, so that every atom naming one of our modules
names the public module instead: the atom table, the literal table, and
the debug information, documentation, type-check, attribute and compile
information chunks. The rewritten binary is only read, never loaded. A
Mix project's loader takes our module ahead of the installed one and never
captures a module we provide; a single file gets every module of ours that
it calls, directly or through another of ours.
Reachability keeps only the functions a program uses. Native adapters,
which are ExNative's own Rust, still serve the calls they cover, such as
`Keyword.get/2,3`. Our modules write default
arguments out as separate definitions: otherwise Elixir's compiler generates
the shorter arities, and the measure counts them as injected code.

## Status

### Keyword (all 50 functions)

Both merge functions now use their arguments directly. The compiler
can represent a growing list prefix with several possible tail types.
The native reachability check rejects a return of the copy helper.

For nonempty lists, `merge/2` checks the second list before filtering
the first. `merge/3` checks the first list and then processes the second
in order. Each matching key consumes one occurrence. A malformed suffix
raises after callbacks for earlier matches have run. The fixture records
these calls as well as the exception message on both targets.

- `tests/stdlib/differential.exs`: the API matches Elixir's `Keyword`
  exactly, and 757,760 deterministic calls on BEAM, over generated keyword
  lists with repeated keys, malformed lists, non-atom keys and random
  `validate` specs, return equal values or raise the same exception with
  the same message, apart from the `FunctionClauseError` messages below.
  A control mutation must be detected.
- Elixir's `keyword_test.exs`, extracted by `tests/upstream/extract.exs`
  with `doctest Keyword`, runs natively against our module: 14 of its 16
  tests and 78 of its 86 doctests. The others wait on native features
  (PLAN): `Enum` in single-file programs (7 doctests that call
  `Enum.sort/1` or `Keyword.new/2` with a range) and arithmetic on a
  closure argument that may be `nil` (one test, one doctest). The two
  `equal?/2` doctests run since ordered comparison of tuples became
  native, and "implements (almost) all functions in Map" since list
  subtraction became native and `Module.__info__/1` folds at compile time. "supports optional comma" calls
  `Code.eval_string/1` and is out of scope (docs/decided-out-of-scope.md).
- The captured `Keyword` is no longer loaded.

`validate/2` reproduces how Elixir's chooses spec entries: a key uses an
entry from the front list, moving skipped entries to a back list, then
from the back list, which decides both duplicates and the order of
defaults. The generated specs check this.

Message differences (decision 3): on a malformed list, these functions
raise `FunctionClauseError` naming our private helper rather than
Elixir's. All other messages are identical.

| Function | Ours names | Elixir names |
| --- | --- | --- |
| `delete_first` | `Keyword.without_first/2` | `Keyword.delete_first_key/2` |
| `delete` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `drop` | `Keyword.select/3` | `anonymous fn/1 in Keyword.drop/2` |
| `equal?` | `Keyword.halve/3` | `:lists.sort/1` |
| `filter` | `Keyword.keep/3` | `Keyword.do_filter/2` |
| `get_and_update` | `Keyword.take_first/3` | `Keyword.get_and_update/4` |
| `get_and_update!` | `Keyword.take_first/3` | `Keyword.get_and_update!/4` |
| `get_values` | `Keyword.values_of/2` | `Keyword.get_values/3` |
| `intersect` | `Keyword.intersect_walk/3` | `Keyword.intersect/3` |
| `keys` | `Keyword.keys_of/1` | `Keyword."-keys/1-lists^map/1-0-"/2` |
| `map` | `Keyword.map_values/2` | `anonymous fn/1 in Keyword.map/2` |
| `merge` | `Keyword.merge_kept/4` | `Keyword."-merge/2-lists^filter/1-0-"/2` |
| `new` | `Keyword.put_last/3` | `Keyword.put_new/3` |
| `pop_first` | `Keyword.keytake/3` | `:lists.keytake/4` |
| `pop` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `pop!` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `pop_lazy` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `pop_values` | `Keyword.values_of/2` | `Keyword.pop_values/4` |
| `put` | `Keyword.without/2` | `Keyword.delete_key/2` |
| `reject` | `Keyword.keep/3` | `Keyword.do_reject/2` |
| `replace` | `Keyword.rewrite_first/4` | `Keyword.do_replace/3` |
| `replace!` | `Keyword.rewrite_first/4` | `Keyword.replace!/4` |
| `replace_lazy` | `Keyword.rewrite_first/4` | `Keyword.do_replace_lazy/3` |
| `split` | `Keyword.split_keys/4` | `anonymous fn/2 in Keyword.split/2` |
| `split_with` | `Keyword.split_by/4` | `Keyword."-split_with/2-lists^foldr/2-1-"/3` |
| `take` | `Keyword.select/3` | `anonymous fn/1 in Keyword.take/2` |
| `update!` | `Keyword.rewrite_first/4` | `Keyword.update!/4` |
| `update` | `Keyword.rewrite_first/4` | `Keyword.update_guarded/4` |
| `validate` | `Keyword.validate_keys/5` | `Keyword.validate/5` |
| `validate!` | `Keyword.validate_keys/5` | `Keyword.validate/5` |
| `values` | `Keyword.all_values/1` | `anonymous fn/1 in Keyword.values/1` |


### lists (82 documented functions)

`frontend/stdlib/erlang/lists.ex` defines Erlang's `lists` as
`ExNative.Std.Erlang.Lists`, including its five built-in functions
(`keyfind/3`, `keymember/3`, `keysearch/3`, `member/2`, `reverse/2`), which
raise the `ArgumentError` lines the BIFs report through ExNative's
`exnative_bif:argument_error/1`. It replaces the Erlang definitions of
those BIFs that were in `frontend/bif/lists.erl`, which only filled the
BIFs inside the captured module, and the captured `lists` is no longer
loaded.

- `tests/stdlib/differential.exs` checks every documented function and the
  hidden `zf/2` on 7,579,824 calls over generated integer, float, atom,
  tuple, nested, sorted, improper and non-list inputs, predicates that
  return non-booleans, edge positions, and, for the BIFs, keys that compare
  equal but not exactly and positions beyond the largest small integer:
  equal values, or the same exception with the same message apart from the
  function a `FunctionClauseError` names (table below). A control mutation
  must be caught.
- OTP's own `lists_SUITE` runs against our module on BEAM
  (`tests/stdlib/otp_lists.exs`): its 72 test cases, which are plain
  functions, run directly with their calls to `lists` pointed at ours, and
  all pass, as they do against OTP's `lists`; a changed copy of ours fails
  some. The cases for the hidden reverse merges and those that check
  Erlang's documentation and error descriptions are left out, each with its
  reason, and other cases' calls to the reverse merges stay with OTP's.
- `tests/stdlib/native/lists.ex` calls every documented function on
  ordinary input, plus the BIFs' argument errors, and the `stdlibNative`
  check builds it natively and compares its output with BEAM's: 81 of the
  82 functions agree, `concat/1` of floats included since
  `erlang:float_to_list/1` became native. `keymap/3` does not compile natively yet
  (PLAN): it passes its function a tuple element whose type the analysis
  cannot narrow, so arithmetic on it is rejected.
- Native analysis shapes two choices. A tuple is tested in a guard
  (`key_match?/3`), which the analysis narrows on, so `Keyword.validate/2`
  can search a spec list that holds no tuples. Recursive helpers that build
  a result end their base clauses in `reverse/2`, from which the analysis
  seeds the recursive result type.
- Erlang's errors follow from how each function walks its input, so ours
  walks the same way: entry checks that raise `CaseClauseError`
  (`all/2`, `any/2`, `foldl/3`, `map/2`, `keysort/2`), list comprehensions
  that raise `{bad_filter, Value}` and `{bad_generator, Term}` (`filter/2`,
  padding in the zips), lazy traversal (`split/2`, `sublist/2,3`,
  `nthtail/2`), and merges that build in reverse and finish with
  `reverse/2`, so an improper leftover list raises the BIF's
  `ArgumentError`. `umerge/2,3` drop an element of the second list only when
  it loses to the element just taken from the first and compares equal to
  it, which decides their results on unsorted input too.

Decision 4 for Erlang modules (owner decision 2026-11-28 01:20 EST): the
public API is the exported functions that Erlang's documentation does not
hide. Hidden exports are internal, nothing is supposed to depend on them,
and reproducing them would be open-ended. `lists` hides `zf/2` (kept, a
one-line alias of `filtermap/2`) and the reverse merges that
`lists:sort/1` uses internally (`rmerge/2,3`, `rmerge3/3`, `rkeymerge/3`,
`rumerge/2,3`, `rumerge3/3`, `rukeymerge/3`), which are omitted, so calling
one is a compile error. The same holds for Elixir modules (assumption,
2026-11-28 02:30 EST, for the owner's review, from the same reasoning),
except for hidden functions that the module's own macros expand into,
which programs call without naming them: `config_env()` becomes
`Config.__env__!()`. `tests/stdlib/differential.exs` finds those by
expanding each macro of the replaced module. `Config.__eval__!/2,3`, which
only Elixir's `Config.Reader` calls, is left out.

Outside the documented contract: `sort/2` and `usort/2` are defined for
comparators that are orderings. With one that is not, such as
`fn a, b -> a == b end`, the result depends on the order of comparisons,
and ours, a merge sort, can differ from Erlang's natural merge sort. The
differential reports these calls separately (6,174 of 67,032 differ).

Message differences (decision 3): on malformed input, these functions raise
`FunctionClauseError` naming our private helper rather than OTP's. All
other messages are identical.

| Function | Ours names | OTP names |
| --- | --- | --- |
| `any/2` | `:lists.any_walk/2` | `:lists.any_1/2` |
| `concat/1` | `:lists.flatmap_walk/2` | `:lists.flatmap_1/2` |
| `dropwhile/2` | `:lists.dropwhile_walk/2` | `:lists.dropwhile_1/2` |
| `enumerate/1` | `:lists.enumerate/3`, `:lists.enumerate_walk/3` | `:lists.enumerate_1/3` |
| `enumerate/2` | `:lists.enumerate/3`, `:lists.enumerate_walk/3` | `:lists.enumerate_1/3` |
| `enumerate/3` | `:lists.enumerate/3`, `:lists.enumerate_walk/3` | `:lists.enumerate_1/3` |
| `filtermap/2` | `:lists.filtermap_walk/2` | `:lists.filtermap_1/2` |
| `flatlength/1` | `:lists.flatlength/1`, `:lists.flatlength_walk/2` | `:lists.flatlength/2` |
| `flatmap/2` | `:lists.flatmap_walk/2` | `:lists.flatmap_1/2` |
| `flatten/1` | `:lists.flatten_walk/2` | `:lists.do_flatten/2` |
| `flatten/2` | `:lists.flatten_walk/2` | `:lists.do_flatten/2` |
| `foldl/3` | `:lists.foldl_walk/3` | `:lists.foldl_1/3` |
| `foldr/3` | `:lists.foldr_walk/3` | `:lists.foldr_1/3` |
| `foreach/2` | `:lists.foreach_walk/2` | `:lists.foreach_1/2` |
| `join/2` | `:lists.join_rest/2` | `:lists.join_prepend/2` |
| `keydelete/3` | `:lists.keydelete_walk/3` | `:lists.keydelete3/3` |
| `keymerge/3` | `:lists.keymerge/3` | `:lists.keymerge_1/3` |
| `keyreplace/4` | `:lists.keyreplace_walk/4` | `:lists.keyreplace3/4` |
| `keystore/4` | `:lists.keystore_walk/4` | `:lists.keystore2/4` |
| `keytake/3` | `:lists.keytake_walk/4` | `:lists.keytake/4` |
| `last/1` | `:lists.last/1` | `:lists.last/2` |
| `map/2` | `:lists.map_walk/2` | `:lists.map_1/2` |
| `mapfoldl/3` | `:lists.mapfoldl_walk/3` | `:lists.mapfoldl_1/3` |
| `mapfoldr/3` | `:lists.mapfoldr_walk/3` | `:lists.mapfoldr_1/3` |
| `max/1` | `:lists.max_walk/2` | `:lists.max/2` |
| `merge/1` | `:lists.merge2_left/5`, `:lists.merge2_right/5`, `:lists.merge_lists/1` | `:lists.merge2_1/4`, `:lists.merge2_2/5`, `:lists.mergel/2` |
| `merge/2` | `:lists.merge2_left/5`, `:lists.merge2_right/5` | `:lists.merge2_1/4`, `:lists.merge2_2/5` |
| `merge/3` | `:lists.merge/3`, `:lists.merge2_left/5`, `:lists.merge2_right/5` | `:lists.fmerge2_1/5`, `:lists.fmerge2_2/5`, `:lists.merge_1/3` |
| `merge3/3` | `:lists.merge/2`, `:lists.merge2_left/5`, `:lists.merge2_right/5` | `:lists.merge2_1/4`, `:lists.merge3/3`, `:lists.merge3_1/6`, `:lists.merge3_2/6` |
| `min/1` | `:lists.min_walk/2` | `:lists.min/2` |
| `nth/2` | `:lists.nth/2` | `:lists.nth_1/2` |
| `nthtail/2` | `:lists.nthtail/2` | `:lists.nthtail_1/2` |
| `partition/2` | `:lists.partition_walk/4` | `:lists.partition_1/4` |
| `search/2` | `:lists.search_walk/2` | `:lists.search_1/2` |
| `split/2` | `:lists.split_walk/3` | `:lists.split/3` |
| `splitwith/2` | `:lists.splitwith_walk/3` | `:lists.splitwith_1/3` |
| `sublist/2` | `:lists.sublist_take/2` | `:lists.sublist_2/2` |
| `sublist/3` | `:lists.sublist_take/2` | `:lists.sublist_2/2` |
| `sum/1` | `:lists.sum_walk/2` | `:lists.sum/2` |
| `takewhile/2` | `:lists.takewhile_walk/2` | `:lists.takewhile_1/2` |
| `ukeymerge/3` | `:lists.ukeymerge/3` | `:lists.ukeymerge_1/3` |
| `umerge/1` | `:lists.umerge2_left/7`, `:lists.umerge2_right/6`, `:lists.umerge_lists/1` | `:lists.umerge2_1/5`, `:lists.umerge2_2/4`, `:lists.umergel/3` |
| `umerge/2` | `:lists.umerge2_left/7`, `:lists.umerge2_right/6` | `:lists.umerge2_1/5`, `:lists.umerge2_2/4` |
| `umerge/3` | `:lists.umerge/3`, `:lists.umerge2_left/7`, `:lists.umerge2_right/6` | `:lists.ufmerge2_1/6`, `:lists.ufmerge2_2/5`, `:lists.umerge_1/3` |
| `umerge3/3` | `:lists.umerge/2`, `:lists.umerge2_left/7`, `:lists.umerge2_right/6` | `:lists.umerge2_1/5`, `:lists.umerge3/3`, `:lists.umerge3_1/7`, `:lists.umerge3_2/7` |
| `uniq/1` | `:lists.uniq/1`, `:lists.uniq_walk/2` | `:lists.uniq_1/2` |
| `uniq/2` | `:lists.uniq/2`, `:lists.uniq_by/3` | `:lists.uniq_2/3` |
| `unzip/1` | `:lists.unzip_walk/3` | `:lists.unzip/3` |
| `unzip3/1` | `:lists.unzip3_walk/4` | `:lists.unzip3/4` |
| `usort/2` | `:lists.usort/2` | `:lists.usort_1/3` |
| `zf/2` | `:lists.filtermap_walk/2` | `:lists.filtermap_1/2` |

### Integer (all 19 functions)

`frontend/stdlib/integer.ex`. `is_odd/1` and `is_even/1` are macros that
Elixir's compiler expands in the program, so they need no definition.

- The differential agrees exactly, messages included, on all 3,467 calls.
  Elixir's `mod/2`, `floor_div/2` and `ceil_div/2` have no type guards, so
  non-integers raise `ArithmeticError` from the arithmetic, and
  `extended_gcd/2` returns `{b, 0, 1}` or `{a, 1, 0}` when the other
  argument is zero, whatever its type; ours does the same. `undigits/2`
  rejects a digit whose magnitude reaches the base.
- On BEAM, ours runs within a few percent of Elixir's on most calls.
  `popcount/1` counts 32 bits per step and is 4 to 30 times faster;
  `parse/1,2` finds the digits first and converts them with
  `binary_to_integer/2`, 18% faster on a 955-digit number and 19% slower
  on a short one. Natively, `Integer.parse/1,2` and `to_string/1,2` are
  served by Rust adapters.
- `pow/2` and `popcount/1` raise their `ArithmeticError` by dividing by
  zero, since native code lowers neither `erlang:error(badarith)` nor a
  raised `ArithmeticError` struct yet.
- `to_charlist/1,2` call `erlang:integer_to_list/1,2`, into which Elixir's
  compiler also inlines a program's own calls to `Integer.to_charlist/1,2`.
  Both have native adapters, which format the integer as
  `integer_to_binary/1,2` do and convert the ASCII digits to a charlist.
- Elixir's `integer_test.exs` runs natively against our module: 13 of its
  17 tests and all 59 doctests. The others wait on native features (PLAN):
  `Enum` in single-file programs (`digits/2`, `undigits/2`), `:rand`
  (`extended_gcd`), and run-time atoms (`to_charlist/2` calls
  `to_char_list/1,2` on `String.to_atom("Elixir.Integer")`).
- The captured `Integer` is no longer loaded.

### Config (6 required functions)

`frontend/stdlib/config.ex`: `config/2,3`, `read_config/1`, and the hidden
`__env__!/0`, `__target__!/0` and `__import__!/1` behind the macros
`config_env/0`, `config_target/0` and `import_config/1`, plus `__merge__/2`,
which `config/2` merges with, so a malformed configuration fails in the
same function as Elixir's. The state lives in the process dictionary under
Elixir's keys, which ExNative's runtime loader sets.

- The differential agrees on 20,842 calls, each run in a fresh process
  after a setup that writes one combination of options, configuration and
  imports, and compares the configuration and imports left behind as well
  as the result. `__import__!/1` reads real files: nested and recursive
  imports, a relative import from a subdirectory, a file that raises, and
  a missing one. Its result is the evaluated file's value and binding,
  and it checks the configuration only through the file's own config calls.
- Natively, a `config/runtime.exs` that calls `config_env/0` and
  `config_target/0` builds through our module, matches BEAM, and reaches no
  original code.
- The captured `Config` is no longer loaded.

### timer (29 documented functions)

`frontend/stdlib/erlang/timer.ex` defines Erlang's `timer` as
`ExNative.Std.Erlang.Timer`, with no timer server. A zero delay acts at
once and returns `{instant, Ref}`; a delayed message to a local process is
`erlang:send_after/3` (`{send_local, Ref}`); any other delayed action runs
in a process of its own whose reference is a process alias (`{once, Ref}`,
`{interval, Ref}`), so `cancel/1` sends to it, and a message to a finished
or unknown timer is dropped, which answers `{ok, cancel}` as OTP does.
Interval timers end when the process that started them exits, applications
run in new processes, and `apply_repeatedly/2-4` starts each one after the
previous has ended.

- The differential agrees on 339 calls, each in a fresh process, comparing
  results and the messages and exits they cause, with references and pids
  normalized and measured times as `:time`. Observers wait only for what a
  successful call must produce, with no timing assumptions; a guard turns
  a message that never comes into a reported difference instead of a hung
  check.
- Natively, the conversions, `now_diff/2`, `sleep/1` and `tc/1-3` with a
  function build and match BEAM (`tests/stdlib/native/timer.ex`); `tc`
  measures through the native time adapters. `tc/3,4` with a module,
  function and arguments need `erlang:apply/3`, and the functions that
  schedule work need processes, which only the actor target has.
- The captured `timer` is no longer loaded.

### Process (all 42 functions)

`frontend/stdlib/process.ex`. Most functions are the Erlang built-in
functions under Elixir's names and argument order (`group_leader/2` passes
the leader first), reporting `:undefined` as `nil`, so the built-in
functions report invalid arguments themselves. `register/2` checks its name
and explains a failure, separately for a pid of another node. Labels are
read from and written to the process dictionary under `:"$process_label"`
directly, rather than through `proc_lib`, which is not ours.

- The differential agrees on 278 calls, each in a fresh process registered
  under a probe name, comparing results, the dictionary afterwards, and the
  messages, exits and spawned work they cause. Helper processes are ended
  before the next call, so a name one registered cannot leak into it. Pids
  and references are normalized, including inside messages; process lists
  and `process_info/1` values are reduced to what is stable. Repeated runs
  agree.
- Natively, the dictionary functions and `sleep/1` build and match BEAM
  (`tests/stdlib/native/process.ex`); functions that need other processes
  need the actor target.
- The captured `Process` is no longer loaded, and the original-code measure
  no longer counts any library function in the project fixtures.

### Map (all 40 documented functions)

`frontend/stdlib/map.ex`. Chosen next because it was the only original
module that the upstream fixtures still reached (`Map.update/4` in the
comprehension tests and `Map.new/1` in the Kernel tests, 2026-11-28); the
other fixtures reach only native adapters. It calls only BEAM built-in
functions (`maps:find/2`, `take/2`, `put/3`, `remove/2`, `keys/1`,
`values/1`, `to_list/1`, `from_list/1`, `from_keys/2`, `merge/2`, and
`erlang:is_map_key/2`), never the `maps` functions written in Erlang, and
converts other enumerables with `Enum.to_list/1` until ExNative has its
own Enum. The `maps:find/2` adapter accepts unions of map layouts, including
an empty layout or layouts whose keys and values have different types.
Map's own lookup clauses use `%{^key => value}` to preserve their explicit
`BadMapError` path and arguments when the input contains a non-map alternative.
The struct test
in `new/1` is a `%{__struct__: module}` pattern rather than `is_struct/1`,
whose expansion calls `erlang:map_get/2`, which has no native adapter. `map/2` and `size/1`,
deprecated and hidden, are left out; the deprecation warnings Elixir
prints for `from_struct/1` with a module and for `drop/2`, `split/2`, and
`take/2` with keys that are not a list are not reproduced.

- The differential agrees on 432,577 calls over maps of up to 40 entries,
  so both of BEAM's map layouts occur, with atom, integer, float, binary,
  and tuple keys, structs, values that are not maps, and improper or
  non-list key collections. `drop/2` reports a value that is not a map
  before its keys, unlike `take/2` and `split/2`, which the differential
  found.
- The frontend no longer captures Elixir's `Map.update/4`, `update!/3`,
  `fetch!/2`, `new/1`, and `get/3` for single files: a module that our
  library provides is never captured. The upstream comprehension, Kernel,
  and Map fixtures still pass natively through ours.
- Natively, all 40 documented functions build and match BEAM on supported
  inputs (`tests/stdlib/native/map.ex`),
  through adapters for `maps:to_list/1`, `keys/1`, `values/1`, `remove/2`,
  `take/2`, `merge/2`, `from_keys/2`, and `intersect/2`, to which Elixir's
  compiler inlines `Map.intersect/2` (`analysis/maps.rs`,
  `emit/maps.rs`). `from_struct/1` uses native `maps:remove/2` with the
  literal `:__struct__` key. This builds a plain map from the remaining
  fields and preserves known types for a single struct layout.
  `get_and_update/3` with arithmetic on the value waits on the nil-arithmetic
  question.
- Native stack frames in our modules name their source relative to
  ExNative's tree, `frontend/stdlib/map.ex`, where Elixir's name
  `lib/map.ex`; lines differ, as the sources do. Elixir would record the
  frontend's absolute path, which differs between builds and machines.
- Elixir's `map_test.exs`, extracted with `doctest Map`, runs natively
  through our module, including the 8 selected tests and all 59
  doctests, in both native runtime configurations.
- Multi-key exact updates such as `%{map | "a" => value, "b" => other}`
  can change the types of values. Native code evaluates the map, keys, and
  values in source order, once each. The differential covers the pinned
  compiler's missing-key order for consecutive literal keys, immutable
  local aliases, constant binary expressions, and dynamic keys between
  literal groups. It also checks duplicate keys and the unchanged input map.
- Keys containing lists use an exact term encoding for equality, hashing,
  and diagnostic ordering. The compiler uses the same encoding for equal
  values across unions and list layouts, and for equal binaries and
  byte-aligned bitstrings. Iteration returns the typed key. Fixed-layout
  scalar maps retain the existing representation.
- The native differential compares empty, mixed, binary, nested, and
  improper list keys, exact integer and float identity, signed zero,
  pinned and literal map patterns, hashed lookups, replacement, merge,
  intersection, removal, and sorted inspection.
- The collection provenance check includes the Map fixture, the pinned
  Map tests and doctests, and the native dot-path update fixture. The
  equivalent fixture with stock `Kernel` dot-path macros supplies the
  control for original macro expansions.

### Timer callbacks by module and function

On 2026-12-16 the independent `processTimerEvidence` program matched
pinned OTP for `:timer.apply_after/4`, `:timer.apply_interval/4` and
`:timer.apply_repeatedly/4`. The forwarding case passes the module,
function and arguments through a helper. The compiler specializes the
function name but keeps its atom role separate from the module receiver.
The parent evaluates the list and the spawned child dispatches the call.

### Actor hibernation

The actor backend resolves the wakeup function and evaluates arguments
before suspending. It drops the old future and waits for a deliverable
message. The new function runs on the same actor with the original
dictionary and mailbox. The implementation covers root entries and
ordinary spawned processes with a resolved module and function. A
runtime-loaded module or an entry outside this actor driver remains
unsupported.

The mailbox tests require stack release before wakeup and ten thousand
consecutive suspensions with a queued message. They check alias admission
and revocation separately. The process information comparison checks
argument evaluation, two wakeups, PID and dictionary identity, normal
monitor completion and absence of a return or cleanup in the old frame.
The Elixir oracle runs separately on one, two and four schedulers.

### Actor information

The process information comparison runs the native actor program at
one, two and four workers against a separate pinned Elixir reference.
The call history tests distinguish disabled recording from an empty
history, bound the retained events, reset the history even when the
limit stays the same and preserve the previous limit on invalid input.
Duplicate fields in a single query share the captured value. The
dictionary reader locks cells in index order and reads the requested
actor's cells using the layouts inferred for the program.

The status tests poll the actor future explicitly. They exercise a wake
during a poll, a wake after suspension, a change of scheduler waker and
a wake after completion. The caller's current function differs between
a raw self query and a query through the Elixir wrapper. A named spawn
retains its module, name and argument count before its PID becomes
visible. A function capture starts at `{:erlang, :apply, 2}`.

The actor target supports `Process.info/1` and `:erlang.process_info/1`.
The comparison with pinned Elixir checks field order, the optional leading
registered name, dictionary and mailbox contents, the wrapper's own current
function, dead PIDs and invalid input. Explicit requests keep duplicates
and preserve the caller's order.

Native counters use the same keys as OTP but measure different things.
`:reductions` counts source function entries, including self tail calls.
`:stack_size` counts active source frames. The two heap sizes count machine
words for the actor record, signals, dictionary storage, mailbox and message
slots. `:heap_size` counts occupied slots and `:total_heap_size` counts
allocated capacity. These shallow sizes exclude shared payloads, indirect
allocations and allocator overhead. Reading only heap sizes leaves pending
alias signals alone. A native regression checks stack unwinding, tail calls
and mailbox growth and release with one, two and four workers.

The runtime uses reference counting. It reports zero collection counts,
thresholds and heap limits with all limit flags disabled. These values
describe the absence of a generational collector and configured limits.
They differ from BEAM's collection policy. Actors report normal priority,
the standard error handler and an empty suspension list.
