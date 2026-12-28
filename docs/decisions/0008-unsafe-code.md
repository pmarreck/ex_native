# Unsafe Rust

The compiler and the runtime it emits avoid `unsafe` unless it is
necessary. Two kinds of code need it and keep it:

- Calls into C: PCRE2, `dlopen` and `dlsym`, the float formatter, and
  functions a program declares through the foreign function interface.
  Rust cannot check a C function's contract, so every call is `unsafe`.
  On 2026-12-27 the owner approved extending this exception to
  `Send` and `Sync` for `RegexCode` alone. The
  [PCRE2 threading contract](https://www.pcre.org/current/doc/html/pcre2api.html)
  permits sharing a finished, immutable pattern. Each concurrent match
  needs private match data. The last owner must be able to free the code
  on any worker using the original allocator. For serialized PCRE2
  10.47 patterns, decode one code per call and avoid `pcre2_code_copy`.
  Otherwise separate codes can share character tables whose reference
  count changes without synchronization. Document these guarantees at
  the implementations and revisit them before changing allocation,
  character tables, match contexts or JIT compilation.
- The global allocator. Rust only allows `GlobalAlloc` through an
  `unsafe impl`.

Every other use is a speed-for-safety trade, and is decided with
measurements:

1. Write the safe version first, with comments marking where `unsafe`
   would make it faster and why.
2. Benchmark the safe version, with labeled `rN-abcdef` results.
3. Write the `unsafe` version, with a `SAFETY:` comment on each block
   stating the invariant that makes it sound.
4. Benchmark the `unsafe` version the same way.
5. Keep the safe version unless the `unsafe` one is significantly faster.
   Keep the losing version compiled behind a non-default Cargo feature of
   the generated program, not commented out, so it cannot silently stop
   building. Both versions sit behind the same type, so callers never
   change, and flipping the decision is a one-line edit of the default
   features. The feature's comment explains the compromise and cites both
   measurements, the commit, and the toolchain.
6. Test both. `./test` runs the whole suite under `--prefer-safe` and
   again under `--prefer-unsafe`, the Nix checks and continuous
   integration cover both, and the benchmark harness can run either side,
   so the comparison can be repeated when the compiler, hardware, or
   workload changes. Where Miri is used, it runs against the `unsafe`
   side. `./test` reports each configuration's duration, and labeled
   durations are recorded beside the benchmark results in
   `docs/plan_context/runtime-optimization.md`. Suite time is mostly
   compilation, so the benchmarks remain the measure of runtime speed.

Users choose with two compiler options. `--prefer-safe` selects the safe
version of every such pair and `--prefer-unsafe` the `unsafe` one; without
either, each pair uses the default its measurements chose. The usual
overrides apply, highest first: the command-line option, then the
`EXN_PREFER` environment variable (`safe`, `unsafe`, or `default`), then
the project and global configuration files of
[decision 0009](0009-configuration.md), then each pair's default. An
invalid value at any level is an error rather than ignored. The compiler
keeps one exhaustive list of the pairs, each with its default and feature,
and the suite fails when a runtime feature is missing from that list, so
building the affected checks once with each option covers every
alternative.

The alternatives are mutually exclusive features, which Cargo discourages
for published crates because it unifies features across a dependency
graph. Generated programs are never dependencies of other crates, so the
rule does not apply to them.

Every `unsafe` block, function, and impl carries a `SAFETY:` comment,
including those that call C.


## Measured pairs

- `runtime/list_cell.rs` (2026-11-27): the safe cell is 2.2 times slower on
  the Lists benchmark row (71 to 79 ms against 35) and 1.25 times slower on
  ListOps (65 against 52), so the pooled cell, with a `SAFETY` comment on
  each unsafe block, stays the default and the safe cell is the
  `safe-list-cell` feature. Its unsafe side is to run under Miri
  (docs/plan_context/rust-linting.md).

Once pairs have different defaults, the built-in default is a mix of
safe and unsafe sides, a third configuration beside all-safe and
all-unsafe; the suite runs the default and the all-safe configurations,
and all-unsafe must be added when a pair defaults to safe.
