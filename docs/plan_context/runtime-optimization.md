# Runtime optimization

Owner request, 2026-11-27: raise runtime performance beyond pinned Elixir,
starting with math and binary handling, then list operations and deeply
nested map access and updates. Each change needs matched BEAM benchmarks
and differential correctness evidence.

## Literal paths in `put_in` and `update_in`

Pinned Elixir 1.20.5 expands the benchmark's all-dot paths to nested `Map.update!/3` calls. BEAM uses `map_get`, `call_fun2`, and `put_map_exact` on each small map. OTP 28.5.0.8 shares the key tuple during exact replacement and can reuse the map when the replacement term has the same encoded value. ExNative already fuses the descent and uses copy-on-write. The emitter candidate removes four reference-counted literal key tuple allocations per round from that fused path.

Two cohorts on separate physical cores ran 416 checksum-verified launches. The candidate took 20.772 to 20.910 ms across the four CPU configurations, against 33.164 to 33.393 ms for the prior native build and 39.396 to 39.951 ms for precompiled BEAM. All 104 paired comparisons with the prior native build favored the candidate. Both preferences passed focused nested update, callback, alias, and exact missing-key checks on the integration source. [Pinned sources, disassembly, and samples](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-beam-study/) [Integration checks](../local/elixir-stdlib-prerequisites/map-path-unboxed/)

An additional 168 checksum-verified launches used the integration tree and the same tree without the emitter patch. The one-CPU medians were 21.666 ms with the patch, 33.690 ms without it, and 40.461 ms for precompiled BEAM. The twelve-CPU medians were 21.564 ms, 33.554 ms, and 39.589 ms. All 42 paired native comparisons favored the patch. These are warmed times, and the correctness suite shared the host. Commit `b1ac3dc` integrated this tree after the full suite passed 291 Nix and five host checks. [Integration timing and executable fingerprints](../local/elixir-stdlib-prerequisites/map-path-unboxed/integrated-benchmark)

## Deep map update investigation

The `put_in` and `update_in` fixture updates a four-level tree of two-entry
maps. The expanded calls traverse the path through `Map.update!/3`. The
emitted Rust clones a map reference while checking for the selected key and
keeps that reference live through the insertion. Copy-on-write then copies a
map even where the caller had given up its last reference. The generated
callback chain also allocates environments for closures, including empty ones.

The first experiment stored up to two entries in the map header. In an
interleaved single-CPU `--fast` run its deep update median changed from 93.66
to 92.66 ms, with precompiled BEAM at 39.89 ms. The separate nested-map
update workload regressed from 29.91 to 46.90 ms, so the experiment was
reverted. Both CPU cohorts showed the same pattern. All launches checked
the warmup and timed checksums.

The retained change stores empty and single-capture callback environments
inline when the capture is an atom, integer, float, or shared map. The
emitted types still identify each function and preserve captures. The
compiler no longer emits the four empty reference-counted environments
or the single-capture heap wrappers on this benchmark's path. This is an
allocation optimization. The key scans inspect at most two entries on the
affected path.

Interleaved `--fast` comparison on a Threadripper 3990X with pinned Elixir
1.20.5 and OTP 28.5.0.8. Each runtime and CPU count had nine fresh launches,
with verified warmup and timed checksums. Values are warmed medians in ms.

| Workload | CPUs | r459 | Inline closures | Precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| `put_in` and `update_in` | 1 | 93.67 | 80.00 | 39.90 |
| `put_in` and `update_in` | 12 | 93.33 | 81.03 | 39.00 |
| Nested map updates | 1 | 29.57 | 29.47 | 111.95 |
| Large maps | 1 | 56.74 | 56.81 | 117.14 |

The update path still checks a key and then looks it up again to insert the
new value. Compiler-generated aliases also force copies of maps passed
through guarded `Map.update!/3` clauses. A later optimization can reduce
these costs by moving uniquely held values after a successful match and
retaining copy-on-write when a map is genuinely shared.

The single-slot lowering reads and writes an atom-keyed map through one
mutable slot when the callback returns the existing value's layout.
Copy-on-write preserves captured aliases. The source implementation handles
other layouts and missing keys. The integrated fixture checks operand
evaluation order, callbacks that raise or change the value type, and the
original values through nested aliases.

The first full differential exposed an order-dependent assertion in that
fixture. BEAM could render the two keys in the KeyError term in either
order. The test now checks either complete permitted message and compares
the exception's sorted payload entries. The saved control creates the two
atoms in opposite orders, producing different raw messages and identical
fixture output. A changed expected key is rejected under both orders.
Both native configurations match the reference on all 139 fixture lines.
The exact r468 `./test` passed all 74 Nix checks and five host checks in
10m15s. The collection milestone still requires faster warmed deep-map
updates than pinned BEAM.

The labeled r468 comparison used nine interleaved launches per runtime
on CPU 32 with every checksum verified. Median times are in milliseconds.

| Workload | Warmed r468 | Warmed precompiled BEAM | First output r468 | First output precompiled BEAM |
| --- | ---: | ---: | ---: | ---: |
| `put_in` and `update_in` | 53.35 | 39.74 | 8.63 | 245.94 |
| Large maps | 56.82 | 116.32 | 7.67 | 246.42 |

The warmed deep-map time fell by 33% from r465's 79.70 ms. The raw r468
samples are under `docs/local/20261201-collection-milestone/`.

A later prototype moved each previous value out of an optional slot
without shifting entries. It matched all 139 native Map fixture lines.
Its warmed medians were 55.29 ms for deep updates and 56.27 ms for large
maps, compared with 39.62 ms and 116.30 ms on BEAM. r468's single-slot
update remains the faster deep-update implementation.

## Binary fast paths (r404)

The first pass changed the generated code and the binary runtime:

- Literal prefix checks borrow the subject binary instead of cloning it.
- The hot binary accessors stay inlined, with the rare slice paths moved
  out of line.
- Unaligned and odd-width integer fields of up to 56 bits load through one
  eight-byte window.
- An append reuses the allocation of an exclusively owned buffer.

`tests/m5/fast-paths.ex` compares these paths with BEAM at every bit
offset, for little-endian and signed fields, windows at the end of a
binary, shared prefixes, integer overflow into big integers, and appends
that are not byte-aligned.

Median steady-state times from five samples with the `--fast` profile, in
milliseconds. The new build was measured from a working tree, so its
revision label is unavailable.

