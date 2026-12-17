# Type identity in the Rust compiler

C3 removes equality and ordering from semantic `Type`. The earlier
`Shape`, `ListFacts` and `ShapeLayout` derives now require an orderable
field type. Only their projections over `TypeKey` qualify. A change to
the shape enum or the layout record must update the exhaustive
projection in `shapes/key.rs`.

To repeat the original audit on the C2 source, remove the four
comparison derives from `Type` alone. Check all Rust targets with the
independent feature, including tests. Inspect macro expansion locations
for diagnostics inside `assert_ne!`. A single use of an ordered map can
produce errors for its declaration, insertion, iteration and lookup.
The tables below group those uses by the decision they implement.

## Canonical identity

Use `canonical_key()` for ordered storage, exact fact preservation and
fixed points. It retains the atom set id. A smaller key that erased
atom facts here could accept a stale result.

| Sites | Decision |
| --- | --- |
| Shape interning | Preserve tuple order, every list prefix and rest, map fields, struct order, stream callbacks, function captures, literal captures and all layout metadata. |
| Recursive map reservations, actor exit and stack slots | Identify a slot separately from its body, detect visits and compare previous members to find new alternatives. |
| Function metadata, orderability and list flattening | Index the exact node and visit each node once. |
| Union construction, restriction and tuple tag lookup | Deduplicate identical alternatives. Retain all tag observations for a member, including the absence of a tag. |
| Map field and list prefix simplification | Drop redundant facts only if the exact fact is already present on the container. |
| Function instances, active cons tails, return layouts | Use ordered argument keys with the original literals and read parameters. Restart when a recursive call's result facts change. |
| Environment, dictionary and persistent term writes, ETS rows | Keep the full set of observed types and compare cells in key order, including their names. |
| GenServer requests, state, continuations and replies | Keep distinct request payloads, join observed replies and detect changes in either callback map. |
| Actor mailbox and exit refinement | Preserve each message and optional tag. Include supervisor, application, GenServer and transfer exits. Detect recursive growth and compare the prior stack body. |
| Catch payloads and raised structures | Combine every reachable payload in deterministic order. Retain the class as well as the term for raw error dispatch. |
| Application shutdown, custom inspection, deep Unicode leaves | Keep distinct inputs to analysis. Each generated operation later chooses storage independently. |
| Guards, case alternatives and repeated singleton patterns | Track the exact remaining alternatives and propagate any change to a narrowed binding. Require identical facts before reusing a proof. |
| Comprehensions, delegated sources, map callback and path updates, absent persistent keys, contract resolution | Compare the full facts before reusing a previous expression or retaining a specialization. Accumulator convergence uses the complete join. |

## Rust storage

Use `shapes.repr`, `same_repr` or `contains_repr` for these decisions.
The Rust compiler checks the argument type of layout operations. The
compiler build also rejects references to `TypeKey` or `canonical_key`
inside the emitter.

| Sites | Decision |
| --- | --- |
| Type names, coercions, widening, member patterns and typed operands | Select a Rust type, union tag and conversion path. |
| Function and tail calls, mutable moves, parameter and result reuse | Check storage compatibility, including dispatcher result narrowing and recursive list returns. |
| Tuple and map updates, ETS references, recursive map fields, lists and binary lists | Select direct storage or conversion, including when a key needs encoding. |
| Print, inspect, comparison and ordering helpers | Generate each required operation once per storage signature, preserving the exact comparison flag and output channel. |
| Retained match terms, thrown values, source and BIF arguments, function clauses | Collect one runtime arm per representation. Sort and search exception members with the same key. |
| Application and supervisor state, process identifiers, GenServer replies, references and system information | Select the appropriate generated state, message or result variant. |
| Regex programs, flat codepoints, nested graphemes, Unicode terminals and path components | Locate the stored alternative, then project or wrap the value. |
| Custom inspection documents, comprehension capability reporting | Test whether the operation can share a layout or requires another generated representation. |
| Foreign parameters and callbacks, ETF scalar replies and OS environment names | Validate the adapter's expected buffer, scalar or record representation. |

## Values

- Empty list recognition uses `is_empty_list`. A missing list layout
  is different from a list with no element type.
- Capture domains and list facts use overlap. Map keys additionally
  account for lists, bit sequences and componentwise tuple overlap.
  Pids and references cannot satisfy one another's exact patterns.
- Function equality checks the function id and external capture flag.
  Scalar comparison distinguishes exact numeric kinds and compares the
  atom values at runtime. Exception field recognition uses scalar
  predicates.

## Boundary for the next stage

