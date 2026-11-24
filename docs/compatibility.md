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
| G00 | planned | Locked environment, canonical build, full tests, clean-source rebuild, and version report |
| G01 | planned | Lexical expansion, hygiene, spans, tagged exchange, and compile-failure fixtures |
| G02 | verified | Differential checks cover the admitted M2 representations, finite unions, and typed dynamic-key maps. Contract and unresolved-dispatch controls verify diagnostic codes and source locations. |
| G03 | verified | Differential checks cover checked integer and float arithmetic, signed bitwise operations, scalar ordering, structural equality, exact numeric map keys, radix conversions, and error paths. The bounded and arbitrary-precision paths have independent Cargo graph checks. |
| G04 | planned | Native `case` and function clauses check clause order, scalar and binary literals, tuples, list tails, map presence versus `nil`, struct tags, repeated variables, pins, guards, and unmatched-clause errors. The `with` cases cover ordered evaluation, guarded generators, outer-scope `else` pins, failure values, `WithClauseError`, and `MatchError`. The suite checks truthiness, short-circuit evaluation, ordered assignments, rebinding, the value of `=`, and single evaluation through an expanded pipeline. Native `for` supports proper lists, arguments, ranges, fixed- and variable-width binary generators, guarded patterns, filter bindings, stable-type reductions, exact uniqueness, and collection into empty lists, binaries, partial-byte bitstrings, and typed maps. Broader shape refinement, strict boolean operators, closures, cleanup, and custom protocol implementations remain open. [Elixir comprehension tests](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/test/elixir/kernel/comprehension_test.exs) |
| G05 | planned | Integer segment patterns pass 544 differential combinations across widths 0–16, offsets 0–7, both byte orders, and both signedness modes. The corpus includes short input, trailing bits, literal byte prefixes, target-native endianness, and arbitrary-width signed and unsigned fields. Segment sizes can use earlier and pinned bindings in supported guard expressions. Binary and bitstring slices and tails share storage and keep their bit offsets. UTF-8, UTF-16, UTF-32, and 16-, 32-, and 64-bit float patterns cover unaligned fields and invalid input. Runtime integer and slice construction checks sizes, truncates integers to the requested width, and reports invalid sizes and short values. Native binaries preserve arbitrary bytes, distinguish bit and byte sizes, and validate text before `IO.puts`. Float and UTF construction, Unicode adapters, built-in sigils, and regex remain open. A custom macro-defined sigil passes the M1 fixture. [Elixir bit syntax](https://elixir.hexdocs.pm/1.20.5/Kernel.SpecialForms.html#%3C%3C%3E%3E/1) |
| G06 | planned | Code inspection, bounded stack, ten million transfers, and retained-state measurements |
| G07 | planned | Hello-world oracle bytes, dependency exclusions, runtime independence, pruning, and size |
| G08 | planned | Ordered selective receive, timeout boundaries, lost-wakeup and ordering controls |
| G09 | planned | Actor identities, lifecycle, signals, race tests, and panic isolation |
| G10 | planned | Supervisor strategies, restart policies, ordering, intensity, and escalation |
| G11 | planned | Complete verified matrix, platform qualification, licenses, runnable examples, and review |

## Outside the version-1 subset

The [specification](ExNative-SPEC.md#24-explicit-non-goals-for-version-1) excludes complete Elixir, Erlang, Mix, and OTP compatibility, BEAM execution, distributed Erlang, remote PIDs, code loading and upgrades, transparent NIFs, ports, ETS, process dictionaries, arbitrary Erlang modules or runtime evaluation, universal terms or package translation, automatic preemption, private heaps, alternate backends, and a stable cross-platform C ABI. Reached exclusions will need explicit diagnostics as the relevant compiler surfaces arrive.
