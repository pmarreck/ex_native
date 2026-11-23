# Compatibility and acceptance

The matrix tracks full requirements and gates. The [M0 qualification report](m0.md) records the linux-amd64 bootstrap evidence for R01, R05, R07, R10, R11, R12, G00, G01, G06, and G07. These rows remain planned pending the corresponding compiler and application checks.

## Requirements

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| R01 | planned | G01 and an Elixir-to-Rust native execution fixture |
| R02 | planned | G03 through the small-integer boundary and into `ibig` |
| R03 | planned | G07 and G08, with native and Tokio actor applications |
| R04 | planned | G08–G10 with deterministic receive, lifecycle, and supervisor fixtures |
| R05 | planned | G07 with reachability controls and an independently inspected package graph |
| R06 | planned | G04–G05 with the required language corpus and comprehension fixtures |
| R07 | planned | G06 with actual `become`, a dispatcher, and measured stack/state bounds |
| R08 | planned | G02 with finite unions, typed dynamic-key maps, and boundary rejection |
| R09 | planned | G01 and source-span, expansion, capability-path, and diagnostic-format cases |
| R10 | planned | G00–G11 through the complete `./test` and an Elixir differential oracle |
| R11 | planned | Deployment independence under G07 and runtime qualification under G08–G10 |
| R12 | planned | G07 and the hello-world graph, features, compile trace, and runtime checks |

## Gates

| ID | Status | Acceptance evidence |
| --- | --- | --- |
| G00 | planned | Locked environment, canonical build, full tests, clean-source rebuild, and version report |
| G01 | planned | Lexical expansion, hygiene, spans, tagged exchange, and compile-failure fixtures |
| G02 | planned | Native representations, unions, maps, checked contracts, and unresolved boundary diagnostics |
| G03 | planned | Integer differential corpus spanning small and arbitrary-precision values |
| G04 | planned | Oracle comparisons for clauses, guards, control, closures, operators, and exceptions |
| G05 | planned | Exhaustive small bit widths, unaligned fields, Unicode, sigils, and regex corpus |
| G06 | planned | Code inspection, bounded stack, ten million transfers, and retained-state measurements |
| G07 | planned | Hello-world oracle bytes, dependency exclusions, runtime independence, pruning, and size |
| G08 | planned | Ordered selective receive, timeout boundaries, lost-wakeup and ordering controls |
| G09 | planned | Actor identities, lifecycle, signals, race tests, and panic isolation |
| G10 | planned | Supervisor strategies, restart policies, ordering, intensity, and escalation |
| G11 | planned | Complete verified matrix, platform qualification, licenses, runnable examples, and review |

## Outside the version-1 subset

The [specification](ExNative-SPEC.md#24-explicit-non-goals-for-version-1) excludes complete Elixir, Erlang, Mix, and OTP compatibility, BEAM execution, distributed Erlang, remote PIDs, code loading and upgrades, transparent NIFs, ports, ETS, process dictionaries, arbitrary Erlang modules or runtime evaluation, universal terms or package translation, automatic preemption, private heaps, alternate backends, and a stable cross-platform C ABI. Reached exclusions will need explicit diagnostics as the relevant compiler surfaces arrive.
