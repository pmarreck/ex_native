# ExNative: Technical Specification and Implementation-Agent Kickoff

Version: 0.1, implementation contract draft  
Date: November 23, 2026  
Status: specification only; no compiler, runtime, benchmark, or compatibility result is claimed by this document.

## 1. Purpose, intent, and how to use this document

ExNative compiles a statically analyzable subset of ordinary Elixir into Rust and then native machine code. It preserves the source language's useful semantics: immutable values, arbitrary-precision integers, pattern matching, expressive control flow, Unicode text, and bounded-stack tail calls. Programs that need actors use an optional Tokio-backed runtime with selective mailboxes, links, monitors, failure handling, and supervision trees. Programs that do not need actors must not pay for that runtime in their generated dependency graph.

The immediate goal is a small, trustworthy end-to-end compiler, followed by incremental expansion of its verified subset. The ultimate goal is useful native Elixir programs, ranging from tiny command-line utilities to resident actor applications, without requiring BEAM on the deployment machine.

This file is intended to be handed directly to an implementation LLM. Read it completely, inspect the destination repository and its instructions, and begin at milestone M0. Write meaningful failing tests before each behavior change. Continue through actionable work without requiring the owner to approve routine implementation details. Do not mistake this specification for evidence that any feature already works.

### 1.1 Provenance and scope of consolidation

This specification consolidates the design discussion titled **Transcode Elixir AST**, including its final request for a downloadable implementation handoff. It is an engineering specification, not a verbatim transcript. The conversation reader truncated the long original specification during its reachability section. The retrieved requirements are preserved here; detailed build contracts, verification gates, milestone definitions, and other necessary implementation details are completed explicitly in this document. Do not attribute every design detail below to an earlier owner decision.

The original discussion considered more expansive scheduling and memory-management designs. The owner's subsequent scope decision governs: **preemption and private heaps are unnecessary**. Earlier suggestions about reduction budgets, private garbage collectors, a Tokio fork, WebAssembly isolation, million-actor targets, or a complete OTP replacement are not requirements.

The project name is **ExNative**. The executable name is **`exnative`**.

### 1.2 Requirement language and decision authority

- **MUST / MUST NOT** are acceptance requirements for the described feature or milestone.
- **SHOULD** states the default engineering choice. Departures require a recorded reason and equivalent verification.
- **MAY** identifies an optional extension, not unfinished mandatory work.
- **Initial design** identifies a concrete choice supplied by this handoff. Implement it unless evidence warrants an architecture decision record (ADR). Changing it must preserve the hard requirements.
- **Probe required** means a version-dependent assumption must be established with the pinned tools before relying on it.

Honor the owner's current instructions and applicable repository guidance. Record material changes to this contract in an ADR and update the compatibility matrix. Ask for a decision only when a missing choice changes intended behavior, major scope, external commitments, or a mandatory requirement. Do not silently redefine success to match an implementation shortcut.

### 1.3 Hard requirements recovered from the discussion

| ID | Requirement |
| --- | --- |
| R01 | Compile Elixir AST to Rust; Elixir may parse, validate, and expand macros at build time. |
| R02 | Use `ibig` for arbitrary-precision integers, with native small-integer optimization and transparent promotion. |
| R03 | Provide a small `native` target and a Tokio-backed `actor` target. |
| R04 | Implement selective receive, supervision trees, basic actor semantics, and logical failure isolation above Tokio. |
| R05 | Remove unreachable code and unnecessary runtime dependencies before building the generated program. |
| R06 | Support patterns, binary and bitstring patterns, guards, sigils, `with`, pipelines, comprehensions, UTF-8 strings, and charlists in the documented static subset. |
| R07 | Guarantee bounded stack usage for supported tail calls, including mutual recursion; use Rust `become` where eligible. |
| R08 | Require statically representable types; preserve useful typed dynamic-key maps and finite heterogeneous unions. |
| R09 | Produce informative, friendly diagnostics tied to Elixir source. |
| R10 | Use TDD, actual Elixir as a semantic oracle, and blocking verification gates. |
| R11 | Do not require preemption, private heaps, a modified Tokio, or BEAM at application runtime. |
| R12 | A source program that only prints hello world must exclude actor support, Tokio, and bigint support. |

The conversation proposed finite union types as the answer to the owner's typing question. This document adopts that policy. “Typed” does not mean “every map has literal keys” or “every list has one primitive element type.”

## 2. Product boundary and compilation targets

### 2.1 Target A: `native`

Use this target for small executables, command-line tools, synchronous file processors, codecs, and protocol parsers. The initial product is an executable; a public native-library ABI can be added later with explicit export roots.

The generated application MUST have:

- No Tokio, actor scheduler, actor registry, mailbox, or supervisor dependency.
- No Erlang or Elixir runtime requirement.
- Only runtime capabilities reachable from the selected entry point.
- Synchronous adapters for supported output, argument, file, and other ordinary operations.

A reachable actor operation in this target is a compile-time target-capability error. The compiler MUST NOT silently select `actor`, emulate a process incorrectly, or add Tokio.

### 2.2 Target B: `actor`

Use this target for persistent services and concurrent applications. Tokio supplies task execution, timers, and asynchronous I/O. ExNative supplies language process identities, message semantics, actor lifecycle, links, monitors, and supervisors.

The initial design is a standalone application executable containing the reachable actor runtime components. It remains resident while the application's root supervision tree is running. This satisfies the resident-runtime direction without requiring a separate daemon or dynamic code loader.

An external, shared resident host is an optional later deployment mode, not a hidden prerequisite. Before implementing one, specify its artifact format, runtime/compiler version handshake, isolation boundary, message schemas, lifecycle, and failure protocol. It MUST NOT require serializing raw Rust layouts or loading untrusted Rust code through an unspecified ABI.

Both targets share the frontend, native type analysis, intermediate representations, pattern compiler, integer semantics, standard-library adapter definitions, and most optimizations.

### 2.3 Hello-world contract

```elixir
defmodule Hello do
  def main do
    IO.puts("hello world")
  end
end
```

Intended interface:

```sh
exnative build hello.ex --entry Hello.main/0 --target native --release
```

The application prints `hello world` followed by the platform-appropriate output behavior of the pinned adapter, then exits successfully. Test output bytes on each supported platform; do not normalize away incorrect line endings inside the implementation.

Acceptance requires all of the following:

1. The output is a native executable and runs without Elixir, Erlang, or ExNative installed.
2. The emitted program contains only the selected entry point and required output machinery.
3. Its generated manifest and resolved application build graph exclude Tokio, `ibig`, actor crates, regex engines, and Unicode segmentation tables.
4. The generated Rust does not contain unreachable actor or bigint implementation code.
5. The build trace does not compile those excluded crates for this application.
6. A matched handwritten Rust hello world establishes size and startup baselines.

The compiler itself may need dependencies that the generated application does not. Keep compiler and application graphs distinct in reports and tests.

“Extremely tiny” is an objective requiring measurement, not an established byte count. The initial size budget is specified in section 15. Do not claim a universal executable size across operating systems, link modes, and Rust toolchains.

### 2.4 Explicit non-goals for version 1

- Complete Elixir, Erlang, Mix, or OTP compatibility.
- BEAM bytecode execution, distributed Erlang, remote PIDs, hot code loading, or release upgrades.
- Transparent NIFs, ports, full ETS and process dictionary compatibility, or arbitrary Erlang-module support.
- Scheduler reductions, automatic CPU preemption, independent moving garbage collectors, or private heaps.
- Unrestricted runtime evaluation, dynamic module discovery, or a universal `term()` interpreter.
- A universal third-party package translator.
- A Roc, LLVM, WASM, or direct machine-code backend. Keep IR backend-neutral enough to permit later work.
- A cross-platform stable C ABI in the first executable milestone.

These exclusions MUST be documented in the compatibility matrix and diagnosed if reached. They do not permit omitting the explicitly required language families from the version-1 static subset.

## 3. Tools, builds, reproducibility, and project organization

### 3.1 Build contract

Nix is the repository development and verification boundary. `nix build` is canonical for building ExNative from this checkout. Provide a complete `./test` entry point and a Nix check derivation for the required checks. Internal tools use the pinned development environment.

The delivered `exn` is usable on a host with Nix and its store absent. That includes `exn build` and `exn run`, which invoke the pinned Elixir frontend and Rust toolchain through portable build inputs. Every generated executable uses a platform-appropriate deployment contract that works without Nix. See the [portable tooling decision](decisions/0005-portable-tooling.md).

The repository SHOULD contain:

```text
flake.nix
flake.lock
rust-toolchain.toml
Cargo.toml
Cargo.lock
test
AGENTS.md
PLAN.md
docs/architecture.md
docs/compatibility.md
docs/decisions/
crates/exnative-cli/
crates/exnative-ir/
crates/exnative-analysis/
crates/exnative-codegen-rust/
crates/exnative-runtime-core/
crates/exnative-runtime-int/
crates/exnative-runtime-actors/
frontend/
adapters/
tests/fixtures/
tests/differential/
tests/compile-fail/
tests/runtime/
tests/pruning/
tests/tail-calls/
benchmarks/
```

This is an initial organization, not an instruction to create empty scaffolding for every eventual component. Preserve dependency boundaries even if early crates are combined. The actor crate MUST NOT become an unconditional dependency of the generated core runtime. The bigint crate MUST be independently omittable.

Before editing an existing repository, inspect its instructions, branch, worktrees, status, plans, tests, and architectural decisions. Preserve unrelated changes. Use branch `yolo` for a genuinely new project unless owner or repository instructions say otherwise; preserve a fork's upstream primary branch. Never erase history or overwrite an existing project to match this suggested layout.

Portable command names use hyphens. Platform identifiers use `linux|macos|mswin` and `amd64|arm64`, combined as `PF=<OS>-<ARCH>`. Packaged platform executables belong in `bin/<PF>/`; portable launchers may live in `bin/`.

### 3.2 Version and target manifest

M0 MUST choose and pin an actual compatible set of:

- Nix inputs, Rust toolchain date and exact compiler version, Cargo dependencies, Elixir version, and OTP version.
- Host and output target triples, linker, link mode, optimization profile, and panic strategy.
- Frontend protocol version, adapter registry version, Unicode data version, and any regex engine/version.

