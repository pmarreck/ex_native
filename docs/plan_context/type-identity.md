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