| Workload | Before | After | Elixir |
| --- | ---: | ---: | ---: |
| Binary literal dispatch | 210 | 85 | 55 |
| Binary record decoding | 68 | 44 | 29 |
| Binary append and checksum | 139 | 106 | 57 |
| Unaligned binary decoding | 82 | 73 | 29 |
| UTF-8 split and join | 39 | 30 | 69 |
| 2D distance sums | 44 | 45 | 64 |
| Prime counting | 24 | 25 | 25 |

ExNative already leads on UTF-8 handling, floating-point math, and the actor
Mandelbrot workload. BEAM still leads on the four binary decoding and construction
workloads, so those remain the next targets, followed by lists and nested
maps.

## Case-subject views, aligned appends, allocator (pass 2)

The second pass profiled the generated code and found that every field read
of a binary pattern re-resolved the backing storage of the subject. The
decoder dispatched on the binary representation (literal, owned, buffer,
view, bit slice) for each field, each length check, and each literal
compare. Changes:

- A case on a binary subject now binds one bit view for the whole case
  when its clauses read bits, and field reads, length checks, and literal
  compares use it (`emit/view.rs`).
- Advancing a match cursor over an unshared bit-offset slice stays inline
  and no longer resets the lazily packed copy.
- Appending a whole-byte integer at a byte boundary extends the buffer
  directly instead of writing it chunk by chunk.
- The fast allocator uses mimalloc's plain entry points for alignments up
  to 16 bytes, which covers every ordinary allocation.
- List iteration reports its exact length, and dropping a list unlinks
  cells in place instead of moving each one out.

`tests/m5/fast-paths.ex` gained differential appends for every whole-byte
width and byte order, negative and values too large for the field, 72-bit values, and
aligned appends after unaligned ones. The suite also gained list pipeline
and four-level nested map update workloads with BEAM-checked checksums.

Median steady-state milliseconds, `--fast`, pinned Elixir 1.20.5, one CPU,
measured from a working tree (revision label unavailable). The list and map
rows use 500 and 300,000 rounds in this ad hoc run; the suite itself uses
500 and 100,000.

| Workload | Pass 1 | Pass 2 | Elixir |
| --- | ---: | ---: | ---: |
| Binary record decoding | 43 | 26 | 29 |
| Binary literal dispatch | 81 | 45 | 55 |
| Unaligned binary decoding | 75 | 40 | 29 |
| Binary append and checksum | 103 | 66 | 57 |
| List pipelines | 87 | 69 | 62 |
| Nested map updates (300,000 rounds) | 273 | 200 | 341 |

Remaining: append and checksum, unaligned decoding, and list pipelines
still trail BEAM. Lists are dominated by allocator traffic (about a third of
the time in malloc and free for one cell per element); a per-thread pool
needs a custom reference-counted cell, because the nightly allocator API for
`Rc` is in flux. Unaligned records could load all three fields through one
window. Many `Enum` functions (zip, sum, sort, to_list, count, uniq) and
`put_in`/`update_in`/`get_in` have no native lowering yet, so they could not
be benchmarked. Maps with mixed value types lose static typing of their
fields, so the nested map workload uses homogeneous levels.

## Pooled list cells, fused field loads, inlined appends (pass 3)

- List cells are a small reference-counted type (`runtime/list_cell.rs`)
  instead of `Rc` or `Arc`. Freed cells go to a bounded per-thread stock of
  untyped blocks and are reused by the next list built on that thread, so
  list-heavy code mostly stops calling the allocator. Counts are plain in
  native builds and atomic in actor builds, where the cell is `Send` and
  `Sync` exactly when `Arc<T>` would be. A block freed on another thread
  joins that thread's stock or returns to the global allocator when the stock
  is full, so one-way list traffic between actors cannot grow memory without
  bound. Chains are released iteratively. `tests/m8/list-transfer.ex`
  compares BEAM and native for lists of tens of thousands of cells that are
  built, shared by prepending, sent between actors and dropped on other
  threads, larger than the stock limit.
- Adjacent fixed-width big-endian integer fields of one binary subject are
  bound from a single window load (`emit/window.rs`) when they span at most
  56 bits, with the fields extracted by shifts. `tests/m5/fast-paths.ex`
  covers signed fields, gaps and a span of exactly 56 bits at every bit
  offset.
- The writer's integer append is inlined for small integers, with the big
  integer path and buffer growth kept out of line.

Median steady-state milliseconds in an ad hoc run from a working tree, one
CPU, `--fast`:

| Workload | Pass 2 | Pass 3 | Elixir |
| --- | ---: | ---: | ---: |
| List pipelines | 69 | 35 | 62 |
| Unaligned binary decoding | 40 | 24 | 29 |
| Binary record decoding | 26 | 22 | 29 |
| Binary append and checksum | 66 | 58 | 57 |

Append profiles as one loop dominated by moves of the large error result
and by counting checks around the owned buffer; closing the last millisecond
would need the loop to keep its writer across iterations.

Labeled run: ExNative r409-630bff, Elixir 1.20.5, OTP 28.5.0.8, `--fast`,
`./bm --samples 5 --cores 12` pinned to CPUs 32 through 44, medians of the
warmed interval in milliseconds (one CPU; the 12-CPU rows agree). The
precompiled BEAM figures differ from the source launches by under 2 percent.

| Workload | ExNative | Elixir | Speedup |
| --- | ---: | ---: | ---: |
| Prime counting | 24.6 | 25.1 | 1.02x |
| 2D distance sums | 43.7 | 63.8 | 1.46x |
| UTF-8 split and join | 25.5 | 70.7 | 2.77x |
| Binary record decoding | 23.0 | 28.6 | 1.24x |
| Binary literal dispatch | 43.2 | 53.7 | 1.24x |
| Unaligned binary decoding | 25.1 | 28.9 | 1.15x |
| Binary append and checksum | 58.8 | 56.4 | 0.96x |
| List pipelines | 35.3 | 60.7 | 1.72x |
| Nested map updates | 67.0 | 109.6 | 1.64x |
| Actor Mandelbrot | 149.2 | 764.1 | 5.12x |
| Mailbox round trips (12 CPUs) | 27.1 | 23.5 | 0.87x |

Remaining gaps: append and checksum (within 4 percent), and multicore
mailbox round trips, which predate this work. A run overlapped the end of
the 12-CPU rows with other machine load, so differences of a few percent are
within noise.

Blocks still stocked when a thread exits are leaked, at most 16,384 blocks
for each of four size classes (about 4 MB) per thread. That is acceptable
for long-lived workers; a program that spawns many short-lived threads that
each build large lists would retain that much per thread until exit.