Do not write `nightly` or `latest` as a reproducible pin. The exact successful `become` probe, target triple, flags, and result belong in the evidence for the chosen toolchain. Documentation availability is not a successful compiler probe.

Use Elixir 1.20.x as the initial reference family considered in the discussion. Select the exact patch and compatible OTP in M0. Documentation inspected for this handoff includes Elixir 1.20.4; that is not a claim that a complete build with it has been tested.

Initial verification platform: `linux-amd64` through Nix. Other platforms MUST be reported as verified only after their own build and runtime gates pass. Keep endian, path, output, and integer-width assumptions explicit so future `macos`, `mswin`, and `arm64` ports remain possible.

Delivery targets for `exn` are `macos-arm64`, `linux-arm64`, `linux-amd64`, and WebAssembly, with `mswin-arm64` and `mswin-amd64` desired as the toolchain and native verification permit. The application target matrix should cover those same native platforms and WebAssembly. The WebAssembly execution environment needs a target-specific contract for toolchain access, I/O, and actor scheduling.

### 3.3 CLI contract

The following commands are the intended version-1 interface. Implement incrementally and diagnose unimplemented commands honestly:

```sh
exnative check app.ex --entry App.main/0 --target native
exnative build app.ex --entry App.main/0 --target native --release
exnative build service.ex --entry Service.main/0 --target actor --release
exnative emit-rust app.ex --entry App.main/0 --target native --out-dir generated
exnative explain-reachability app.ex --entry App.main/0 --target native
exnative version --verbose
```

`check` runs frontend validation, type/effect analysis, adapter resolution, and target checks without producing an executable. `emit-rust` writes a complete, inspectable Cargo project with source mappings and a capability report. `build` uses the pinned build machinery to produce an application. Avoid recursively invoking Nix from an already executing Nix derivation; separate orchestration from the in-environment compiler operation.

Required options include explicit entry point, target, output location, diagnostic format (`human|json`), and release/debug profile. Support repeatable source inputs or a manifest for multi-module applications before cross-module milestones. Never infer public exports as application roots just because they use `def`.

Build commands return zero only after the requested artifact exists and the requested compilation succeeded. Initial exit classes: `0` success, `1` source/build error, `2` invocation/configuration error, and a distinct documented internal-compiler-error status. Do not turn an internal failure into an unsupported-feature diagnostic.

## 4. Frontend: authoritative Elixir, explicit native boundary

### 4.1 Responsibilities

Use the actual pinned Elixir compiler for source parsing, source-language validation, lexical resolution, and supported macro expansion. Do not write an approximate Elixir parser in Rust.

The frontend MUST retain:

- Module/function/arity identity; public versus private visibility.
- Aliases, imports, requires, module attributes, default arguments, and generated wrappers.
- Lexical environments and hygienic variable identity, including macro-generated variables.
- Original source spans, available token/end metadata, and macro expansion provenance.
- Clause order, guards, binary segment specifications, and source exception contexts.

