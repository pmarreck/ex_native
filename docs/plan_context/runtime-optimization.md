# Runtime optimization

Owner request, 2026-11-27: raise runtime performance beyond pinned Elixir,
starting with math and binary handling, then list operations and deeply
nested map access and updates. Each change needs matched BEAM benchmarks
and differential correctness evidence.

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