## Deep maps, list operations, math rows (pass 4)

- `Map.update!/3` and `Map.fetch!/2` now compile from the Elixir standard
  library definitions, which makes the dot forms `put_in(m.a.b, v)` and
  `update_in(m.a.b, f)` native. `maps:get/2` is a native adapter that raises
  the key error with the map, like BEAM. It requires an atom key. A
  differential fixture (`tests/m2/values/deep-maps.ex`) compares results
  and the `KeyError` banner for a missing key in an intermediate map, in an
  update, and in a fetch. Banners for maps too long for one line are not
  wrapped like BEAM's inspect output, so the fixture keeps them short.
- `Enum.sum/1` (integers), `count/1`, `to_list/1`, `sort/1` and `uniq/1`
  (integers, atoms and binaries) are native list operations, compared with
  BEAM in `tests/m2/values/list-ops.ex`, including values beyond 64 bits.
- Small persistent maps no longer hash a key to replace an existing entry.
  Pass 4 briefly swapped the trie's keyed hash for a fixed one; that was
  reverted, and the hashing policy is recorded in
  `docs/decisions/0006-map-hashing.md`.
- The suite gained rows for list sorting and summing, `put_in` and
  `update_in` paths, integer loops with bit operations, and trigonometric
  sums.

Not done: the function forms `get_in/2`, `put_in/3` and `update_in/3` with a
list path (a missing key yields `nil`, which the static map types cannot
express for every intermediate), multi-key map update syntax (BEAM reports
the first missing key in key order, not written order, and the values must
still evaluate in written order), float `Enum.sum/1` (an empty list sums to
the integer 0), `Enum.zip/2`, and keeping the append writer across loop
iterations. Persistent maps still allocate a map header, a trie node and its
entry vector for every update, so update-heavy small maps trail BEAM by a
wide margin.

Labeled run: ExNative r411-d23ad5, Elixir 1.20.5, OTP 28.5.0.8, `--fast`, `./bm --samples 5 --cores 12`
pinned to CPUs 32 through 44, warmed medians in milliseconds against
precompiled BEAM, one CPU.

| Workload | ExNative | Elixir | Speedup |
| --- | ---: | ---: | ---: |
| Prime counting | 24.5 | 25.0 | 1.02x |
| 2D distance sums | 43.7 | 63.4 | 1.45x |
| UTF-8 split and join | 25.5 | 70.2 | 2.75x |
| Binary record decoding | 22.8 | 28.4 | 1.25x |
| Binary literal dispatch | 42.8 | 53.4 | 1.25x |
| Unaligned binary decoding | 24.8 | 28.6 | 1.15x |
| Binary append and checksum | 58.6 | 55.8 | 0.95x |
| List pipelines | 35.7 | 60.3 | 1.69x |
| List sort and sum | 207.1 | 571.5 | 2.76x |
| Nested map updates | 52.2 | 110.1 | 2.11x |
| put_in and update_in | 121.1 | 38.5 | 0.32x |
| Integer loops | 24.1 | 61.4 | 2.55x |
| Trigonometric sums | 32.7 | 101.7 | 3.11x |
| Actor Mandelbrot | 148.8 | 764.8 | 5.14x |

The put_in and update_in row is the one large loss: every update on a
persistent map allocates, while BEAM copies a two-entry flat map in a bump
allocation.

## Small maps without hashing (pass 5)

Maps now have three representations. Up to three entries live inline in the
map header, up to sixteen in one vector, and larger maps are the seeded
persistent hash trie. Small maps are searched linearly and never hash, so
updating a record-sized map costs one header allocation and no hash, and
the hash seed only matters for maps that outgrow the vector. Growing past a
limit moves the entries to the next representation; no operation shrinks a
map, because native code has no deletion. Observable behavior does not
depend on the representation: lookups, size, equality and the sorted
inspection used in error messages are the same. `tests/m2/values/map-sizes.ex`
compares BEAM and native for maps from zero to 64 entries with atom,
integer, binary and tuple keys mixed, built in opposite orders and updated
in place, across both limits.

The limits were measured on the nested update workloads. Inline sizes of 2,
3 and 4 took the deep update workload from 102 ms (vector only) to 91, 93
and 110 ms, so 3 keeps the small header and fits common records. Updates on
nested maps still trail BEAM, because each level of a path copies its map
while its parent still references it.

Hashing follows that decision: SipHash-1-3 keyed with a per-process random
secret, drawn once per process, for every key type. Maps with up to sixteen
entries never hash, so there is nothing to flood in them. An earlier pass 5
version hashed a single integer key with multiply-add-shift under the secret.
That was removed: its universality bound needs a 128-bit modulus, and more
importantly a universal hash only resists an attacker who cannot see hash
values. A map above sixteen entries iterates in trie order, which follows the
hash, so a server that echoes such a map (encoding it, inspecting it,
listing keys) shows the order to its client, and observed outputs of a
linear scheme constrain its secret. SipHash is built to hold up under
observation. Using it for integers cost about 4 percent on the large map row
(141.8 ms to 148 ms) and nothing on small maps. Tests check that strided
integers, numbered atoms, tuples and long keys spread evenly over the first
trie levels and that a map of strided keys stays shallow.

Iteration order of native maps is unspecified (see `docs/compatibility.md`);
nothing here claims it matches BEAM. Keeping small maps sorted by term order
up to 32 keys, as BEAM's flat maps do, would make small-map iteration exact,
but native code has no `Map.keys`, `Map.to_list` or map enumeration yet to
observe or test it, and ordering needs a per-key-type term comparison that
the map runtime does not have (it only knows equality and hashing). It
belongs with the work that adds those operations.

Labeled run of pass 5 (ExNative r413-bb5c28, same setup as above), warmed
medians in milliseconds against precompiled BEAM, one CPU, with the pass 4
figures in parentheses:

| Workload | ExNative | Elixir | Speedup |
| --- | ---: | ---: | ---: |
| Nested map updates | 39.9 (52.2) | 119.8 | 3.00x |
| put_in and update_in | 95.9 (121.1) | 40.1 | 0.42x |
| Large maps (600 integer and 300 binary keys per round) | 141.8 | 116.3 | 0.82x |

## Moves instead of clones (pass 6)