`Macro.expand/2` repeatedly expands the supplied node, not the entire tree with a reconstructed lexical environment. A generic prewalk that expands every node in one fixed environment is not an acceptable full frontend. Use a version-pinned, tested capture/expansion integration; if internal Elixir compiler APIs are necessary, isolate them behind one adapter and test against the pinned version. See the [Macro API](https://elixir.hexdocs.pm/1.20.4/Macro.html).

M0/M1 MUST prototype the capture strategy and prove it on nested aliases/imports, custom macros, module attributes, hygienic bindings, generated definitions, and default arguments. A parser-only demonstration does not discharge this gate.

### 4.2 Macro policy

Build-time macros are executable build inputs. They may use BEAM-only facilities during compilation, but the resulting runtime expressions must be supported by ExNative. Never include macro implementation dependencies in the application graph solely because expansion used them.

Do not serialize BEAM PIDs, references, compiled regex handles, functions, or other opaque VM resources as native constants. Reconstruct supported portable values or issue an error identifying the expansion and unsupported value.

Restrict or record ambient filesystem, environment, clock, randomness, and network dependencies of macros. Reproducible builds must declare such inputs or reject the affected reproducibility claim. Do not advertise the frontend as a sandbox for untrusted macros.

Preserve both the call-site and expansion definition locations when available. A reachable unsupported macro expansion must explain which expanded operation fails. A rejected reachable feature must not become a Rust compiler error several phases later.

### 4.3 Frontend exchange format

Initial design: a versioned, length-framed tagged data protocol between the Elixir helper and Rust compiler. A tagged JSON encoding is acceptable for the first version if it preserves all required distinctions.

It MUST distinguish atoms from strings, tuples from lists, proper from improper lists, binaries from bitstrings, and exact integers from floats. Encode arbitrary integers without a JSON-number precision limit. Encode bytes without UTF-8 assumptions. Nodes carry stable node IDs and span references. Diagnostics travel on a structured channel; ordinary build output must not corrupt the protocol.

Reject unknown protocol versions and node variants. Bound lengths, nesting, and allocations when decoding, with useful resource-limit diagnostics. Do not use printed `inspect` output as a machine protocol. Cache keys include source and dependency hashes, tool versions, compile-time inputs, target configuration, and protocol version.

### 4.4 Reachable versus unreachable unsupported code

Elixir syntax and mandatory source validation still apply to all submitted source. ExNative runtime lowering may omit a valid but unreachable function containing an otherwise unsupported runtime operation.

Therefore distinguish:

1. Invalid source: reject independently of runtime reachability.
2. A valid unreachable runtime construct: retain enough structural information for analysis, then prune without compiling its native implementation.
3. A reachable unsupported runtime construct: reject with a path from an entry root.
4. A macro/build-time effect: handle during the frontend phase according to build policy, even if its resulting runtime definition is later unused.

Do not reject a hello-world application merely because an unrelated, valid function uses actors. Do not suppress syntax errors by calling the affected code dead.

## 5. Compiler phases and IR contracts

### 5.1 Required pipeline

```text
source and declared build inputs
  -> pinned Elixir parse / validate / lexical expansion
  -> normalized high-level IR
  -> root discovery and conservative call-target discovery
  -> native type inference, effects, and specialization
  -> fixed point of dispatch discovery and reachability
  -> typed control-flow IR and pattern decision graphs
  -> mandatory tail-call / suspension lowering
  -> capability closure and runtime selection
  -> pruned Rust program and minimal Cargo manifest
  -> pinned Rust compilation through Nix
  -> artifact, source map, dependency report, and build evidence
```

Analyses may iterate; do not pretend every phase can run once in a simple line. Types can expose new protocol or closure targets, and new targets can expose types and capabilities.

### 5.2 High-level and lowered IR

High-level IR retains semantic constructs for functions, closures, ordered clauses, guards, `case`, `with`, comprehensions, bitstrings, exceptions, and actor operations. Normalize variable rebinding into unique binding IDs while preserving Elixir scopes and pinning. Do not use source variable names as unique identities.

Lowered IR makes evaluation, branching, cleanup, error propagation, suspension, and tail transfer explicit. It SHOULD use basic blocks and typed values with explicit merge operations. Rust syntax must not be the only representation of control flow.

Each relevant node carries:

- Stable identity, original span, and expansion provenance.
- Inferred native type and representation, with reasons for unresolved types.
- Effects and required capabilities.
- Resolved or bounded call targets.
- Match/guard failure versus exception behavior.
- Tail-position and suspension information.

Function identity includes module, name, arity, and specialization identity. Preserve enough source identity in generated names and source maps to diagnose native compiler failures.

### 5.3 Effects and invariants

Track at least output/I/O, actor operations, suspension, source exceptions, native foreign calls, and resource cleanup. Track allocation and expensive runtime facilities where useful for optimization and reports. A pure annotation is a checked fact, not a license to ignore an effectful adapter.

Every pass MUST validate its input/output invariants. Unknown node variants, missing runtime adapter coverage, unresolved reachable dispatch, illegal guard operations, and unlowered actor suspension MUST fail before Rust emission.

Use exhaustive variants and mechanically discovered registries. Each supported operation must declare its type rule, effect rule, lowering, runtime requirements, diagnostic behavior, and tests. A new operation missing one of those declarations must fail a check rather than quietly becoming a default case.

Bound specialization and analysis work. If recursive polymorphism or type growth prevents convergence, produce a diagnostic explaining the cycle and how to constrain it. A limit must not silently widen to a universal dynamic interpreter or abandon pruning.

## 6. Native type policy

### 6.1 Relationship to Elixir's evolving type system

Elixir 1.20 introduced inference and gradual checking throughout language constructs. Its `dynamic()` can retain and narrow information; absence of a warning is not a proof that every runtime operation is safe. The release described user-facing type signatures as future work. This handoff does not assume a stable API exporting a complete native-ready type graph. See the [Elixir 1.20 release](https://elixir-lang.org/blog/2026/06/03/elixir-v1-20-0-released/).

ExNative MUST perform its own closed-world native analysis. It may consume useful frontend facts through a tested version-specific adapter. Existing `@spec` declarations are distinct from the newer set-theoretic type work; treating a typespec as an unchecked optimization guarantee is unsound. See the [typespec reference](https://elixir.hexdocs.pm/1.20.4/typespecs.html).

Use `@spec` as supported boundary constraints and documentation, validate their consistency with analyzed code, and diagnose unsupported typespec forms. Do not invent a second source annotation language before establishing that inference plus existing specifications are insufficient. An optional compiler-side entry contract can describe external input types without pretending to be an Elixir-native signature feature.

### 6.2 What “statically representable” means

Every reachable runtime value must have a known representation or a finite set of alternatives with known representations. This describes type shape, not a finite set of possible values. Arbitrarily large integers, variable-length binaries, recursive lists, and dynamic maps with known key/value domains are permitted.

Required type families include:

- Integers, floats, atoms, booleans, and `nil`.
- Fixed-shape tuples and finite tagged unions.
- Proper lists, supported typed improper lists, binaries, and bitstrings.
- Closed maps, known optional fields, typed dynamic-key maps, and structs.
- Supported recursive algebraic shapes with explicit indirection.
- Typed closures with a finite set of implementation targets at each dispatch site.
- Actor PIDs, references, and message schemas in the actor target.

For an unresolved `term()` or unconstrained `dynamic()` crossing a reachable native boundary, report the source, missing information, and a remedy. Do not silently generate a universal term enum carrying every runtime subsystem.

Finite heterogeneous lists are supported. For example:

```elixir
[{:ok, 42}, {:error, "invalid"}]
```

can use a list whose element type is a generated `Ok(Int) | Error(Binary)` union. Likewise, a map from runtime binary keys to integers is representable without knowing the keys at compile time.

### 6.3 Initial representation choices

| Source type | Initial representation and required qualification |
| --- | --- |
| General integer | `Int` with small and `ibig::IBig` cases. |
| Proven bounded integer | A sufficient native width, justified by range analysis. |
| Float | `f64` with source-compatible checked operations. |
| Finite atom domain | Compact generated enum or atom ID plus name metadata when reachable. |
| Boolean / `nil` | Specialized representation allowed while retaining their atom semantics at joins. |
| Tuple | Rust tuple or generated product type. |
| Closed map | Generated record plus explicit presence information where needed. |
| Typed dynamic-key map | Immutable typed associative structure with source-compatible keys. |
| Struct | Generated product with source struct identity and defaults. |
| List | Persistent cons structure; proven-safe specialized storage may be substituted. |
| Finite union | Generated Rust enum, sharing equivalent alternatives when sound. |
| Binary | Immutable bytes with owned/shared backing and checked views. |
| Bitstring | Backing bytes, bit offset, and exact bit length. |
| String | Binary representation, validated text views when an operation needs them. |
| Charlist | Integer list; a codepoint specialization is allowed with proof. |
| Function | Direct function, closure environment, or finite defunctionalized union. |
| PID / reference | Runtime-scoped logical identity; typed message handle where statically known. |

The implementation MUST preserve equality and type predicates across specialized representations. `true` cannot become unrelated to the atom `:true` at a union boundary. Internal integer promotion cannot change key identity or equality.

### 6.4 Maps, lists, and specialization obligations

A closed-record optimization must preserve distinction between an absent key and a present key whose value is `nil`. A map pattern describes required entries, not necessarily the whole map. Updates requiring an existing key must preserve failure when the key is absent. Map keys use exact equality, so `1` and `1.0` cannot collapse into one key. See [Map](https://elixir.hexdocs.pm/1.20.4/Map.html).

Do not impose iteration order beyond the source API's guarantees. Where an operation makes an implementation-dependent order observable, document its compatibility boundary and avoid an oracle that compares arbitrary printed map order.

Lists are immutable cons lists. Prepend, head/tail access, structural matching, sharing, and ordering must remain correct. A vector optimization needs a semantic argument and performance evidence; translating every cons operation into whole-vector copying is unacceptable. Typed improper tails must be represented or precisely rejected while that subfeature remains incomplete.

Avoid recursive destruction, equality, or formatting routines that overflow the native stack on long lists produced by otherwise stack-safe programs. Test cleanup as well as construction. Reference-counting implementation details must not create actor/runtime ownership cycles that leak dead processes.

Protocol dispatch is allowed when the possible implementation set is finite and known. Include only reachable implementations, including those introduced by interpolation, `Enumerable`, or `Collectable`. An open protocol dispatch site must request a usable contract or fail clearly.

## 7. Integer, numeric, equality, and ordering semantics

### 7.1 Small integers and `ibig`

Use `ibig` as the arbitrary-precision backend. It provides signed `IBig` and unsigned `UBig` types in Rust. Pin the crate and select only necessary features; do not accept default random-number or serialization dependencies without need. See the [ibig documentation](https://docs.rs/ibig/latest/ibig/).

Conceptual representation, not a finalized layout:

```rust
enum Int {
    Small(i64),
    Big(ibig::IBig),
}
```

Measure enum size, alignment, allocation behavior, clone cost, and small-operation throughput before adopting an optimized physical layout. Do not reproduce BEAM's exact tagged-word limit. The observable contract is integer values and arithmetic, not BEAM's internal object representation.

Requirements:

1. Small addition, subtraction, and multiplication use checked native operations.
2. Overflow promotes before losing information; release mode must never wrap silently.
3. Big results SHOULD normalize back to `Small` when they fit; equality, hashing, and formatting are independent of normalization.
4. Unary negation, absolute value, and `MIN / -1` must handle the signed native boundary through promotion.
5. Division by zero and invalid numeric operations produce source-language failures, not accidental Rust panics.
6. General integer input or unbounded arithmetic retains bigint capability unless a sound proof removes it.
7. A reachable constant larger than the selected native representation retains a suitable representation even if no arithmetic occurs.

Range analysis may use native `i64`, `u64`, `i128`, or another sufficient width where every intermediate is proven safe. It MUST include intermediate arithmetic, shifts, conversion, and binary construction. A typespec saying `integer()` is not a bounded-range proof.

### 7.2 Semantic compatibility table

| Operation | Required behavior / test obligation |
| --- | --- |
| `+`, `-`, `*` on integers | Exact, with promotion and no machine-width wrap. |
| `div/2` | Integer quotient truncated toward zero; exercise all sign combinations. |
| `rem/2` | Remainder consistent with truncating division; distinguish from modulo. |
| `Integer.floor_div/2`, `Integer.mod/2` | Their own source behavior, including negative operands. |
| `/` | Source floating division, not integer division; check errors and overflow behavior against Elixir. |
| Integer/float comparison | Source numeric comparison, including integers beyond exact `f64` precision. |
| `==` versus `===` | Numeric-coercing equality versus exact type-sensitive equality. |
| Bitwise operations | Integer semantics including negative values and signed shift counts. |
| Integer-to-bitstring construction | Source width/truncation/signedness behavior, not a blanket range rejection. |
| Parse/format | Exact values, radix validation, and source-compatible failures for supported APIs. |

The [Integer API](https://elixir.hexdocs.pm/1.20.4/Integer.html), [Bitwise API](https://elixir.hexdocs.pm/1.20.4/Bitwise.html), and pinned Elixir executable are the semantic references for these adapters. Do not assume the bigint library's division, remainder, shift, or negative-bitwise traits are drop-in equivalents. Write adapter tests first and implement any semantic correction in one place.

Model negative bitwise operations as the source's unbounded signed integer operations. Do not reinterpret a negative value as an arbitrary finite-width unsigned buffer. Extreme shifts may hit explicit resource limits, but limits must be diagnosed rather than silently changing results.

### 7.3 Floats and term semantics

Do not expose Rust `NaN`/infinity results where the source raises an arithmetic error. Preserve supported float conversion and formatting behavior. Test signed zero, subnormals, and large mixed integer/float comparisons without first rounding both sides to `f64`.

Version 1 MUST define equality for every admitted type, including nested structures, binaries/bitstrings, and numeric alternatives. Ordered comparisons across admitted types require source-compatible term ordering or a precise documented rejection while that subfeature is incomplete. Rust enum discriminants and derived `Ord` are not the language's term ordering.

Map-key hashing MUST be consistent with exact key equality, including normalized and nonnormalized integer representations. Unsupported floating edge cases must be constrained at their creation boundary rather than allowed to corrupt map behavior later.

## 8. Required source-language subset

All families below are required before claiming version-1 language completeness within the static subset. Early milestones may support fewer operations, but must publish that status and reject reached unsupported cases. “It expands as a macro” does not prove its expansion or runtime dependencies are implemented.

### 8.1 Definitions, calls, and control flow

Required:

- Modules, public/private functions, multiple ordered clauses, default-argument wrappers, and cross-module calls.
- Bindings and rebinding, anonymous functions, captures, lexical closure environments, and bounded higher-order dispatch.
- Tuples, lists, maps, structs, literals, and the supported operators on those values.
- `case`, `cond`, `if`, `unless`, `with`, pipelines, and comprehensions.
- Direct recursion, mutual recursion, and eligible indirect tail calls.
- Supported `raise`, `try/rescue/catch/else/after`, `throw`, and exit behavior, using explicit error/control effects.

ExNative checks application source before expansion. Require an explicit
`else` in `if`, `unless`, and `with`, and an unguarded final `_ -> ...`
clause in `case`. The syntactic requirement applies even to exhaustive
patterns. Only `EXN_ALLOW_MISSING_ELSE=1` opts out. Keep raw parser
comparisons, dependency code, and branches generated by expansion outside
this check. Preserve Elixir's evaluation and failure behavior for accepted code.

Retain source evaluation and effect order. Make argument and intermediate evaluation explicit in IR. Do not reorder I/O, exceptions, message sends, or macro-visible build effects in the name of optimization. Where the source does not guarantee an order, do not promise stronger cross-runtime equivalence based on one observed run.

Only `false` and `nil` are falsey. Preserve the distinctions between strict boolean operators and truthiness operators, including short circuiting and operand-return behavior. Unsupported operators must not fall through to Rust equivalents with different semantics. The [Kernel reference](https://elixir.hexdocs.pm/1.20.4/Kernel.html) describes these source operations.

### 8.2 Pattern matching and guards

Compile patterns into shared decision graphs while preserving ordered-clause behavior. Support literal and variable patterns, wildcards, repeated variables, pins, nested tuple/list/map/struct patterns, list heads/tails, binary/bitstring patterns, and guards.

Bindings from a candidate match are provisional until the full pattern and guard succeed. A failed candidate must not leak bindings or mutate a source value. Failed function-clause matching, failed standalone `=`, and failed `case` matching have different source error contexts; preserve those distinctions.

Guard expressions use the pinned language's allowed operations. A source-defined guard failure must fail the guard, not crash the program; ordinary expression evaluation of the same operation may raise. Guard success requires the source-defined truth result. Preserve conjunction/disjunction and guard-sequence behavior. See [patterns and guards](https://elixir.hexdocs.pm/1.20.4/patterns-and-guards.html).

Initial implementation SHOULD share extraction work across clauses only when it cannot change failure behavior or observable work. Bounds checks are not optional merely because an earlier pattern looked similar.

### 8.3 `with` and pipelines

`with` lowering MUST distinguish `<-` from `=`. A nonmatching `<-` short-circuits with its original nonmatching value, or dispatches to `else`. An unsuccessful `=` raises. `else` sees the failure value and its own lexical environment; it does not inherit successful-generator bindings. No matching `else` clause produces the proper source exception. Do not flatten this into a generic Rust `Result` chain that loses non-error failure values.

Pipelines insert the left result into the source-defined argument position and evaluate it once. Resolve macro pipelines in the authoritative frontend or retain sufficient source semantics in normalization. Never duplicate a left expression while formatting generated Rust. See the [special forms reference](https://elixir.hexdocs.pm/1.20.4/Kernel.SpecialForms.html) and [Kernel pipeline operator](https://elixir.hexdocs.pm/1.20.4/Kernel.html#%7C%3E/2).

### 8.4 Comprehensions

Support list/range generators, binary generators, nested generators, pattern filtering, guards, ordinary filters, and deterministic result order where guaranteed by the input. Pattern mismatch skips a generator item rather than raising a match error.

Version-1 supported options include `into:`, `uniq:`, and `reduce:` for declared finite implementations of the required protocols. Implement list, binary, and typed-map collection cases. A custom `Enumerable` or `Collectable` is supported when its implementation resolves to supported, reachable code. Document incomplete protocol cases instead of labeling all comprehensions unsupported.

Test generator/filter effect order, empty inputs, multiple accumulator clauses, and binary-generator leftovers against the oracle. See [Comprehensions](https://elixir.hexdocs.pm/1.20.4/comprehensions.html).

### 8.5 Binary and bitstring subsystem

This is a compiler subsystem with its own typed IR and tests. A binary has a bit length divisible by eight; a bitstring may have any bit length. A binary view may still start at an unaligned position in its underlying storage. Never force every bitstring into a Rust `String` or assume a view begins at byte offset zero.

Represent backing storage, starting bit offset, and exact bit length. Every segment records type, size expression, unit, signedness, endianness, and source span. Support integer, float, binary/bytes, bitstring/bits, and UTF segments in the forms accepted by the pinned Elixir version.

Required implementation properties:

- Checked size arithmetic and bounds checks before extracting or writing bits.
- Correct behavior for zero-width, unaligned, cross-byte, dynamic-size, and trailing segments.
- Segment-size expressions can use earlier permitted bindings without evaluating forbidden source expressions.
- Signed and unsigned extraction, big/little/native endian, and supported float widths follow the source.
- UTF-8/16/32 decoding validates source-appropriate scalar and encoding constraints.
- Failed matching advances to the next clause; invalid construction raises the appropriate failure.
- Construction overflow/truncation is tested separately from extraction and numeric conversion.
- Invalid/unsupported modifiers are diagnosed at the modifier span.
- `native` endianness refers to the application target, not accidentally to the build host.

Do not transplant opaque BEAM binary objects. Checked byte-slice fast paths MAY replace general bit operations when alignment and size are proven. Any unsafe extraction optimization requires a documented invariant and an independent bounds check strategy.

Use the [Erlang bit syntax reference](https://www.erlang.org/doc/system/bit_syntax.html) for segment concepts and pinned Elixir for exact Elixir syntax and failures. Require exhaustive small-width tests and round-trip tests in addition to examples.

### 8.6 Binaries, strings, charlists, and Unicode

Keep arbitrary binaries valid even if their bytes are invalid UTF-8. A string operation requests the appropriate validated text behavior. A charlist is an integer list, not a UTF-8 byte buffer. See [Binaries, strings, and charlists](https://elixir.hexdocs.pm/1.20.4/binaries-strings-and-charlists.html).

Distinguish bytes, Unicode codepoints, and grapheme clusters in types, adapter names, implementation, and tests. `byte_size`, bit size, grapheme length, and list length are not interchangeable. Test combining marks, multicodepoint emoji, empty strings, invalid UTF-8, embedded NUL, and non-ASCII charlist conversion.

Interpolation dispatches through the supported, closed `String.Chars` implementation set. A binary-only output operation must not pull in grapheme tables. Unicode tables and segmentation code are capability-selected. The inspected Elixir 1.20.4 [String documentation](https://elixir.hexdocs.pm/1.20.4/String.html) specifies Unicode 17.0.0; pin the application implementation to the chosen oracle's behavior and data version.

When exposing bytes to C, use pointer plus length. Embedded NUL is ordinary data; a NUL-terminated C string is a different interface.

### 8.7 Sigils, regexes, and portable literals

Support built-in string, charlist, word-list, regex, and date/time sigil families, including appropriate raw/capitalized forms and interpolation rules. Expand custom sigils using the frontend when they yield supported expressions and portable values. See [Sigils](https://elixir.hexdocs.pm/1.20.4/sigils.html).

Compile-time expansion may eliminate a sigil's runtime dependencies, but do not assume an already compiled BEAM regex is portable. Recreate a native regex from source/options using the selected adapter.

Elixir's [Regex module](https://elixir.hexdocs.pm/1.20.4/Regex.html) uses PCRE through Erlang `:re`. A different Rust regex engine must not silently reinterpret accepted patterns, captures, Unicode classes, replacement rules, or options. Initial design: choose a compatible optional PCRE-family backend in an ADR after checking licensing, build support, and the oracle corpus. A deliberately narrower backend must reject unsupported syntax/options precisely and cannot claim full regex compatibility. Regex support is excluded from programs that do not reach it.

Calendar sigils must preserve portable calendar/type data. A syntactically accepted custom calendar still needs a statically closed implementation set for its runtime operations.

### 8.8 Standard-library and foreign-call policy

Maintain an explicit adapter registry keyed by module/function/arity and relevant specialization. Begin with `IO.puts`, integer/bitwise primitives, tuple/list/map operations, required `Enum`/`String` operations, and the actor primitives in this specification. Translate compatible library source when feasible; implement semantic adapters where the library reaches Erlang runtime internals.

Do not claim all of `Enum`, `String`, `Process`, or `Supervisor` works because one function does. The compatibility matrix lists individual APIs, options, admitted types, target restrictions, oracle tests, and milestone state.

Foreign Rust/C calls require declared types, effects, error behavior, ownership, and capability dependencies. They do not inherit bounded-stack, isolation, cancellation, or Unicode guarantees automatically. An optional future FFI must not allow mutable foreign pointers to bypass actor immutability under a claim of source compatibility.

## 9. Guaranteed tail calls, including `become`

### 9.1 Semantic guarantee

Tail-call lowering is mandatory compiler work. Do not rely on LLVM heuristics or an ordinary Rust `return callee(...)` for bounded stack usage. A supported source-eligible tail-call cycle MUST run with stack usage bounded independently of the number of transfers.

This guarantee applies to eligible tail positions. It does not claim constant memory for programs that accumulate data or continuations, nor constant stack for ordinary non-tail recursion. Pending source cleanup or handlers must be modeled before determining eligibility.

### 9.2 Required lowering strategy

1. Determine tail positions after normalization and exception/control-flow analysis.
2. Discover strongly connected components (SCCs) of the resolved call graph.
3. Lower direct self-tail recursion into loops where possible.
4. Use Rust `become` for compatible synchronous tail transfers on the pinned supporting toolchain.
5. Lower incompatible mutual-recursion groups to a generated dispatcher/state enum or explicit trampoline with bounded stack.
6. Defunctionalize eligible finite dynamic call sets or route them through a compatible dispatcher.
7. Lower suspending actor cycles into explicit resumable states before generating async Rust.
8. Reject any remaining supported-source tail shape for which the backend cannot honor the guarantee. Do not emit silent stack growth.

The fallback is a correctness mechanism, not permission to omit the requested `become` backend. Version 1 MUST demonstrate real `become` emission for an eligible mutual-recursion fixture and a tested dispatcher fallback for an ineligible fixture. A stable-Rust backend using dispatchers is an optional additional output profile.

### 9.3 Rust feature constraints

At the time of this handoff, Rust documents `explicit_tail_calls` as incomplete. The documented requirements include compatible ABI, argument types, and return type; restrictions on variadic functions, caller tracking, and closures also apply. `become` changes local drop ordering. Confirm the precise restrictions on the pinned compiler, not only a floating documentation page. See the [Rust `become` documentation](https://doc.rust-lang.org/std/keyword.become.html) and [unstable feature entry](https://doc.rust-lang.org/unstable-book/language-features/explicit-tail-calls.html).

Illustrative shape, to be compiled and tested in M0:

```rust
#![feature(explicit_tail_calls)]
#![expect(incomplete_features)]

fn even(n: u64) -> bool {
    if n == 0 { true } else { become odd(n - 1); }
}

fn odd(n: u64) -> bool {
    if n == 0 { false } else { become even(n - 1); }
}
```

Do not make return-type unification, hidden error parameters, closure environments, `#[track_caller]`, or instrumentation invalidate the chosen tail-call mechanism. Where a uniform calling convention is useful, document its cost and generate wrappers only for reachable functions.

Evaluate source arguments and effects in the proper order before releasing caller-owned resources or transitioning state. Preserve values needed by the callee. In particular, a dropped temporary must not invalidate a borrowed argument. Prefer owned state transitions where native lifetimes otherwise obstruct correct lowering.

### 9.4 Exceptions, async, and resource cleanup

Classify tail positions through `case`, `with`, guards, and expanded macros. A call with required work after it is not automatically a tail call. `after` cleanup, active exception contexts, and foreign-resource lifetimes must be explicit in IR. Do not eliminate a source handler or change the timing of a source-visible cleanup to force `become` eligibility.

An `async fn` that recursively calls another suspending function can create recursive future types or accumulate boxed frames. Boxing alone does not establish tail-call semantics. Tail-call and continuation lowering MUST precede final future generation.

An actor waiting in `receive` stores the program counter, live locals, pending handler/cleanup context, and mailbox cursor as necessary. After a tail transition, obsolete state is released. Repeated receives and mutual handler transitions MUST NOT create a chain of nested futures or retained continuation boxes.

### 9.5 Acceptance evidence

Run direct, mutual, cross-module, finite-closure-dispatch, and suspending-actor loops for at least ten million transfers in both a suitable debug profile and release profile. Use runtime-supplied inputs and observable checksums so constant folding cannot erase the work.

Run synchronous fixtures in child processes with a deliberately small usable thread stack, initially 256 KiB where supported. Include a non-tail-recursive negative-control fixture showing the harness detects stack exhaustion or measured growth; keep it isolated from the test runner. Instrument stack bounds where practical and supplement the runtime evidence with emitted-IR/Rust checks. A process merely surviving on the default large stack is insufficient evidence.

For suspending actors, measure retained state and allocation growth as iterations increase, in addition to stack behavior. Include owned binaries/lists and cleanup paths. Verify that stack safety was not purchased by leaking one allocation per call.

## 10. Actor runtime architecture

### 10.1 Separation from Tokio

The optional actor runtime is a library above unmodified Tokio. Tokio tasks are cooperatively scheduled; tasks, channels, timers, cancellation, and joins do not by themselves implement Elixir processes. See [Tokio tasks](https://docs.rs/tokio/latest/tokio/task/).

ExNative's actor runtime owns:

- Logical PID/reference allocation and process lifecycle.
- User mailboxes, system signals, and selective matching.
- Link/monitor state, process registration, and exit propagation.
- Supervisor state machines and restart accounting.
- Actor-local immutable state and resource reclamation.
- Runtime shutdown and diagnostic reporting.

Initial design: an actor task exclusively owns its user state and receive scan state; a small process-control record exposes safe send/signal operations. Runtime tables may use internal synchronization. Never hold a global registry lock while evaluating source code, awaiting, starting children, or scanning a mailbox.

### 10.2 Actor identity, typing, and messages

Use a logical identity that includes runtime identity plus a nonreused process identifier or generation. Reusing an allocation slot must not make an old PID identify a restarted actor. References, including monitor and request references, must not collide within their stated runtime lifetime. Detect exhaustion instead of wrapping into live identifiers.

Generated PIDs MAY use typed message handles, but they remain source PIDs for equality, identity predicates, and permitted storage. Infer each actor's message union from the closed program, including reply destinations and system notifications. Message union discovery may require a fixed point. A PID escaping to an unconstrained foreign boundary requires an explicit supported schema or a compile-time error.

Sending a value must leave the sender's logical value available according to source immutability. Implement cloning, persistent sharing, or proven last-use moves. Reference-counted backing storage may be shared only without source-observable mutation. `Send` alone is not a proof of actor isolation.

Cycles among actors are ordinary values of PID identity, not strong ownership edges retaining every actor task. Process and mailbox ownership must allow cleanup after death even when other actors retain stale PIDs.

### 10.3 Required source-facing operations

Version-1 actor coverage includes:

- `spawn/1`, statically resolvable `spawn/3`, `spawn_link`, and `spawn_monitor` forms.
- `self/0`, `send/2`, and `receive` with optional `after`.
- `Process.link`, `unlink`, `monitor`, `demonitor`, supported `exit` and trap-exit behavior.
- `make_ref/0`, supported `Process.alive?`, local registration, unregistering, and lookup.
- Timed send and cancellation where used by the declared runtime/library subset.
- Supervisor child specifications, supported startup callbacks, restart policies, and nested trees.

The [Process API](https://elixir.hexdocs.pm/1.20.4/Process.html) and pinned oracle define the accepted API forms. Process aliases, remote nodes, and process dictionary support are excluded initially and must not be confused with the supported primitives.

Initial name registration accepts a statically bounded atom-name domain. Registration is atomic, duplicate names fail, death releases the registration, and lookup returns the current identity. Sending to an old PID does not redirect to a new process with the same registered name. Resolve named sends at the operation's defined point and preserve the source error for an unregistered destination.

`send/2` is not an async backpressure operation. For valid local PIDs, sending to an already dead actor is discarded according to source behavior; it must not accidentally raise because a Rust channel closed. Preserve the source return value. Model the send/death race with a documented enqueue linearization point.

### 10.4 Lifecycle and application root

Required conceptual states are `starting`, `running`, `exiting`, and `dead`. Public transitions must be race-safe and observable through consistent monitoring/registration behavior.

Initial application contract: the selected `main/0` runs as the application's root actor. Completion or uncaught failure initiates application shutdown; the root's completion value is not a request to detach all children. A resident service keeps its root alive while its supervision tree runs, for example by waiting on its root supervisor. Starting a callback that returns successfully is distinct from returning from application `main/0`.

M0/M8 documentation must include a runnable service example exhibiting this lifecycle. Normal termination exits successfully after supported shutdown; uncaught root failure exits nonzero. Registry and process records must be cleaned up exactly once, and observers must not receive duplicate terminal notifications.

### 10.5 No automatic preemption

No reduction budget or mandatory compiler-inserted fairness checkpoint is required. A CPU-bound actor that never suspends may monopolize a Tokio worker. Cancellation cannot promise immediate interruption of such code. Foreign blocking work has at least the same limitation.

Provide documented ways to use supported suspension or a bounded blocking-work facility when an application needs cooperation. Do not silently add a preemptive scheduler to meet a timeout test.

This limits shutdown guarantees: a runtime can request termination and bound how long it waits, but cannot safely force-drop a future currently executing indefinitely on another thread. At deadline, report failure and use an explicit process-level escalation policy if configured. Do not claim a child was killed or its resources reclaimed merely because an abort request was issued.

## 11. Selective mailbox semantics

### 11.1 Matching order and retention

For each receive expression, examine messages in mailbox arrival order. For each candidate message, test receive clauses in source order. Remove only the first message matching a pattern and guard. Preserve every unmatched message in its original relative order for later receives.

Thus a message matching clause two earlier in the queue beats a later message matching clause one. A single FIFO channel read that discards nonmatches is incorrect. Ordinary `tokio::select!` over message variants is not selective receive. See the receive rules in [Erlang expressions](https://www.erlang.org/doc/system/expressions.html).

Initial implementation MAY use a deque, an incoming transport, a notification mechanism, and a per-receive scan cursor. Receive guards are pure, so within one receive it is possible to avoid rescanning old nonmatches when new arrivals append. A new receive must reconsider retained messages under its new patterns and bindings.

### 11.2 Timeout and wakeup contract

- Evaluate the timeout expression once when entering the receive.
- Support nonnegative millisecond timeouts and `:infinity` in accepted forms.
- Use a monotonic clock and one deadline for that receive; unmatched arrivals must not extend it.
- A zero timeout scans messages already eligible under source behavior before selecting `after`.
- Invalid timeout values follow source failure behavior.
- On suspension, register interest and recheck queue/deadline state so a send between inspection and sleep cannot be lost.
- A notification is a wakeup hint, not proof that one matching message exists.
- Define and test the deadline/enqueue boundary. Compare deterministic orderings to Elixir; do not assert an arbitrary outcome for genuinely concurrent races.

The scan/deadline policy must not allow a stream of nonmatching messages to restart the timeout or make messages disappear. Use controlled virtual time and explicit scheduling barriers in tests.

### 11.3 Ordering and capacity

Preserve per-sender ordering for messages/signals to the same recipient as required by the supported local semantics. Do not promise a total send order among unrelated senders. A separate high-priority control path must not accidentally violate ordering relationships that the source guarantees.

The default mailbox is logically unbounded. A bounded Tokio channel that blocks or rejects ordinary sends changes semantics and cannot be substituted silently. An optional bounded-mailbox extension requires a distinct documented policy and tests. Allocation/resource failure remains a runtime limitation, not a normal source backpressure contract.

Expose mailbox length and scan-cost measurements for diagnosis without adding output to successful application flows. Correlation-reference indexing and saved-position optimizations MAY be added only with a proof that skipped candidates cannot match and differential tests retaining earlier messages.

## 12. Links, monitors, exits, and failure isolation

### 12.1 Source failures versus runtime faults

Represent ordinary source exceptions and `throw`/`exit` control transfers explicitly in the generated program. Prefer a typed internal outcome/control-flow representation over using Rust panic as the normal implementation of every source error. Preserve class, reason, supported exception data, and source frames needed by handlers and diagnostics.

Actor uncaught source failure becomes a normalized process exit reason. Native uncaught source failure becomes a readable diagnostic and nonzero exit. Internal compiler/runtime invariant violations remain distinguishable from source errors.

The actor profile MUST support panic unwinding if it promises to observe and isolate ordinary Rust task panics. Observe every relevant task completion or join failure; dropping a join handle is not failure reporting. Mark a process dead once, release resources, notify observers, and inform its supervisor.

Unsafe native faults, aborting panics, stack overflow, some allocation failures, and memory corruption can terminate the whole executable. This project promises logical actor fault isolation for supported generated code, not operating-system process isolation.

The native profile MAY use `panic=abort` for size, provided ordinary source exceptions still use their own correct semantics. Never apply this profile accidentally to the actor panic-isolation configuration.

### 12.2 Required signal semantics

Implement links as bidirectional relationships and monitors as independent one-way observations. Multiple monitors produce independent references. A monitor on an already absent local PID must still produce the source-defined terminal notification. Removing one monitor must not remove other monitors of the same process.

Normal exits, shutdown exits, abnormal failures, `:kill`, and observed `:killed` are not one generic boolean. Trap-exit behavior affects which exit signals become `{:EXIT, pid, reason}` messages and which terminate the process. An untrappable kill request must not become an ordinary user message; the actual interruption timing remains subject to the no-preemption limitation.

Monitor notifications use the supported `{:DOWN, ref, :process, pid, reason}` shape and participate in ordinary selective receive. `demonitor` options, including flushing a queued notification, require race tests. Preserve the source distinctions for self-exit versus sending an exit signal, links to absent processes, and normal exit signals.

Use the [Erlang process reference](https://www.erlang.org/doc/system/ref_man_processes.html) and pinned Elixir oracle to derive an explicit transition table. The table must cover each supported exit class, trapping state, link/monitor state, and relevant race. Do not guess a link/exit truth table from a generic actor tutorial.

### 12.3 Cleanup and shutdown obligations

Each process must have one terminal transition even if panic observation, supervisor shutdown, and link propagation race. Death notifications must carry the original identity and normalized reason. Old queued user messages cannot be delivered to a restarted identity.

Resources with observable cleanup require explicit handling on normal return and supported source failures. Rust cleanup alone does not prove `try ... after` semantics. Shared binary storage can survive an actor only while a live value elsewhere references it. Runtime control records must not keep an entire dead mailbox alive forever through a stale PID.

Test failure isolation with an unaffected sibling making observable progress while another actor raises, throws, exits, or panics. Keep process-crashing negative controls in child processes. Do not characterize a panic-absent test as panic isolation.

## 13. Supervision trees

### 13.1 Strategies and child specification

Required strategies:

| Strategy | Required affected set after a qualifying child failure |
| --- | --- |
| `:one_for_one` | The failed child. |
| `:one_for_all` | All children in that supervisor's group. |
| `:rest_for_one` | The failed child and children started after it. |

Track child ID, start target/arguments, restart policy, shutdown policy, child type, current PID/generation, and lifecycle state. Validate duplicate IDs and impossible/unsupported child specifications before partial startup when possible. A restart factory must create fresh actor state; it cannot reuse the failed actor's consumed continuation.

Required restart policies are `:permanent`, `:transient`, and `:temporary`. Distinguish normal and shutdown reasons from abnormal failure according to the pinned source behavior. A temporary child's nonrestart must not be treated as an error or restart storm.

Start children in declared order. Shutdown affected children in reverse order, then restart in declared order according to the chosen strategy and child policy. Validate startup handshakes, ignored starts if supported, startup failures, and rollback of already started children. See [Supervisor](https://elixir.hexdocs.pm/1.20.4/Supervisor.html).

### 13.2 Restart accounting and escalation

Use monotonic time for restart windows. Specify intensity, period, boundary inclusion, and whether a restart attempt is counted before it starts. The compatibility adapter MUST follow the pinned supported OTP/Elixir behavior, including group restarts; do not choose whichever count is easiest to implement. Derive tests from the reference before coding the accounting.

Exceeding restart intensity terminates/escalates the supervisor according to source behavior instead of looping without limit. Nested supervisors propagate terminal failure through their parent relationships. Tests MUST show that a restart storm stops and that an unaffected branch remains live when the chosen strategy permits it.

Supervisory shutdown supports finite deadlines, supported infinite waits, and explicit immediate termination requests. Record the inability to force preempt a nonyielding actor. A finite deadline is a bound on waiting and escalation, not a false guarantee of in-process reclamation.

The [OTP supervisor principles](https://www.erlang.org/doc/system/sup_princ.html) are the reference for strategy, ordering, and restart semantics. Version 1 does not require every advanced supervisor flag, dynamic supervisor feature, or all `GenServer`/OTP behaviors. Each admitted API/option needs its own tested matrix entry.

## 14. Deep pruning and minimal runtime assembly

### 14.1 Roots and closure computation

Runtime roots are the explicit application entry, explicit exported native ABI functions when such a feature exists, and callbacks that are demonstrably registered by reachable code. A public Elixir function is not automatically a root.

Reachability closure must include:

- Direct and cross-module calls and generated default-argument wrappers.
- Possible closure targets and their captured representations.
- Finite dynamic `apply` targets, protocol implementations, and callbacks.
- Actor spawn targets, restart factories, and reachable supervisor children.
- Error constructors, formatting paths, cleanup, and exception handlers that can execute.
- Runtime intrinsics, data operations, and their transitive capability dependencies.

Unknown dynamic dispatch must not be resolved by guessing one target. Enumerate a sound finite target set, obtain an explicit contract, or diagnose the reachable unresolved operation. Compile-time `apply` used by a macro is a different phase from runtime `apply`.

Repeatedly analyze, specialize, propagate constants, and recompute reachability until a valid fixed point. Remove branches only when their impossibility is established without discarding observable effects or source failures. Retain conservative edges when proofs are unavailable.

### 14.2 Capability graph

Each adapter and runtime primitive declares capabilities such as:

```text
stdout
filesystem
integer-big
binary-bits
unicode-codepoint
unicode-grapheme
regex
actors
mailbox
monitor-link
supervisor
timer
network
```

These names illustrate the registry; the implementation may choose equivalent names. Generate the transitive capability closure from declarations. The `native` target rejects actor/suspension capabilities. Actor support may select Tokio features incrementally; enabling actors need not automatically include network/TLS/HTTP.

After closure computation, emit only reached functions, type layouts, constants, protocol branches, helper operations, runtime modules, and manifest dependencies. Avoid global registration arrays or eager static initializers that accidentally root an entire runtime.

The compiler runtime, frontend build dependencies, generated application build dependencies, linked application dependencies, and deployment runtime dependencies MUST be distinguishable in the report.

### 14.3 Dependency-graph requirements

Linker dead-code elimination is a final layer, not the primary mechanism. An unused dependency in a manifest may still be compiled, even if later stripped from the executable. A runtime crate that unconditionally depends on `ibig` violates the bigint-free hello-world requirement.

Produce an application-specific manifest or a separately resolved capability-specific package. Do not let a top-level Cargo workspace unify actor features into native applications accidentally. Lockfile contents alone are not proof that a crate was built or linked, nor proof that it was omitted. Verify the active application package graph, selected features, and actual build trace.

Use release optimization, LTO, section collection, stripping, and appropriate panic configuration when available. Record them in size reports. They MUST NOT substitute for source/IR pruning or dependency selection.

### 14.4 Reachability explanations

`explain-reachability` MUST explain why a function, runtime capability, or dependency exists, including at least one root-to-item path. For excluded items, explain that no reachable supported edge requires them. Make reason IDs stable enough for structured tests without freezing incidental compiler traversal order.

A target-capability error should show a short chain such as:

```text
App.main/0 -> Worker.start/0 -> Kernel.spawn/1 -> actors
```

The report is evidence to inspect, not self-certification. Independent graph/build/binary checks still gate acceptance.

## 15. Size, performance, and resource budgets

### 15.1 Size measurement

For every size fixture record toolchain, platform, linker, panic strategy, optimization, link mode, stripping, file bytes, relevant section sizes, and dynamically required libraries. Compare with handwritten Rust built under equivalent settings.

Initial design budget for hello world on a verified platform:

- No forbidden application dependencies, regardless of total bytes.
- ExNative's stripped executable overhead above the matched Rust baseline is at most the larger of 32 KiB or 25% of that baseline.
- Adding a valid unreachable source module should not introduce code, new runtime crates, or unexplained meaningful section growth. Ignore documented metadata differences only after examining them.

These are initial engineering gates, not measured results. If a target's format/toolchain makes the budget infeasible, report the baseline and proposed revision in an ADR before changing the gate. Never quietly increase a threshold to merge a regression.

The standard-library/linker floor may dominate absolute size. An optional future freestanding/no-`std` path is not a requirement for the first useful native compiler.

### 15.2 Performance evidence

Measure cold/warm application build time separately from compiler/frontend build time; startup time separately from steady-state runtime; and memory separately from code size. Record benchmark input, repetitions, distribution, commit identity, and environment class without putting private host information in public artifacts.

Useful fixtures include small and big integer operations, binary parsing at aligned/unaligned offsets, long-list traversal/cleanup, mixed unions, direct/mutual tail calls, selective receive with unmatched backlog, actor creation/exit, monitor churn, and supervisor restarts.

Do not claim BEAM-comparable scheduling fairness, actor density, or throughput without measurements. No million-actor target is a prerequisite. Use measurements to decide representations and identify algorithmic regressions before hand tuning.

### 15.3 Resource limits

Specify and diagnose frontend frame limits, analysis/specialization limits, compile-time evaluation budgets, runtime mailbox memory behavior, and explicit foreign-resource limits. A limit must identify the operation and remedy. It cannot silently wrap integers, truncate binaries, drop messages, or change a timeout into an unbounded wait.

## 16. Diagnostics and developer experience

### 16.1 Source-first reporting

Every user-facing compiler diagnostic SHOULD include a stable code, concise message, primary source span, relevant secondary spans, and an actionable explanation. Include macro expansion context and a root-to-feature path when relevant. Human errors use readable snippets; JSON diagnostics provide structured equivalents without terminal escape sequences.

Example shape:

```text
error[EXN-TYPE-UNRESOLVED]: the list element type is still unconstrained
  --> parser.ex:18:7
   |
18 |       decode(items)
   |       ^^^^^^^^^^^^^ the value comes from an untyped native boundary
   |
   = expected a supported element type or a finite union
   = help: constrain the boundary with a supported @spec or match the input
```

This is an illustrative layout. The implementation must not invent the claimed cause; explain the actual constraint path.

### 16.2 Required error families

- Invalid source or failed macro expansion.
- Unsupported reachable construct or library API/option.
- Unresolved type, unbounded dispatch, or specialization-limit exhaustion.
- Inconsistent boundary contract or unsupported representation.
- Illegal guard operation or binary modifier.
- Target-capability mismatch.
- Tail-call guarantee unavailable for an admitted source shape.
- Invalid toolchain, frontend protocol mismatch, or missing declared build input.
- Internal compiler/runtime invariant failure.

Do not use “unsupported Elixir” when one modifier, type alternative, or dynamic call target is the problem. Do not expose raw Rust type errors as the primary explanation for valid but unsupported Elixir. Retain generated Rust and source maps to debug a backend failure and label it accurately.

Warnings about dead source code, loss of a specialization, or non-preemptive CPU work must not obscure errors or add implementation chatter to application output. Diagnostics go to the compiler's appropriate output channel, not the generated program's ordinary stdout.

### 16.3 Runtime errors and traces

Normalize source exceptions with Elixir source identities and available frames. Tail-call elimination may remove physical native frames; do not fabricate a full call history. A bounded logical trace may be optional, with explicit cost and pruning behavior.

Actor panic/failure logs must identify the logical process, reason class, and supervisory action without leaking arbitrary private message payloads by default. Logging policy is a runtime option and must not change message matching or failure semantics.

## 17. Test-driven development and independent verification

### 17.1 Required development loop

For each semantic change:

1. Select one requirement and define observable outcomes, admitted inputs, and rejection cases.
2. Add tests from the contract and reference behavior before implementation.
3. Run the relevant tests and record the intended failure. A missing test executable or unrelated environment failure is not the intended red result.
4. Implement the smallest complete change for those cases.
5. Run targeted tests, then the complete required `./test` suite and canonical Nix build before committing.
6. Inspect generated artifacts where the property concerns code shape, dependencies, tail lowering, or size.
7. Record evidence, update compatibility status, and refactor without weakening the contract.

Never edit expected results solely to match a compiler output. When a reference changes with a deliberate toolchain upgrade, record the version change, reason, and semantic differences. Never hide a required test behind an opt-in flag or turn a failure into a skipped success.

### 17.2 Differential oracle harness

Pinned Elixir/OTP is the primary external oracle for supported source behavior. Execute the same fixture and inputs on the oracle and compiled native output. Compare values, supported exception classes/reasons, output bytes, and deterministic effect traces.

Use a typed result interchange for tests. It must distinguish atoms, integers, floats, lists, tuples, maps, binaries, and bit lengths. Do not compare every result through `inspect`, JSON floats, or arbitrary map ordering. Preserve errors instead of reducing all failures to a generic exit code.

The oracle encoder and native result decoder need their own known-answer fixtures. They MUST NOT share the compiler's semantic implementation for the operations under test. A serializer that corrupts both sides identically is not an independent semantic check.

For concurrency, drive deterministic scenarios with handshakes and barriers, then compare permitted traces or explicit invariants. Do not require two independent schedulers to choose the same unrelated task order. Run genuinely race-sensitive properties repeatedly, and model-check small interleavings where practical.

### 17.3 Test techniques and independence

Use the strongest practical check for the property:

- Exhaust small finite domains, especially bit fields, flags, and actor transition tables.
- Differentially compare to Elixir for language behavior.
- Round-trip binary construction/extraction and portable literal exchange, supplemented by an external oracle to catch paired inverse mistakes.
- Generate property tests with reproducible seeds and shrink counterexamples into regression fixtures.
- Use metamorphic checks for algebraic identities and transformations whose preconditions are satisfied.
- Use mutation controls to show checks detect representative wrong implementations, with valid controls to prevent a reject-everything checker from passing.
- Use contract-derived human or independent review where no external oracle exists, especially representation safety and public compatibility claims.

TDD's red phase proves a test can fail; it does not establish independent truth. A passing snapshot of generated Rust is insufficient if the snapshot merely repeats the producer's mistake. A textual absence of `tokio` is insufficient if a transitive crate still builds it. A successful `nix build` does not establish semantic equivalence.

Where a property lacks an independent oracle, mark that limitation in the evidence and obtain contract-based review before declaring its gate verified. Do not invent reviewer approval or spawn agents unless the current work instructions authorize them. Protected CI/release gates SHOULD prevent accepted failures from being bypassed by the same change they inspect.

### 17.4 Blocking verification gates

| Gate | Required evidence before marking it passed |
| --- | --- |
| G00 Reproducible build | Exact pins, successful `nix build`, complete `./test`, clean-source rebuild, and toolchain/version report. |
| G01 Frontend fidelity | Lexical/macro fixtures, hygienic binding tests, source spans, deterministic tagged exchange, and failure diagnostics. |
| G02 Native typing | Accepted finite unions/dynamic-key maps, rejected unresolved boundaries, checked contracts, and representation consistency tests. |
| G03 Integer semantics | Oracle differential tests across small/big boundaries, all operand signs, shifts, comparisons, formatting, and failures. |
| G04 Core language | Ordered matches, guard failures, `with`, pipelines, closures, operators, and exception/cleanup differential tests. |
| G05 Binary/text language | Exhaustive small-width fields, generated unaligned cases, invalid encodings, Unicode/charlist distinctions, sigils, and regex compatibility corpus. |
| G06 Tail calls | Actual eligible `become` emission, dispatcher fallback, small-stack controls, ten-million-transfer runs, and no linear retained-state growth. |
| G07 Minimal native output | Hello-world behavior, graph/feature/build-trace exclusions, unreachable-code controls, deployment check, and size budget. |
| G08 Selective receive | Message-major order, clause order, retained nonmatches, timeout boundaries, no lost wakeups, and per-sender order. |
| G09 Actor failures | Lifecycle, immutable messages, stale identities, monitors/links, exit transition table, panic isolation, and race tests. |
| G10 Supervision | All three strategies, all restart policies, startup/rollback/shutdown order, windows/intensity, and nested escalation. |
| G11 Release completeness | Every mandatory compatibility row verified, required platform gates passed, no hidden skips, licenses documented, examples runnable, and review evidence recorded. |

`./test` must mechanically discover the cases required for the current declared milestone and fail if expected categories or fixtures are missing. All existing regression tests remain required. A coverage declaration without associated executable cases is not enough. Partition expensive suites if necessary, but the release/commit entry point must still include all checks required for that scope. If the environment cannot run one, return a clear failure or blocked result, not green.

Planned future language features are visible in the compatibility matrix and are not counted as passing tests. During incremental development, a reached unimplemented feature must have a tested, explicit rejection. The version-1 release mode of the same test entry point MUST additionally fail if any mandatory feature/gate is still planned, unverified, missing, or skipped. This permits useful green milestone builds without hiding unfinished version-1 work or carrying permanent failing placeholder tests.

### 17.5 Minimum regression corpus

Before version-1 completion the corpus MUST cover at least:

**Numbers:** zero; both signs; `i64` boundaries and neighbors; promotion and demotion; multiplication overflow; negating minimum; minimum divided by minus one; division by zero; huge constants; negative remainder/modulo; negative shifts; mixed numeric equality; exact map keys; parsing/formatting; float error cases.

**Patterns/control:** clause priority; nested patterns; repeated variables; pins and rebinding; list tails; absent versus nil map fields; struct identity; guard failure; truthy versus boolean operators; `with` failure values and unmatched `else`; pipeline single evaluation; exception/`after` ordering; captured-variable identity.

**Binary/text:** sizes 0 through at least 16 exhaustively where tractable; boundary crossings; nonzero offsets; signed/little/big fields; dynamic lengths; invalid size expressions; short input; trailing bits; UTF scalar boundaries; invalid UTF; arbitrary bytes including NUL; codepoints versus graphemes; charlists; regex features/options/captures; custom sigil expansion.

**Tail calls:** self, mutual, cross-module, different argument layouts, closure dispatch, exception boundaries, owned state, and suspending receive cycles. Include non-tail controls.

**Pruning:** unused actor module; unused bigint path; unreachable recursion; closure/protocol/spawn target that must remain; reachable bigint that must add `ibig`; native actor call that must fail; bounded integer code that omits bigint; actor application without networking that omits network/TLS stacks.

**Actors:** interleaved matching/nonmatching messages; two clauses with earlier/later candidates; retained order across receives; immediate/deadline/infinite receive; send during sleep registration; per-sender order; dead PID sends; name races; stale PID after restart; concurrent monitor/death/demonitor; trapped/untrapped exits; panic sibling isolation; mailbox/resource cleanup.

**Supervisors:** child startup failure; rollback; reverse shutdown; each strategy and restart policy; restart at window boundary; intensity exhaustion; repeated failed restarts; parent escalation; unaffected branch; cooperative shutdown timeout and nonyielding limitation.

## 18. Milestones and definitions of done

A milestone is complete only when its listed evidence passes. A stub, parser acceptance, generated Rust, or one successful example is not completion. Record implemented and verified states separately.

### M0: Establish the project and falsify risky assumptions

Deliver:

- Repository intent and instruction review; preserved work; initial `PLAN.md` and compatibility matrix.
- Pinned Nix build environment and a complete `./test` entry point for the bootstrap scope, plus a release-completeness check that fails while mandatory version-1 gates remain unverified.
- Actual compiler probes for `become` on the chosen target and dispatcher fallback design.
- Working Elixir frontend capture prototype, including lexical/macro cases beyond bare parsing.
- Dependency/feature organization prototype proving a generated package can exclude actor and bigint crates.
- Matched handwritten Rust size baseline and recorded initial budget.
- ADRs for frontend integration, error/control representation, actor root lifecycle, and regex backend investigation.

M0 does not require implementing the language. It resolves tool feasibility and provides executable controls. If a proposed pin fails `become`, try a documented compatible pin or fallback probe; do not claim support from a snippet that was never compiled. If no usable toolchain supports the mandatory backend, report that specific blocker and the working dispatcher evidence.

### M1: Minimal native vertical slice

Deliver source -> frontend -> IR -> pruned Rust -> native executable for `Hello.main/0`; literals, direct functions, and `IO.puts`; human/JSON diagnostics; generated project inspection; runtime independence.

Pass the hello-world subset of G00/G01/G07, including absence of Tokio and `ibig` in the active application graph. Establish the source-map and adapter-registration pattern before expanding the library.

### M2: Native types, values, and integer semantics

Deliver native inference, finite unions, tuples/lists/maps/struct foundations, exact equality, checked `Int`, `ibig` integration, range specialization, and rejected unresolved boundaries.

Pass G02/G03 for implemented adapters, including map-key distinctions and a bounded-integer fixture that omits bigint. Document any remaining primitive APIs precisely.

### M3: Clauses, control flow, closures, and errors

Deliver patterns, guards, bindings, `case`/`cond`/`if`/`unless`, `with`, pipelines, typed closures, and source failure/cleanup lowering. Add default-argument and cross-module cases.

Pass the corresponding G01/G04 cases. Preserve error class and evaluation order, not just return values.

### M4: Mandatory tail-call lowering

Deliver self loops, SCC discovery, real compatible `become` calls, dispatcher fallback, finite indirect tail dispatch, and ownership/cleanup handling.

Pass synchronous G06, including ten-million-transfer and small-stack tests in the declared profiles. Async tail tests remain mandatory for M8.

### M5: Binaries, bitstrings, Unicode, and sigils

Deliver the segment subsystem, binary/bitstring matching and construction, UTF conversions, string/charlist adapters, builtin/custom sigils, and selected regex/calendar support.

Pass G05 for the declared subset with generated/exhaustive cases. No unchecked opaque BEAM literal transplantation.

### M6: Comprehensions, protocols, and useful library coverage

Deliver required generator/filter/options support, finite protocol dispatch, interpolation, and sufficient `Enum`/map/list/string adapters for useful fixtures. Complete exception constructs and typed improper-list support required by the compatibility matrix.

Pass differential fixtures for each newly declared adapter and option. Compile at least a binary codec, a Unicode-aware text tool, and a typed mixed-data utility. An HTTP server is a later integration example, not a substitute for actor semantics.

### M7: Harden fixed-point pruning and small applications

Deliver complete call/closure/protocol/capability closure, explainability reports, minimal generated manifests, constants/type/helper pruning, and dependency/build/size controls.

Pass G07 and pruning regressions, including newly added unused modules. Pruning work begins in M1; this milestone hardens it across the expanded language.

### M8: Actors and selective receive

Deliver process identities, immutable typed messages, spawn/self/send, suspension lowering, mailbox scanning, monotonic timeouts, root lifecycle, and clean shutdown for cooperative actors.

Pass G08 and async G06. A receive loop must not build nested futures or retain one state frame per message. Show a resident service example and native-target rejection for reachable actor code.

### M9: Links, monitors, and isolation

Deliver the explicit lifecycle/signal transition table, reference generation, registrations, links, monitors/demonitor, exit/trap behavior, observed panic failures, and resource reclamation.

Pass G09 with controlled race scenarios and an unaffected sibling. Publish the no-preemption and native-fault limits.

### M10: Supervisors and end-to-end actor applications

Deliver all three strategies, restart policies, child factories, startup/rollback/shutdown ordering, intensity windows, nested escalation, and a working root tree.

Pass G10 using oracle-backed deterministic scenarios. Compile a service with selective request/reply, monitored worker failure, restart, and graceful cooperative shutdown. Network/HTTP integration is optional unless separately chosen as an application goal.

### M11: Version-1 acceptance and release readiness

All mandatory static-subset rows and G00-G11 must be verified. Run the canonical full suite and Nix build on every claimed platform. Produce examples, limitations, licenses, dependency and size reports, reproducibility instructions, and a reviewable release checklist.

No mandatory item may be reclassified as optional merely because it remains difficult. Remaining excluded Elixir/OTP features are acceptable only if they are outside the agreed static subset and precisely documented. Publication, pushing, releases, and external changes follow the owner's actual authorization and repository policy; this handoff is not an instruction to publish automatically.

## 19. Agent kickoff instructions

### 19.1 Start here

You are implementing ExNative, a real compiler, not a source-text translator demonstration. Your work must preserve semantics through explicit analysis and independently checked behavior. Small native output and correct actors are both architectural requirements; do not build a universal runtime and hope the linker removes it later.

On your first work session:

1. Read this file fully and inspect the destination repository's `AGENTS.md`, plans, intent, decisions, tests, and Git status.
2. Report current implementation reality. Distinguish an empty repository from an existing compiler and preserve prior work.
3. Create or update a requirement-to-test compatibility matrix covering R01-R12 and G00-G11. Mark entries `planned`, `implemented`, or `verified`, with evidence references.
4. Create a short actionable plan beginning with M0 or the first genuinely incomplete prerequisite. Do not spend the session generating unused scaffolding.
5. Pin the build environment and write the M0 toolchain/frontend/dependency probes. Run them and record actual results.
6. Continue into the first end-to-end vertical slice as soon as the prerequisites permit it.

Do not ask the owner to choose between routine internal data structures that can be evaluated against this contract. Record reversible initial decisions and test them. Escalate only genuine conflicts, missing material intent, or reproducible blockers. If one path is blocked, continue independent work that does not depend on it.

### 19.2 Working rules

- Write tests before semantic implementation and preserve red/green evidence.
- Keep changes small and reviewable; fix the cause rather than teaching tests to accept a wrong result.
- Never weaken coverage or remove a required case to make a gate pass.
- Use `nix build` and the complete `./test`; do not substitute a direct build when required verification is unavailable.
- Preserve data, branches, unrelated edits, and a rollback path. Do not commit personal paths, private host names, credentials, or private network details.
- Keep analysis/type/effect/runtime declarations exhaustive so omitted cases fail early.
- Use actual Elixir behavior for source semantics, not an assistant's recollection.
- Prefer safe Rust. Keep any unavoidable unsafe code narrowly scoped, justified, and independently checked.
- Keep bigint and actor dependencies optional at the generated-program level throughout development.
- Perform tail lowering before final async generation. Do not solve infinite future types by boxing and call that TCO.
- Do not fork Tokio, build private heaps, or add mandatory preemption without a new owner decision.
- Automate repeatable observations and checks with explicit limits, clear failures, and no silent approval bypass.
- Keep progress reports candid: proposed, implemented, verified, or blocked. Never equate test compilation with a semantic pass.

### 19.3 Evidence required at each handoff

Leave a compact implementation handoff containing:

- Current purpose, active milestone, and next concrete failing requirement.
- Exact commit/branch and relevant uncommitted work, without losing unrelated changes.
- Architecture decisions and reasons, especially deviations from initial designs here.
- Commands/check entry points actually run, outcomes, failures/skips, and artifact locations.
- Current compatibility rows and gate status with reproducible evidence.
- Generated examples, dependency reports, and measured sizes where relevant.
- Specific blockers and what input or external change would resolve them.

Keep implementation progress in the repository's plan and evidence records; do not rewrite this specification to pretend completed milestones existed all along. If modifying the specification, preserve the reason and provenance of the change.

### 19.4 First implementation acceptance prompt

The owner can give an implementation LLM this file with the following instruction:

> Implement ExNative according to this specification. Read the repository instructions and preserve existing work. Start at M0 or the first incomplete prerequisite. Write the failing tests first, use pinned Elixir as the semantic oracle, and build through Nix. Keep native output free of unreachable runtime dependencies. Demonstrate real `become` tail calls plus the bounded-stack fallback. Continue through actionable milestones, recording implemented versus verified behavior. Ask only for material missing decisions or real blockers, and never claim a feature works merely because generated Rust compiles.

## 20. References and evidence limits

These sources were consulted for the handoff's external assumptions. They describe upstream behavior, not a verified ExNative implementation. Prefer versioned documents and inspect the chosen source/toolchain when behavior matters. Floating `latest`/Rust documentation can change after this handoff.

| Reference | Why it matters |
| --- | --- |
| [Elixir 1.20 release, June 3, 2026](https://elixir-lang.org/blog/2026/06/03/elixir-v1-20-0-released/) | Gradual inference, narrowing, `dynamic()`, and limits of the annotation roadmap. |
| [Elixir 1.20.4 typespecs](https://elixir.hexdocs.pm/1.20.4/typespecs.html) | Distinguishes existing `@spec` notation from set-theoretic types. |
| [Elixir Macro API](https://elixir.hexdocs.pm/Macro.html) | Expansion operates with lexical environment and node-level APIs. |
| [Elixir 1.20.4 special forms](https://elixir.hexdocs.pm/1.20.4/Kernel.SpecialForms.html) | Control flow, `with`, patterns, receives, and binary syntax. |
| [Elixir 1.20.4 Kernel](https://elixir.hexdocs.pm/1.20.4/Kernel.html) | Operators, numeric primitives, interpolation, and basic actor entry points. |
| [Patterns and guards](https://elixir.hexdocs.pm/1.20.4/patterns-and-guards.html) | Binding, pattern, and guard semantics. |
| [Comprehensions](https://elixir.hexdocs.pm/1.20.4/comprehensions.html) | Generators, filtering, collectables, and options. |
| [Sigils](https://elixir.hexdocs.pm/1.20.4/sigils.html) | Builtin/custom textual expansion families. |
| [Binaries, strings, and charlists](https://elixir.hexdocs.pm/1.20.4/binaries-strings-and-charlists.html) | Binary/text/list distinctions. |
| [String](https://elixir.hexdocs.pm/1.20.4/String.html) | Unicode units, interpolation, and Unicode 17.0.0 in this reference version. |
| [Map](https://elixir.hexdocs.pm/1.20.4/Map.html) | Exact key equality, partial matching, and update/access behavior. |
| [Integer](https://elixir.hexdocs.pm/1.20.4/Integer.html) and [Bitwise](https://elixir.hexdocs.pm/1.20.4/Bitwise.html) | Numeric adapter semantics. |
| [Regex](https://elixir.hexdocs.pm/1.20.4/Regex.html) | PCRE basis and portability concerns. |
| [Process](https://elixir.hexdocs.pm/1.20.4/Process.html) | Process primitives, monitors, links, registration, and exits. |
| [Supervisor](https://elixir.hexdocs.pm/1.20.4/Supervisor.html) | Child specifications, strategies, and lifecycle. |
| [Erlang expressions](https://www.erlang.org/doc/system/expressions.html) | Receive selection and core runtime expression rules. |
| [Erlang processes](https://www.erlang.org/doc/system/ref_man_processes.html) | Signal, exit, link, and monitor reference behavior. |
| [OTP supervisor principles](https://www.erlang.org/doc/system/sup_princ.html) | Restart ordering, strategies, windows, and escalation. |
| [Erlang bit syntax](https://www.erlang.org/doc/system/bit_syntax.html) | Binary segment concepts and behavior. |
| [Rust `become`](https://doc.rust-lang.org/std/keyword.become.html) | Explicit tail transfers, constraints, and drop ordering. |
| [Rust unstable `explicit_tail_calls`](https://doc.rust-lang.org/unstable-book/language-features/explicit-tail-calls.html) | Unstable feature status; requires a pinned working compiler probe. |
| [ibig](https://docs.rs/ibig/latest/ibig/) | Required arbitrary-precision backend and feature selection. |
| [Tokio tasks](https://docs.rs/tokio/latest/tokio/task/) | Cooperative task execution and the boundary below ExNative actor semantics. |

No Nix build, frontend integration, `become` probe, semantic corpus, actor runtime, size result, or deployment was executed to produce this specification. All such acceptance work belongs to the implementation milestones above. The document is self-contained as a kickoff contract; its references support verification and do not replace its requirements.