The current representation of a named shape still carries its shape
index. C4 must map that index to a storage interner before analysis
starts creating distinct atom sets from source. C3 uses synthetic set
ids only in tests. In particular, an unchanged Rust representation must
not suppress an analysis restart. Conversely, extra analysis facts
must not duplicate emitted helpers. No site requires one comparison
that simultaneously decides both questions.

## Reproducing the output comparison

Run `bash tests/compare-generated-rust.sh BEFORE AFTER REPORT` with
two immutable flake references and an unused report directory outside
both source snapshots. The script enumerates all Linux AMD64 check
derivations, including the safe variants. It requires equal check names,
pairs the generated trees by compiler provider, mode, math source,
derivation name and emission command, and rejects missing or duplicate
identities. It builds only the generated outputs and their prerequisites.
Each pair must have the same relative Rust file names, a nonempty
`src/main.rs` and identical file contents. The report retains inventories,
output paths and pairings. This comparison supplements the full test suite.

## Generated output verified on 2026-12-17

Each row compares the inputs immediately before and after that change
on Linux AMD64. The inventory contains 439 checks. Each comparison
covers 811 default and 811 prefer-safe generated source trees.

| Stage | Change | Byte-identical Rust trees |
| --- | --- | ---: |
| C1 | Scalar predicates | 1,622 of 1,622 |
| C2 | Explicit representation at emission | 1,622 of 1,622 |
| C3 | Semantic types without implicit comparison | 1,622 of 1,622 |

The comparator also rejected a changed secondary Rust file, an extra
Rust file and a changed main file. It accepted each matching control.
These results establish that the three refactors preserved emitted
source. They do not establish the behavior of new type refinements or
of a different representation interner.

## Storage interning in C4

The compiler now interns semantic and storage keys separately. The
exhaustive shape projection maps each nested field either to its full
semantic key or to its Rust representation. The storage table records
the first semantic index for each representation. Each later index
resolves in one lookup. If an emitter writes a secondary index into
source, its declaration aliases the representative.

| Layout field | Role and treatment |
| --- | --- |
| `shape` | Representation and structural evidence. Preserve field order, union positions, list facts, static map fields, captures and callable identity. Project all nested atom sets to one atom representation. |
| `first_tuple_atom`, `tuple_tags` | Semantic facts used to distinguish message variants. Keep these discriminators while the matcher can omit checks on proven tags. |
| `io_scan_callback` | Callback provenance. Keep distinct request variants for separately compiled callbacks with identical wire fields. |
| `recursive_map` | Nominal recursive storage. Reserve a fresh name independent of the current body, as for source stacks, exits and recursive mailbox fields. |
| `iso_inspection`, `distinct_float_keys` | Optimization evidence for inspection and ordering. Keep separate specializations while generated helpers depend on this evidence. |

The nested atom-set control uses two synthetic set identifiers. The
previous identity mapping fails that test on the first tuple. The new
mapping keeps different semantic keys while sharing storage recursively
through a tuple, list, map and union. The test also changes one field
from atom to float and requires different storage.

The C4 comparison on December 17 covered 1,626 generated trees across
439 Linux AMD64 checks. All Rust files and file sets matched. This
inventory includes programs added since the C1 through C3 measurements.

## Storage and atom facts in C5

The emitter now assigns dense names to storage layouts. A semantic
index no longer serves as a Rust type name. Multiple atom sets can
share one layout, helper and function instance. The analyzer merges
fields within each layout and generalizes parameters at shared calls.
Shared actor exits and messages also need a stable parameter layout
when a received value flows back into a new message.

The [receiver fixture](../../tests/m0/independent-receivers.ex) exercises
a hazard in sharing equality helpers. The first two maps have disjoint
atom keys. Their helper must still compare a later pair with the same key
as equal. Specializing the helper to the first pair produced two false
results with literal tracking enabled. Comparing the key layouts inside
the shared helper restored the pinned results of false and true. The
fixture also checks that an alias equals its quoted atom and that a
receiver role survives argument forwarding.

The C5 comparison across 96 native and 50 actor entry points produced
146 byte-identical generated packages. Analysis restarted 134 times in
both builds with no change at any individual entry point. Separate
uninstrumented runs consumed 121.438 and 121.484 CPU seconds. The wider
comparison of generated Rust across both build profiles is a separate
check.

The first wider C5 comparison covers the atom representation and
parameter sharing changes before literal tracking. It produced identical
Rust in 1,626 generated trees across 439 checks. Subsequent comparisons
cover shared helpers and literal tracking separately.