The generated code cloned every variable at every use, so a map held by a
loop parameter, copied into a clause binding and then cloned again into an
`insert`, always had three owners and every `Map.put` in a loop copied its
whole path through the trie. `emit/moves.rs` removes the extra owners in two
safe cases: a clause binding that the body reads exactly once, in
straight-line code (not in a loop, comprehension or handler), is moved at
that read, and a function parameter that a guard-free clause copies into
exactly one binding, with nothing else reading it, is moved into that
binding. `tests/m2/values/map-aliasing.ex` checks against BEAM that the old
map still shows its old contents after updates made directly, through a loop
parameter, through shared loops, and through chains of three nested levels
that reuse an earlier version.

The large map row (a loop that fills 600 integer and 300 binary keys per
round and reads them back) went from 148 ms to 86 ms against BEAM's 116 ms.
Nested `put_in` and `update_in` chains gain little (about 90 ms to 87 ms
against 40): each level's map is shared with its parent while the child is
updated, so each level still copies its own map once, which is what BEAM
does as well. Removing that copy would need the child taken out of its
parent slot during the update, which needs a placeholder value of the child
type; the remaining cost there is allocation (each level also allocates its
closure environment) rather than copying. Trie leaves of 4, 8 and 16 entries
measured 138, 140 and 153 ms on the large map row before this change, so
the leaf size stays 8.

### The last read on each path

That rule counted the reads of a whole clause, so a value that two branches read
was cloned in both, although only one of them runs. This is the usual shape of a
loop that reads a response:

```elixir
case :gen_tcp.recv(socket, 0) do
  {:ok, more} -> read_all(socket, data <> more)
  _ -> data
end
```

Each step copied all that had arrived. In a release build, 20,000 pieces of 100
bytes took 7 seconds of CPU time. BEAM takes under 0.4, with its start. Of 21 kinds
of loops, only one without a branch, guard or tuple was linear.

`emit/moves.rs` now follows each function once from its end to its start, and
keeps what is still needed on each path. The last read of a variable on its path
moves it. A clause also drops the value that it matched if its body only needs the
bindings, as they would otherwise share their parts with it. That covers `case`,
`if`, `cond`, `with`, `receive`, guards, tuples, results of calls and reductions.
A loop, and any expression that may emit a closure, cannot move a variable from
outside. Rust rejects a use after a move, so a mistake in the analysis stops the
build and does not change a value.

### Fields that an update replaces

In `%{state | buffer: state.buffer <> more}` the old state holds the buffer while
the longer one is built. Nothing reads the field of the old state after that,
because the update replaces it. `emit/moves/fields.rs` finds such reads, and the
state gives the field up once it has been read, if nothing else holds the state.
Maps, structs, tuples, `Map.put/3`, `put_elem/3` and clause heads such as
`%{buffer: buffer} = state` are covered.

Rust does not check this, unlike a move. A field that something still needs would
silently be empty. The analysis has its own unit tests, and
`tests/in-place/random-states.lua` writes random programs that share, branch on and
update states. `inPlaceUpdates` compares eight of them with pinned Elixir, which
was enough to find each of four planted faults. 500 others gave the same results
before this was added. Run the generator with other seeds after a change to the
analysis.

