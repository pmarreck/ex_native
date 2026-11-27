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