The Elixir side needs `no_ssa_opt_update_tuple`. OTP 28.5.0.8 compiles
`setelement(1, setelement(1, T, first), second)` to code that returns `first`
([OTP issue 12487](https://github.com/erlang/otp/issues/12487)).

`tests/in-place/growth.ex` has 33 kinds of loops. `inPlaceUpdates` counts the
bytes that they allocate at two sizes, and fails if one of them copies. It also
compares values that are still in use with BEAM.

Two cases have a second owner that ownership analysis cannot remove:

* A branch that needs the old value after the longer one exists, such as
  `case add(data) do {:ok, longer} -> loop(longer); _ -> data end`.
* The state of a GenServer. The server keeps the old state while a callback runs,
  as the report of a crash prints it and `terminate/2` gets it.

In these cases, long binaries are kept in pieces and large maps in parts, as the
next two sections describe.

Not covered yet: accumulators of comprehensions are still cloned into their
callbacks, and a `KeyError` from `maps:get/2` carries no
payload, so a `rescue KeyError` does not catch it (the uncaught banner matches
BEAM).

## Long binaries that grow while the old value is in use

BEAM gives a binary spare room at its end, and lets the value that ends there grow
into it. Old values are views that end before. Safe Rust cannot share a buffer
between readers and one writer like that without a lock.

`runtime/binary_pieces.rs` does it without shared writes. When something appends to
a binary of at least 2,048 bytes that has another owner, the result keeps the old
bytes as a piece and the new ones as another. Pieces never change. An append merges
the last pieces while they are not more than twice as long as what follows, as in a
binary counter. A value has a logarithmic number of pieces, and appending copies
each byte a logarithmic number of times.

* `as_bytes` joins the pieces when it is first called and keeps the result. Code
  that borrows bytes did not have to change.
* Pattern matching, slices and `byte_size` do not join. `BitView::bytes` is the
  first piece, and a field that goes beyond it is gathered from the pieces.
* An operation that needs all bytes after each append, such as a search, still
  copies all of them each time.
* A view of less than half of its buffer is copied, so that a piece does not keep a
  much larger buffer alive.

A GenServer that adds 20,000 messages of 100 bytes to its state, in ms of CPU time
in a release build. The BEAM column includes about 350 ms for its start:

| After each message | Copying | Pieces | BEAM |
|---|---:|---:|---:|
| nothing | 2,834 | 35 | 372 |
| match a header in front | 2,825 | 36 | 12,056 |
| read the last 20 bytes | 2,878 | 37 | 381 |
| take 4,000-byte packets off | 30 | 29 | 373 |

Alternatives, measured in a model of the server with the same sizes:

* One growing buffer behind a lock was the fastest with one thread. With 12 threads
  reading, a read of one byte took 600 ns instead of 3, and nearly every append had
  to copy because a reader held the lock.
* Fragments that each read joins took 18.5 s, and copying 7.0 s.
* A variant of `Binary` for pieces made matching slower than a field in
  `BinarySlice`, which only the rare paths look at.

The limit of 2,048 bytes is from a sweep from 64 bytes to 16 KiB, with buffers of
512 bytes to 32 KB and appends of 16 to 1,000 bytes. Lower limits were up to 16%
slower for buffers of 2,000 bytes, and higher ones did not help.

Two things keep this cheap for the binaries that never have pieces, which are
nearly all of them:

* `BitView::integer` is always inlined. Extra branches in it had stopped rustc from
  doing that, and even before, it did not do so everywhere.
* A function that reads all bits, such as `count_ones`, passes a joined view to a
  second function. When it called itself with that view instead, rustc no longer
  inlined it, and counting the ones of one byte took more than twice as many
  instructions.

Instructions for work without pieces:

| Work | Before | Now | Change |
|---|---:|---:|---:|
| decode 12-byte records | 404.6 M | 228.6 M | -43% |
| loop over bytes | 2,520.6 M | 1,704.6 M | -32% |
| loop over 4-bit fields | 228.6 M | 154.6 M | -32% |
| sort short texts | 150.8 M | 150.9 M | 0% |
| count ones in 4 bytes | 595.4 M | 603.4 M | +1% |
| build and compare short texts | 2,840.5 M | 2,882.5 M | +1% |
| append 16-bit integers | 219.9 M | 224.0 M | +2% |
| order short binaries | 850.2 M | 866.9 M | +2% |
| match a text prefix | 150.7 M | 160.4 M | +6% |

`binary_runtime.rs` compares random edits with plain vectors, and found each of
eight planted faults. The `binaryPieces` check compares random operations with
Elixir, with the usual limit and with one of two bytes, and requires that the
servers above allocate linearly.

## Large maps that change while the old value is in use

A map is an array of entries, and has a hash index above 16 entries. A change to a map with another owner copied both. For the state of a
GenServer that meant a copy for each message.

Such a map of more than 32 entries is now copied once at most, and then continues in
parts (`runtime/map_parts.rs`).
One tree has the entries by position, and a second one finds the position for the
hash of a key. Both have nodes of 8. A change copies the nodes on its path that
something else uses, so it costs O(log n). A copy costs O(1).

* A map with one owner stays flat, as that is faster to build and to iterate.
* The first copy of a large flat map is whole. The changes that filled the map have paid
  for it, and a map that is shared only once stays flat. When the map has doubled, or
  has lost half of its entries, the first copy after that is whole again.
* The next copy makes the parts, and the map keeps them for other copies. If the flat
  map changes later, it goes on with them, so it is put in parts at most once.
* A removal leaves a gap. When most positions are gaps, the map is built again, which
  the removals before have paid for.
* The order of iteration is the same in all forms. See the next section.

A GenServer that changes a map in its state for each of 20,000 messages, in millions of
instructions in user mode, in a release build with one worker thread. The same program
with 0 messages takes 0.5 M, and 2,385 M on the BEAM, which are subtracted. Three runs
differed by less than 2 M, and on the BEAM by less than 11 M:

| Each message | Copying | Parts | BEAM |
|---|---:|---:|---:|
| adds an entry | 13,550 | 414 | 208 |
| adds an entry with a tuple as key | 11,642 | 273 | 201 |
| adds a session and ends an old one, of 1,000 | 1,870 | 346 | 168 |
| counts one of 1,000 keys | 1,403 | 198 | 136 |

Copies cost more time than the instructions suggest, as they wait for memory: the CPU
time of the first server went from 3,764 ms to 62 ms.

The BEAM still needs fewer instructions for these servers. With [maps in key
order](#maps-in-key-order), and after the two changes below, they take 368 M, 362 M, 356 M
and 199 M, which is 1.5 to 2.1 times as many. A profile of the calls showed what they are
for:

* `list ++ []` copied the list. In Erlang the result is the same list, and now it is here
  too (`emit/append.rs`). That was a quarter of the first server, which reads its values
  with `Map.values(a) ++ Map.values(b)`. `inPlaceUpdates` has a loop that adds nothing to
  a list, and fails if that takes memory for the whole list each time.
* To sort new keys, each comparison looked for both keys in the tree. Now that finds
  each new key once, which saved an eighth of the server with tuples.
* What is left is mostly the copy of one path for each change, and the end of the old
  one. The old state stays in use during a callback, as a failure reports it and
  `terminate/2` gets it. The BEAM copies a path too, but it does not count references,
  and takes memory from its heap without a search. In the third server, about half of
  the instructions are for nodes, their counts and `malloc`.

These builds have the optimization level of `--release`, but the allocator of glibc, which
no profile for musl uses. The profiles themselves differ more, as these servers allocate
much. `--release` builds for size with the allocator of musl. `--fast` builds with
`opt-level = 3` and mimalloc. In millions of instructions, without the start of the BEAM:

| Each message | `--release` | `--fast` | BEAM |
|---|---:|---:|---:|
| adds an entry | 486 | 302 | 199 |
| adds an entry with a tuple as key | 473 | 301 | 195 |
| adds a session and ends an old one, of 1,000 | 508 | 278 | 166 |
| counts one of 1,000 keys | 282 | 155 | 133 |
| size of the program | 1.38 MB | 1.85 MB | |
| instructions to compile it | 77 G | 92 G | |

A comparison of speed with the BEAM should use `--fast`.

The compiler makes code for each type of map, so a second form costs compile time. A
first version had separate nodes for branches and entries, and an index that depended on
the type. In a build without optimization, two Logger programs with many types of map
took 9% and 14% more instructions to compile with it, and take 7% and 11% more now. The
servers above need up to 10% more instructions than with separate nodes.

Alternatives, measured in a model with separate nodes, with integers and texts as keys:

* A shared flat map with a list of changes on top, merged when that gets long, cost
  about 1.6 times as much per change at 20,000 entries. The slowest of 300,000 inserts
  took 29 ms, and 1 ms with trees. 20,000 versions of a map took 198 MB, and 23 MB.
* A hash table in pages that values share cost about the same per change, but its
  slowest insert took 21 ms, when the table grows.
* A tree in key order was the fastest to iterate. With texts as keys, finding one of
  20,000 took twice as long as here, and changing it 1.7 times as long.

The limit of 32 entries is from a sweep of real programs from 17 to 128 entries. A
change in parts was cheaper from 24 to 28 entries on, for integers and for texts.

The code for the smallest maps, which are most maps, tests one field and then searches
the entries. All other forms are in functions of their own. A first version tested for
parts before each change instead, which made updates of a small state 5% slower.
Instructions for work that shares no large map:

| Work | Before | Now | Change |
|---|---:|---:|---:|
| update a state of 4 fields | 4,548.4 M | 4,107.4 M | -10% |
| build and read a map literal | 4,125.4 M | 3,920.4 M | -5% |
| change a shared map of 10 entries | 1,524.4 M | 1,495.4 M | -2% |
| iterate 5,000 entries | 838.5 M | 838.6 M | 0% |
| build maps of 12 entries | 491.3 M | 492.3 M | 0% |
| count words | 615.6 M | 630.0 M | +2% |
| find one of 5,000 keys | 751.6 M | 772.2 M | +3% |
| build maps of 1,000 entries | 143.8 M | 151.3 M | +5% |
| compare maps of 200 entries | 620.1 M | 652.8 M | +5% |

The unit tests change several versions of a map at random and compare each with a
list. They found each of 13 planted faults. The `largeMaps` check compares random
operations with Elixir, with the usual limit and with one that shares every map with an
index, and requires that the servers above do not copy their maps.

## Safe versus unsafe list cell (pass 6)

Process: write the safe version, measure, write or keep the unsafe version,
measure, choose, and keep both compiled. `runtime/list_cell.rs` holds the
pooled, hand-counted cell (module `pooled`, each unsafe block with a SAFETY
comment) and the safe cell, an `ExnShared` of a cell with an iterative drop
(module `shared`), behind the same `ListCell` and `ListRef` types. The Cargo
feature `safe-list-cell` of the generated program selects the safe one. The
compiler picks it with `--prefer-safe`, `--prefer-unsafe` or
`--prefer-default`, then the `EXN_PREFER` variable, then the measured default;
`runtime_alternatives.rs` is the registry, with unit tests that fail when a
`feature = ...` in the runtime templates has no entry or the reverse.
Measured on one pinned core with otherwise identical builds, commit 7d1d62e,
nightly-2026-11-15, musl, fast profile:

| Row | Safe cell | Pooled cell | Ratio |
|---|---:|---:|---:|
| Lists (cons, map, sum) | 71 to 79 ms | 35 ms | 2.2x |
| ListOps | 65 ms | 52 ms | 1.25x |

Trying `get_mut` in place of `try_unwrap` in the safe drop moved the Lists row
only from 78 to 72 ms. Part of the gap is the weak count that `Rc` carries in
every cell and the allocator call per cell. The loss is significant, so the
pooled cell is the default. The owner decides whether to take the loss.

Coverage: the whole Nix suite runs in two configurations, as configured and
with a compiler built to default to `--prefer-safe` (the `preferSafe-*`
checks, listed beside the others in `.push-checks` and
`.mechatron-prime/targets`). `cliPreference` checks the layers and the
generated manifest. While the list cell is the only pair, the configured
default equals `--prefer-unsafe`. `./test` prints each configuration's wall
time. Run at the commit that follows this entry (built compiler labeled by that
commit), cold for both: default configuration 592 s, prefer-safe 584 s. Suite
time is mostly compilation of generated Rust and compiler builds, so the
benchmarks above remain the runtime measure of the unsafe pool's effect.

## Deterministic maps in programs that never update one (pass 6)

Programs without a map update used `std::collections::HashMap` with a
per-process random state, so even a four entry literal iterated in a
different order on each run. Every program now uses the typed map, whose maps
of up to sixteen entries keep insertion order without hashing (decision 0006).
Large maps still hash with the keyed SipHash and may iterate differently
between runs. `map-determinism.ex` prints the iteration of small integer,
atom, binary and sixteen entry maps built only from literals (`for`,
`Enum.map`, `Enum.reduce`) and the `values.sh` check runs it six times and
requires identical bytes; the control prints its arguments, so the same
comparison must see two runs with different arguments differ.

The read-only map row (build literal maps of 4 and 12 entries, look up by
key and by dot, iterate) measured on one pinned core: previous `HashMap`
path 495 ms, typed map 348 ms, BEAM 369 ms (about 0.75x before and 1.06x
after). The typed map was faster as well as deterministic. No order
guarantee is documented or claimed; the fixture checks only that runs agree.

## Sorting scalars (pass 6)

`Enum.sort/1` on integers, atoms and binaries now uses an unstable slice sort
(ipnsort), which is safe because equal elements of those types cannot be told
apart and the comparison is a total order, so it cannot panic. Lists whose
integers all fit in 64 bits are sorted as plain `i64` values. The sort is
our own generated code over a contiguous buffer; no OTP code is involved.
Matched benchmark rows (one pinned core, 1M elements per round, three rounds,
checksums equal to the Elixir run on BEAM):

| Row | BEAM | Native before | Native after | Native vs BEAM |
|---|---:|---:|---:|---:|
| 1M random integers | 887 ms | 370 ms | 160 ms | 5.5x |
| 1M short binaries | 3676 ms | 1650 ms | 1423 ms | 2.6x |
| 1M already sorted | 241 ms | 98 ms | 104 ms | 2.3x |
| 1M reversed | 257 ms | 130 ms | 132 ms | 1.9x |

Most of the sorted and reversed rows is building the list and checksumming
it, not sorting. Not done on this branch: `Enum.sort/2` with a comparator
fun, `Enum.sort_by`, tuple sorts and `:lists.sort` have no native
implementation here at all (the compiler rejects them), so the stable
driftsort path, the non-panicking merge for comparators that may be
inconsistent, `1` versus `1.0` ordering and the stability tests have nothing
to attach to yet. They need the integration branch's call and closure
machinery and a stdlib of our own rather than captured library code.

## Map orders (pass 6)

Observable behavior must not change with a map's size, so the previous
"insertion order up to sixteen entries, hash order above" is replaced by one
order per program, chosen by `MapOrder` in `map_order.rs` (default
`Canonical`, passed to `emit::package`; the command line flag, environment
variable and configuration layers are for the integration branch to add).
Each order has a runtime template with the same interface and its own tests:

* `Canonical` (`runtime/map_by_key.rs`), the default: iteration in key order at every
  size, with the storage of `Insertion`. See [Maps in key order](#maps-in-key-order).
* `Insertion` (`runtime/map_by_insertion.rs`): a dense entry array in insertion order plus,
  above sixteen entries, an open-addressing index of positions with the keyed
  SipHash-1-3 hashes stored beside the entries. Replacing a value keeps the
  key's position. Removal from an indexed map leaves a tombstone, which keeps
  every other position and so the index, and compacts once tombstones
  outnumber live entries, so removal from a uniquely owned map is amortized
  constant time; a map of at most sixteen entries shifts instead. The
  emitter moves a function parameter or a reduction accumulator at its last
  read (`emit/moves.rs`), so an update reaches a uniquely owned map. Deleting
  50,000 keys in insertion order took 70.4 s with shifting and a copy per
  deletion, 43.0 s with tombstones alone, and 5 ms with both, against 21 ms
  in BEAM; building a 20,000-entry map with `Enum.reduce/3` and `Map.put/3`
  took 6.6 s before the moves and 1 ms after, against 6 ms in BEAM. Folds and
  lookups over 200,000 entries are unchanged. `inPlaceUpdates` counts
  allocations at two sizes and fails if updates copy the map. A shared map
  that is updated is copied whole (linear in its size); a uniquely owned one
  is updated in place. This replaced the persistent hash trie, which copied
  only a path.
* `Hash` (`runtime/map_hashed.rs`): iteration in ascending keyed-hash order
  at every size, an ordered tree on (hash, collision counter). Different from
  run to run, same within a run and for equal key sets regardless of
  insertion order.

Measured on one pinned core, fast profile (ms, lower is better; the trie row
was the default then). `Sorted` was an ordered tree, which `Canonical` has replaced:

| Row | Trie | Insertion | Hash | Sorted | BEAM |
|---|---:|---:|---:|---:|---:|
| nested map updates | 38 | 27 | 121 | 48 | |
| put_in and update_in | 86 | 91 | 214 | 105 | 40 |
| large maps | 83 | 52 | 174 | no key order yet | 116 |
| read-only maps | 347 | 291 | 1260 | no key order yet | 369 |

Insertion order is faster than the trie on three of the four rows (large maps
83 to 52 ms, now 2.2 times faster than BEAM) and about 5 percent slower on
`put_in`, which copies small maps whole. Hash and sorted pay for an ordered
tree. `map-determinism.ex` checks that small and large maps give identical
bytes across runs, that two equal maps of 40 entries iterate the same, and a control (a program that prints its arguments) whose output the check must see
change. Tests per order are the unit tests in each template (order at sizes
0, 1, 2, 3, 15 to 18, 100 and 1000, replacement and clone behavior, exact hash
collisions); only the default is reachable from a built program until the flag
exists.

## Maps in key order

Equal maps have to look the same: `Map.to_list/1`, `inspect/2` and all iteration depend
on the entries alone, not on how the map was made ([decision 0006](../decisions/0006-map-hashing.md)).
Maps therefore iterate in the exact order of their keys (`runtime/map_by_key.rs`):

* A map without an index stores a new key at its place.
* A larger map stores new keys at the end. When something iterates it, it sorts the keys
  that are new since the last time, and merges them with the order from before, which it
  remembers. Values can change, and keys can go, without a new order. Keys that were
  added in ascending order need no list of places.
* The compiler sorts the keys of a literal, if they are atoms or integers.
* Equality, `Map.merge/2` and keys that contain maps do not need an order, and do not
  look for one.

Millions of instructions in user mode, in release builds, compared with the order of
insertion:

| Work | Insertion | Key order | Change |
|---|---:|---:|---:|
| change a shared map of 10 entries | 1,495 | 959 | -36% |
| build and read a map literal | 3,920 | 3,005 | -23% |
| update a state of 4 fields | 4,107 | 3,972 | -3% |
| count words, look up, iterate, delete, compare | | | 0% to +2% |
| build a map of 12 entries, last key first | 492 | 676 | +37% |

Most of the gain for literals is from making them in one step, which the order of
insertion can do too. The servers of the section above read all values after every 500
messages, and pay for the new keys then. When this order was added, adding entries took
516 M instead of 414 M, with tuples as keys 416 M instead of 273 M, sessions 362 M
instead of 346 M, and counting 204 M instead of 198 M.

A sorted tree instead of the array was slower for lookups in large maps. Sorting small
maps at iteration, instead of when a key is added, made iteration after a change up to
four times slower.

## Shared wide-map updates

Pinned OTP 28.5.0.8 shares the key tuple for a small exact map update and copies only the affected branch of a wide map's hash trie. It also reuses the whole map for replacement with the identical term. The follow-up measured 162 checksum-verified launches at one CPU while the correctness suite shared the host. In the paired prototype cohort, a shared 66-entry outer map took 32.560 ms on the unchanged native build, 19.529 ms with chunk sharing, and 12.835 ms on precompiled BEAM. The prototype also increased the deep literal workload from 20.536 to 42.334 ms. Its generic entry lookup and indexing added work to the small-map path, so the patch stays isolated. The next experiment can retain direct flat access and introduce sharing inside the indexed representation, then check wide reads, unique writes, insertions, removals, and actor behavior. [Pinned source, prototype, and samples](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-beam-followup/final.md)

The same study reproduced four public compatibility gaps on the integrated emitter and the later clock-arguments candidate. Mixed dot and bracket `put_in/2` and `update_in/2` reject `Access.get_and_update/3`. Runtime key-list `Kernel.put_in/3` and `Kernel.update_in/3` reject their public entry points. All four produce the same updated map on pinned BEAM. [Minimal cases and diagnostics](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-beam-followup/final.md#dynamic-path-coverage)

The indexed-only follow-up measured creation separately from repeated updates. At 66 entries, existing-key replacements on an already-indexed shared map fell from 56.949 to 37.023 ms. A workload that built a new map before each single replacement lost the gain. Wide reads, unique writes, and deep literal updates also regressed. Keeping a direct flat lookup and slot write in the source was insufficient to preserve its measured performance. Both patches remain isolated. [Indexed-only controls and raw data](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-indexed-only/final.md)

The thermostat experiment kept promotion at 17 entries and lowered demotion from 16 to 12 in the same executable. An independent structural test counted 128 versus one representation conversions over 64 oscillations between 16 and 17. The warmed median for 60,000 oscillations fell from 46.259 to 14.729 ms in all nine pairs. Precompiled BEAM took 8.248 ms. When the workload crossed both boundaries and performed 32 updates after each crossing, the native medians overlapped. Retain this policy as an experimental control for a storage layout that passes the small-map, read, and unique-write checks. [Threshold experiment](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-indexed-only/final.md#hysteresis-experiment)

The follow-up kept the ordinary hash index at 17 entries in every mode and moved only the threshold for sharing entry storage. Delaying sharing until 33 entries cut the warmed median for building a 17-entry map and making one shared replacement from 34.027 to 29.328 ms. With promotion fixed at 33, lowering demotion from 32 to 16 cut the 32↔33 oscillation from 83.072 to 16.739 ms and reduced 128 conversions to one over 64 cycles. Both comparisons favored the delay in all nine pairs. At 66 entries, repeated shared replacements favored chunks by 39.900 versus 47.426 ms, while dense storage still favored wide reads and unique updates. The distinct thresholds are experimentally useful. Size alone still fails to select the profitable cases. All 810 launches verified warmup and timed checksums on one pinned CPU with the correctness suite sharing the host. [Reproduction and results](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-indexed-only/promotion-study/reproduce.md) [Sample summary](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-indexed-only/promotion-study/comparison-summary.json)

A reuse sweep charged growth and conversion for each fresh 66-entry map, then made between zero and 64 existing-key replacements from the same shared snapshot. At eight replacements the timings overlapped in both CPU configurations. Sixteen was the first sampled count at which chunks won all nine pairs in both configurations. The one-CPU medians were 83.198 ms with chunks and 87.574 ms with dense storage. The twelve-CPU medians were 83.241 and 88.245 ms. The same executable ran both storage policies. All 432 launches verified warmup and timed checksums, including the precompiled BEAM control. At 64 replacements, BEAM beat both native storage policies. These results give an amortization range for this update pattern. A production policy still needs to identify repeated copying and qualify mixed workloads. [Reuse sweep and reproduction](../local/elixir-stdlib-prerequisites/runtime-performance/map-path-indexed-only/promotion-study/amortization.ZJwFTQ/README.md)

## In-place reuse of uniquely owned values (owner discussion, 2026-12-05)

Improper lists cannot carry a deferred reversal: `[a | b]` is an observable
term that `is_list/1`, `length/1`, patterns, equality, term order, inspection,
and ETF all see. A lazy "reverse of" node is legal because immutable values
make the deferral unobservable, but the first read still walks the whole
singly linked list and every read pays a branch, so it saves little.

The cheaper semantic-preserving gain is in-place reuse when a value's
reference count is one, as in Perceus (Koka), Lean 4, Roc, and Swift:

- Reverse a uniquely owned list spine by flipping its links without allocating.
  Copy from the first shared cell on: every later cell is reachable from
  another owner even when its own count is one.
- Update a uniquely owned tuple or map in place for `put_elem/3` and
  `Map.put/3` instead of copying it.

A hybrid list representation (Bagwell's VList: a list as a view into a shared
buffer that grows at its end) offers cache locality, chunked indexing, and
cheap reversal of unique lists, but prepending onto a shared tail that is not
at the buffer's growth end needs a new chunk, and every list operation pays a
representation check. Like the map representation experiments, it needs matched
benchmarks across workloads before adoption.

## Collecting unreferenced runtime atoms (owner question, 2026-12-06)

BEAM never frees atoms, so `String.to_atom/1` on untrusted input can exhaust the
1,048,576-atom table and stop the node. An LRU window over the table would be
unsafe: evicting a referenced atom breaks identity or leaves a dangling name.
The sound alternative keeps compile-time atoms static and reference-counts
atoms created at run time, with weak entries in the intern table. Interning
still gives one live allocation per name, so equality remains a pointer
comparison; a dead entry is swept, and only live atoms count against the limit.
Observable differences: `to_existing_atom` fails for a runtime atom after its
last reference is gone, and `:erlang.system_info(:atom_count)` reports live
atoms. The cost is an atomic increment when a dynamic atom is copied, which
needs matched benchmarks on atom-heavy workloads.

## Compile-time reclamation policies

The [browser playground](https://pmarreck.github.io/ex_native/#pi)
compiles its GC policy into the downloaded Wasm. Adaptive and Compact
use the same iterative mark-and-compact implementation at different
allocation thresholds. Arena retains terms until exit. See
[the measured comparison](https://github.com/pmarreck/ex_native/blob/044925168811f6b733d6055a29b161d95906f590/README.md#garbage-collection).
The Wasm arena is private to one run. This policy cannot be applied
directly to an actor mailbox or ETS table holding another task's values.

Native and actor executables use Rust ownership. The compiler selects
local or atomic reference counts for shared values. Both existing list
cell implementations use reference counting. An inbox owns queued values
and drops them on close. A live mailbox, ETS entry or closure can keep a
value alive indefinitely.

### Atom lifetime experiment

A standalone Rust experiment compared permanent names with weak interning
using either local or atomic reference counts. This did not change the
compiler. In all three variants a message retained a name until delivery.
The two thread-safe variants also checked shared identity during concurrent
interning. Only permanent interning allowed an existing-atom lookup after
the last dynamic handle was released.

| Storage | Names after churn | Dynamic copy and drop, one CPU | Dynamic copy and drop, 12 CPUs available |
| --- | ---: | ---: | ---: |
| Permanent string reference | 100,002 | 0.50 ns | 0.50 ns |
| Weak table with Rc | 1 | 3.52 ns | 3.53 ns |
| Weak table with Arc | 1 | 9.15 ns | 9.24 ns |

The churn test interned one static name and 100,001 runtime names, then
released all dynamic handles. Counts describe table entries. The CPU
experiment copied an already interned value, read its name length and
dropped the copy, checking the sum for each batch. These are median
thread CPU times over seven batches of 20 million copies after one warmup
on Linux x86-64. Both affinity settings used a single benchmark thread.
The figures exclude interning, contention and final removal. They do not
predict whole-program performance.

A production opt-in would need to preserve the atom's lifetime through
all generated containers and actor transfers. Preserve the permanent
default for compatibility. Compare real atom-heavy applications and
verify how existing-atom lookups behave across compiler optimizations
before exposing an alternative.

### Shared values across actor boundaries

The mailbox test in `tests/m8/actor_ets.rs` gives one shared byte
slice to an actor, an ETS table and a reader. It keeps a weak reference
as a witness. In three runs, each owner is the last to release the slice.
The test verifies the data while the last owner holds it and confirms
that the weak reference cannot retrieve it afterward. The receiver
selects a stop message past the queued value. The test waits for
confirmed exit because a monitor can receive DOWN before all destructors
finish. This measures payload lifetime. It makes no claim about when
the allocator returns pages to the operating system.

The mailbox protocol also builds without generated application types.
GenServer termination reports use the application's error types and
client stack, so both parts live together in `runtime/server_client.rs`.
The independent Erlang functions check compares 43 termination reports
against pinned Elixir at each of one, two and four workers. The separate
mailbox check exercises the protocol without a generated client.

## Unused runtime code

Runtime files enter a generated program as a whole. A last pass
(`emit/prune.rs`) then leaves out the items that nothing mentions:
functions, types, constants, macros and a type's own methods. It starts at
`main` and follows names without scopes, so it can keep too much. An item
that it wrongly left out would fail the Rust build. A trait counts as used
when one of its method names is mentioned, and an impl stays with the types
and traits in its header. Tests that append Rust code to a generated program
need an Elixir program that uses the same runtime functions.
