# Singleton atom types

The analysis has one atom type, `Type::Atom`, represented at run time as an
interned `&'static str`. A literal atom loses its identity as soon as it flows
into a variable, tuple, map, or list. `analysis/known_atoms.rs` recovers the
literal set for a few expression forms so that a case on `:os.getenv/1` or a
process dictionary read can drop the atom alternative, but it cannot follow an
atom through a data structure.

## Work that needs it

- **EXN-CONFIG-MODULE** (decision 0011). The build must name a configured
  module that is not compiled into the executable. That needs the set of atoms
  an application environment cell can hold to reach the `apply/3` or
  `function_exported/3` site that calls it.
- **Logger default-handler startup.** Native `:logger.add_handler/3` validates
  each handler option and, for `{module, config}` formatters, calls
  `module.check_config/1` when it is exported. The formatter module from
  `Logger.Formatter.new/1` is the literal `Logger.Formatter`, but by the time it
  reaches the dispatch it is an opaque atom. Closed-world dispatch therefore
  also considers OTP's `:logger_formatter`, which the native default handler
  configuration names, and types its `check_config/1` with the
  `%Logger.Formatter{}` struct. Typing fails inside `io_lib_fread`. A first
  clause matching `{Logger.Formatter, %Logger.Formatter{}}` does not help: the
  remaining clauses still see `{atom, %Logger.Formatter{}}`.
- **Library idioms** such as `case :os.getenv(name) do false -> ...; value ->
  ... end`, where a case clause on a literal atom should remove that
  alternative.
- **Registry match specifications built at run time** for `select/2`,
  `count_select/2` and `unregister_match/4`. A runtime body such as
  `[:"$1"]` types as a list of atoms, so the result projection cannot be
  inferred from it.
- **Arithmetic in `update_in(struct.field, fun)`.** The key inside
  `Map.update!/3` is an opaque atom, so the value passed to `fun` widens to
  every field's type.

## Representation

`Type::Atom` carries an `AtomSet`: `AtomSet::ANY` for any atom, otherwise the
index of an interned set of names. `Type::ATOM` names the any-atom type.
`Type` stays `Copy`, the test `ty.is_atom()` needs no shape table, and every
atom keeps the same run-time representation, so a set changes what the
analysis knows, not the emitted code. The lattice rules:

- a literal atom has the singleton set as its type;
- the union of two atom sets is their union, and the union of an atom set with
  `Type::Atom` is `Type::Atom`;
- an atom set is a subtype of `Type::Atom`;
- a match on a literal atom narrows an atom set to the remaining names and
  leaves `Type::Atom` unchanged;
- sets wider than a fixed bound (64 names to start) widen first to a named
  kind when every member belongs to it, and only then to `Type::Atom`, so
  loops that build atoms stabilize without discarding what the members share.

Kinds sit between atom sets and `Type::Atom`. Examples: a module compiled into
the executable, a compiled module exporting a given function, and a boolean.
The closed world makes the first two finite and checkable. Which atoms a value
can be belongs in the type; where an atom was written belongs in the alias fact
table of the [native frontend](native-frontend.md), beside the types.

## Migration

The compiler compares types with `Type::Atom` at about 740 sites. Introducing
the new kind everywhere at once would change most of them. A staged path:

1. Give `Type::Atom` its `AtomSet` and test atoms with `is_atom`. Done by
   rewriting every `Type::Atom` to `Type::Atom(_)`: patterns then match any
   atom set, and rustc rejected each expression use, which became either an
   `is_atom` test (comparisons, `contains`, slice equality, assertions) or a
   `Type::ATOM` construction. The package's check phase rejects any new
   comparison with `Type::ATOM`. Nothing builds a set of names yet, and all
   398 programs the flake builds emit byte-identical Rust with the compiler
   before and after the change.
2. Keep atom sets through tuple elements, map fields, and function returns,
   and widen them only at joins that exceed the bound, through kinds. Audit
   the places that compare two types for equality or coerce between them:
   a set of names and `Type::ATOM` differ as types but share a
   representation, so coercion between them is the identity, and a union
   holds at most one atom member. Three places in the analysis decide the
   shape of this stage. `Shapes::union_with_tags` keys union members by type,
   so it must merge atom members into one `Type::Atom` with the union of
   their sets, widening past the bound. Function instances are keyed by
   `InstanceKey`, the argument types and the literal modules at receiver
   positions (`Function::module_params`); argument atom sets must widen to
   `Type::ATOM` in that key, so `f(:a)` and `f(:b)` share one instance as
   they do now (receivers already specialize by literal module), and a
   return keeps the sets its body builds. The tuple tags a union already
   records (`first_tuple_atom`, `tuple_tags`) track the literal first atom
   of tagged tuples; atom sets in tuple fields subsume them, and the stage
   either keeps both consistent or retires the tags.
3. Use the sets where they pay off: restrict closed-world dispatch candidates
   for `apply/2,3` and `function_exported/3`; narrow case clauses on literal
   atoms (replacing `known_atoms`); and trace application environment cells to
   dispatch sites for EXN-CONFIG-MODULE.

The owner approved this staged plan on 2026-12-06: stage 1 proceeds alongside
the native parser, and stages 2 and 3 use the parser's alias fact table once it
exists. Each stage is verified by the full suite. Stage 3's dispatch restriction has
a direct control: the Logger default-handler comparison drafted with the
startup code, which fails today with the typing error above.

## Stage 2 design (2026-12-08)

Shapes are interned by their whole layout, field types included
(`Shapes::intern_layout`), and the emitter makes each shape id a Rust type
of its own (`emit.rs` `type_name` writes `Shape{id}`). Atom sets therefore
cannot simply join a shape's identity: `{:ok, 1}` and `{:error, 1}` would be
two shapes, two Rust types and, when joined, a two-member union, where today
they are one shape `{atom, integer}` whose union records the first atoms as
tuple tags. Stage 2 keeps the plan's rule that a set changes what the
analysis knows and not the emitted code:

1. `Shapes` interns atom sets: an `AtomSet` indexes a sorted set of names,
   and index 0 is any atom. Union, the narrowing of a match, and widening
   past the bound live there, with unit tests.
2. Shapes keep the sets of their atom fields, so the analysis stays precise
   through tuple fields, map fields and returns.
3. The emitter names a shape by its atom-erased layout, the layout with
   every atom set replaced by any atom, so shapes that differ only in sets
   share one Rust type and a coercion between them is the identity. Every
   emitter comparison of shape ids compares erased ids.
4. `union_with_tags` merges atom members into one `Type::Atom` with the
   union of their sets, and merges members whose erased layouts are equal
   by joining their atom fields, so atom-only differences never add union
   alternatives. Atom sets in tuple fields then carry what tuple tags and
   `first_tuple_atom` record; stage 2 keeps both consistent and stage 3
   retires the tags.
5. Instance keys widen argument atom sets to any atom, so `f(:a)` and
   `f(:b)` share one instance as they do now; a return keeps the sets its
   body builds.
6. Literal atoms, from the exchange (`Node::Atom`) and from the analysis's
   own atom expressions, get singleton sets.

Steps 1 to 4 change nothing while nothing builds a set, and land first,
each program's emitted Rust byte-identical. Step 6 is the switch; its
control is again byte-identical Rust for every program the flake builds,
with unit tests on the lattice.

### The emission boundary (2026-12-08)

Step 3 above is larger than it reads. The emitter compares types for
equality throughout: `coerce` (emit.rs) returns the value when source and
destination are equal and otherwise injects it into a union that must hold
the source, or panics. A `Type::Atom` with a set and one without would reach
it as unequal types. Two ways to keep sets out of the emitted code:

- **A (recommended): erase at the boundary.** Before emission, one pass maps
  every type in the program to its erased form: atom sets to any atom and
  each shape to its erased layout, renumbered in first-occurrence order. It
  is an exhaustive match over the IR's expression kinds (about 310 variants
  in `ExprKind`, with about 395 type fields) and the shape table, so a new
  variant fails to compile until the pass handles it. The emitter is
  unchanged and sees exactly today's types. Inside the analysis, the type
  comparisons stage 1 counted (about 740) still need the audit step 2
  describes. Estimated at 1,500 lines, split into modules.
- **B: refinements beside the types.** Keep `Type::Atom` without sets in
  the IR and record atom sets in a side table the analysis consults, keyed
  by binding and by shape field, generalizing `known_atoms.rs`. No IR or
  emitter change, but following a set through a function's return needs a
  second lattice beside the return-type inference, and every consumer must
  remember to look the refinement up.

A keeps one lattice and lets the compiler enforce completeness; B is
smaller to start but spreads a second source of truth. Chosen: A, by the
owner's decision criteria of 2026-11-15, quality (one lattice, completeness
checked by the compiler) and standing (the cleaner design); the other
criteria do not separate them. Recorded 2026-12-08 06:15 EST for the
owner's review; reversible until stage 2 lands.

### Spike evidence, and the question reopened (2026-12-08 06:25)

A spike gave literal atoms from the exchange singleton sets, erased sets
from shape layouts at interning, compared erased types in the emitter's
`coerce`, and (second run) merged atom members of unions into one atom with
the union of their sets: steps 1, 4 and 6 without the IR pass. On the 146
programs the flake names with an entry, against the compiler at 97995589:

| run | same Rust | different Rust | newly rejected | both rejected |
| --- | --- | --- | --- | --- |
| literal sets, erased shapes | 18 | 104 | 10 | 14 |
| plus merged atom members | 25 | 96 | 11 | 14 |

The differences are not only names: the analysis decides differently once
two atom types can be unequal (in `tests/m9/bad-boolean.ex` it no longer
emits an equality helper for a union holding an atom). So under A every
type comparison in the analysis, about 740 sites, changes meaning when sets
appear, and nothing checks that audit for completeness; the exhaustive
erasure pass covers only emission. Under B, `Type` does not change, stage 2
is byte-identical by construction, and a refinement nobody propagated means
any atom, so a gap costs precision, never soundness; consumers opt in one
at a time.

The quality and speed criteria now favor B, which reverses the decision
recorded above. But B also departs from the representation the owner
approved on 2026-12-06, `Type::Atom` carrying the set, so the choice goes
back to the owner, with B recommended. Stage 2 waits for it.

## Option C: semantic types and representations as distinct Rust types (2026-12-08)

An independent architectural review proposed a third option: make the
semantic type and the runtime representation structurally distinct
compiler types, so that Rust's type system enforces the distinction
rather than an audit of every comparison. The owner asked for an
evaluation on its merits under the decision criteria, with evidence, a
comparison, a bounded proposal and a recommendation before any
migration. The owner's argument: a compiler enforcing the distinction
is substantially preferable to an agent remembering it at 740
locations. Measured at 27dbafd5; C (staged) is recommended, which
reverses the recommendation of B above, and at that time stage 2 awaited the
owner's decision on C1 to C3.

### Evidence

- `Type` is a `Copy` enum of seven variants (analysis.rs:163) that derives
  `PartialEq, Eq, PartialOrd, Ord`. `Type::Shape(id)` indexes a table
  interned by the whole `ShapeLayout` (shapes.rs:108), which holds storage
  and semantic facts together: `first_tuple_atom`, per-member
  `tuple_tags`, `iso_inspection`, `distinct_float_keys`,
  `io_scan_callback`, and in `Shape::Closure` the `literal_captures`. One
  id is both the semantic and the representation identity.
- The emitter treats `Type` equality as representation identity:
  `coerce` (emit.rs:2519) returns the value when `source == destination`
  and injects into a union by `position(|ty| *ty == source)`; `type_name`
  names every atom `&'static str` and every shape `Shape{id}`.
- The analysis treats the same equality as semantic overlap:
  `Shapes::overlaps` uses `contains` on alternatives, and
  `may_match_exactly` decides scalar overlap with `left == right`. With
  sets in `Type`, `Atom({ok})` against `Atom(ANY)` would be judged unable
  to match: unsound.
- Removing the four derives from `Type` and running `cargo check` (a
  scratch tree, [check.json](../local/elixir-stdlib-prerequisites/typesplit-dev.Ug7NAZ/check.json)): 653 errors at 594 distinct
  sites. E0369 (`==`, `!=`, `<`) 385; E0277 (missing `Eq`/`Ord`: map and
  set keys, `contains`, derives) 233; E0599 (`sort`, `dedup` and similar)
  33; E0308 2. By layer: analysis 318, emitter 188, shapes 74, other 14.
  The derived `PartialEq`/`Ord` of `Shape` fail too, so whole-layout
  identity (interning by `ShapeLayout`, `Vec<Type>` keys such as
  `InstanceKey`) is a further layer rustc reports once per derive.
- A reproducible sample of 40 analysis sites (shuf with a fixed source):
  20 compare with a scalar constant (`ty == Type::Integer`, `!=
  Type::Binary`), mechanical to rewrite as predicates; 11 gather types
  into sets (exit reasons, observed messages), joins in disguise; 9
  compare two inferred types (did a narrowing change the type, did an
  accumulator converge, can two function types be shared), which need
  judgment. Extrapolated: about 80 judgment sites in the analysis.
- Ten mechanisms already carry atom facts beside `Type` because it cannot:
  `known_atoms` (6 uses), `first_tuple_atom` (23), `tuple_tags` (25),
  `literal_captures` (9), `module_params` (3), `literal_module` (30, 14
  files), `actor_tuple_tags` (5), `iso_inspection` (20),
  `distinct_float_keys` (20), `io_scan_callback` (13).
- Semantic facts in the layout already split representation identity: the
  logger-boot program emitted for the timing comparison has 77 generated
  enums, 2 of them with the exact variant list of another (Shape99 and
  Shape393, Shape360 and Shape373). No conversion between those pairs
  appears in that program, so the cost there is code size.
- There is no bottom: a diverging expression gets a placeholder type
  (analysis.rs, `raising_call`, 27dbafd5).
- Convergence is whole-program: an unstable return layout restarts the
  analysis, at most 16 times, then fails with EXN-TYPE-UNRESOLVED
  (analysis.rs around 6195). Any semantic refinement that feeds back into
  inference adds restart risk and compile time, in A, B or C.
- The specification already separates the two: section 5.2 requires each
  node to carry an inferred native type and representation; section 6.3
  maps source types to representations, including specialized boolean
  and nil representations "retaining their atom semantics at joins";
  section 5.3 requires bounded specialization with a diagnostic.

### What this changes in the earlier recommendation of B

- "Nothing checks the audit for completeness" was wrong as a matter of
  mechanism. Withholding the traits makes rustc list every identity use at
  once: 594 sites in one check. Stage 1 used the same technique for
  `Type::Atom`.
- "Sound by default" holds for a missing refinement only. A stale or
  partial one is unsound, and the analysis restarts whole-program while
  shapes and layouts are still being discovered, so a refinement read
  before every construction has been joined is a real risk. A table keyed
  by shape and field is per type, not per value: values sharing a layout
  share the entry, so it is either a global join (imprecise) or wrong.
- B does not reach the blocked features cheaply. The Logger formatter atom
  crosses a tuple; EXN-CONFIG-MODULE needs application environment cells
  to reach dispatch sites; Registry match specifications cross lists. Each
  needs refinements through structures and returns: a second lattice
  threaded through the same ~400 analysis sites, without the compiler's
  help. The ten existing mechanisms show that pattern accreting.

### Comparison

| | A: sets in Type, erase before emission | B: refinements beside Type | C: semantic type and representation as distinct Rust types |
| --- | --- | --- | --- |
| Soundness | ~400 analysis sites silently change meaning | stale or partial refinements unsound; nothing forces invalidation | each identity use must choose an operation; rustc rejects the rest |
| Completeness check | exhaustive erasure pass covers emission only | none | rustc, through the withheld traits; module privacy keeps semantic operations out of the emitter |
| Implementation effort | the audit of C without the checks, plus the pass | smallest first step; grows to a second lattice for the blocked features | largest up front, mostly mechanical, staged byte-identical |
| Compile time | more distinct types, more restarts | a second fixed point beside the first | same as A; two interners and a memoized mapping |
| Runtime, code size | unchanged (erased) | unchanged | unchanged at first; later can drop duplicate enums and dead union alternatives |
| Future refinements (ranges, nonempty lists, map-field presence, booleans, module kinds, bottom) | each repeats the audit | each adds tables | each extends the semantic type only |
| Standing | defensible, but the audit cannot be shown complete | the pattern the review warns about | the separation the specification describes |

Speed of the first consumer favors B; quality, standing and every later
refinement favor C; A is dominated by C, which costs about the same and
checks itself.

### Problems the review did not name

1. Determinism needs ordered keys. Sets and maps keyed by types must
   iterate deterministically, which conflicts with "no identity". Use an
   explicit key type (the interned id, `ty.key()`), named so a reader sees
   it is canonical-form identity, not semantic equivalence, and keep
   comparisons of keys out of the emitter and the semantic operations by a
   check like stage 1's.
2. Canonical identity is not equivalence once unions keep correlations.
   Use it only for caching, convergence and collections; decisions about
   values go through overlap, subtyping and join.
3. The analysis makes representation decisions too (where coercions go,
   union layouts, instance keys), so it legitimately needs both kinds of
   operation. Enforcement is per site by explicit choice, plus privacy at
   the emitter, not a clean module split.
4. Byte-identical Rust cannot hold through every stage: moving semantic
   facts out of the representation interner merges duplicate enums. That
   stage changes emitted Rust by design and needs BEAM differentials
   instead.
5. Integers will hit the same trap: about half the sampled sites compare
   with `Type::Integer` or `Type::Binary` and would change meaning under
   range analysis. The first stage removes that hazard too.
6. The largest commit (withholding the traits) touches hundreds of lines
   at once. Doing the mechanical rewrites first keeps it near the
   judgment sites only.

### Bounded proposal

Each stage has focused checks and the full suite runs before pushing.
C1 to C3 must emit byte-identical
Rust for every program the flake builds; each is reversible by reverting
its commits.

- C1. Predicates for scalar tests (`is_integer`, `is_binary`, ...), with a
  check that rejects new comparisons with scalar `Type` constants, as
  stage 1 did for atoms. Mechanical, about 300 sites.
- C2. `Repr` at the emission boundary: a newtype over today's `Type` with
  identity; `type_name`, `coerce` and the other emitter functions take
  `Repr`; the emitter obtains it through `shapes.repr(ty)`, the identity
  map for now. About 190 sites.
- C3. Withhold identity from the semantic type: no `PartialEq`/`Ord`;
  every remaining site chooses `repr(a) == repr(b)`, an explicit
  canonical key, or a semantic operation (`overlaps`, `subtype`, `join`).
  About 80 judgment sites, each listed with its classification. Go/no-go:
  if many sites need both meanings at once, stop and report.
- C4. Two interners: semantic layouts and representation layouts, with a
  memoized total mapping. Classify every `ShapeLayout` fact as semantic,
  representation, optimization evidence or provenance. Emitted Rust may
  change only by merging duplicate enums; BEAM differentials on the
  programs that change.
- C5. Atom sets in the semantic type (stage 2 step 6): literal singletons,
  instance keys over representations so `f(:a)` and `f(:b)` share an
  instance analyzed with the widened argument, returns keeping the sets
  their bodies build, widening 64 names to kinds to any atom. The review's
  adversarial tests against pinned BEAM, lattice property tests (exact
  joins commutative, associative, idempotent; monotone; widening
  conservative only), and mutation controls (drop a join input, reuse a
  stale fact, compare representations where semantics were meant, skip an
  IR traversal). Measure restarts and compile time on the 146 programs;
  stop if either grows past an agreed bound.
- C6. Consumers one at a time, each with its own evidence: case
  narrowing (retires `known_atoms`), closed-world dispatch restriction
  (the Logger default-handler control), EXN-CONFIG-MODULE value flow. Then
  retire `tuple_tags` and `first_tuple_atom` once subsumed. A bottom type
  replaces the divergence placeholder here or in C5.

Not in scope until evidence asks for it: correlation-preserving semantic
unions (C5 keeps today's per-layout merge as an explicit conservative
widening), parameterized return summaries, and compact atom enums at run
time.

Estimates (agent-hours, before verification time): C1 4 to 6, C2 4 to 6,
C3 12 to 20, C4 8 to 12, C5 15 to 25, C6 4 to 10 per consumer. Each
stage adds one full-suite verification (about 2.5 hours of machine time).

## Verification and source roles, 2026-12-16

The owner wants working replacements to proceed as they prove themselves.
The compiler can report the role of an alias at its source location
without waiting for a change to type identity. The independent compiler
checks a source call against the expanded receiver at the same location.
The acceptance criterion for C1 through C3 remains byte-identical generated
Rust at each step. Later semantic changes require separate evidence.

### Receiver arguments in the independent compiler

An expanded call of `module.read(value)` identifies the parameter used as
its receiver. The compiler records a reverse edge for each parameter
passed to another function. Walking those edges back from receiver
positions yields the argument positions the analyzer can specialize.
Function names passed to `apply/3` are tracked separately.

The `receiver_argument` field in `explain-reachability` joins this
information to alias syntax by call position, function name, arity,
argument index and resolved atom. The test in
`tests/m0/independent-receivers.ex` passes `First` twice to one call.
Only the first argument reaches the receiver, even though forwarding
swaps the argument order. The other occurrence, the atom used for a
name, and the quoted atom all retain their ordinary semantics.

This is a statement about how a parameter is used in the expanded
program. It does not prove that a branch executes or resolve a value
read from application configuration. Those require additional analysis.

### Configuration cells and dynamic calls

A reached `apply/3` whose module comes from `Application.fetch_env!/2`
or `Application.get_env/2` identifies an application environment cell.
The analyzer also follows the last expression of a block and the result
of each case alternative. It checks the initial atom against compiled
modules, keeping the distinction between an absent module and a missing
function on a present module.

In the independent compiler, `config_path` preserves the lexical keys of
a configuration alias. For a two-part path the application, key and
resolved atom must all match the receiver cell for `config_receiver` to
be true. The test uses the same module in two cells and another absent
alias as ordinary data. Renaming the selected module must fail with the
complete text of decision 0011.

For a local binding, the analyzer records the possible source cells by
call depth and variable version while analyzing the successful branch.
The receiver can be rebound or forwarded through a case result. An
application setting read only in the condition stays ordinary data.

For reached calls the compiler summarizes which parameters flow into
the return value and which reach a receiver. It applies the summary to
each call separately. Passing a label through a helper used elsewhere
for dispatch leaves the label unmarked. The analysis stops when another
pass adds no parameter or configuration origins.

### Computed keys and export queries

The lowered case for a runtime call or export query identifies the
module operand. The receiver analysis can follow that operand even if
no module exports the requested function. Calling `function_exported?`
on a compiled module with a missing export still returns `false`.

The analysis keeps a helper's key parameters symbolic until each call.
A choice between `:left` and `:right` selects those two fields. A
separate call reading `:label` through the same helper preserves its
ordinary atom role. An unrestricted key can select any field in that
container. The deepest configured path plus a single extra lookup
bounds the length of summaries for recursive functions.

`tests/m0/independent-selectors.sh` checks the complete missing-module
diagnostic through `Keyword.get`, `Map.get`, `Map.fetch!` and both
Elixir and Erlang export queries. It checks the source roles and
runs the programs with both the original and overridden handlers.
A branch that changes only a sibling keyword field leaves the previous
handler reachable. An arbitrary module from the environment still
fails validation. Unbounded configuration writes, arbitrary container
functions and the remaining Logger and Registry consumers are open.

### Startup handler selection

The loader stages each branch in source order. A present write carries
its value in a singleton list. An empty list means the branch omitted
the write, so an explicit `nil` or `[]` still overwrites a scalar.
Only the chosen branch runs at startup. The compiler
checks both branches even when the build environment would select a
known handler. It records the alias location and the path at which
the chosen atom is used. An alias read through a local binding keeps
its source role as a value.

`tests/m0/independent-handlers.sh` checks the diagnostic from decision
0011 in full. It exercises keyword lists with different key orders, a
binding captured before reassignment, nested assignments, and replacing
a handler through `Keyword.put/3`. An arbitrary module name from the
environment must still fail when projected from a runtime options list.
For unknown containers the analyzer keeps older paths for diagnostics
and discards their old names. A projection beyond the finite set of
paths records that a further lookup happened. This keeps recursive
analysis bounded.

`applicationComparison` launches a native program and an actor program
twice each. A separately compiled Mix project provides the same four
outputs. The two choices exercise a computed key, a one-sided
handler override, an omitted setting versus an explicit `nil`, and
recursive keyword merging with earlier startup and build-time values.

### Computed write destinations

A startup `config` call can select an application key from a finite
set of atoms. The loader evaluates the key and replacement once, in
that order. Each possible destination keeps its previous value when
the key selects another field. The compiler also follows a finite
choice of keys through `Keyword.put/3`. An inline module alias keeps
the source position of the argument and acquires the nested field
path selected by the call.

The routing comparison prints one marker from each expression and
checks both launch environments on both backends. The selector tests
also check that a missing module in a possible handler position fails
the build even when the build environment would select the label.

### Computed configuration reads

An application or key selected by a branch can have a finite set of
atom values. The analyzer follows those choices through local bindings.
It evaluates the original operands once in order, including the default
argument when a value exists. If the same binding supplies both operands
of `Application.fetch_env!(choice, choice)`, a call can reach only the
pairs with equal names. The project test puts missing modules in the
other two cells to detect overly broad dispatch.

A successful `Application.fetch_env/2` or `:application.get_env/2`
wraps the value in a tuple. Matching the payload or selecting it with
`elem/2` preserves its origin through helper calls. Reading the tag
or comparing the payload for equality leaves it an ordinary atom.
A `get_all_env/1` snapshot retains the application key for each entry
until a keyword lookup selects a setting. A helper can take the snapshot
or its lookup key as an argument.

The independent project check compares the entire missing-module
diagnostic with decision 0011, then supplies the module and checks the
exact paths marked in the source report. The separate routing comparison
exercises both launch choices in native and actor executables and Mix.
It checks ordering of side effects, dispatch on the successful payload,
and reads from populated and empty applications.

For a read such as `Application.fetch_env!(select_app(), select_key())`,
the analyzer follows helper returns. A summary records literal atoms
and parameter positions. The caller substitutes the corresponding
arguments at that call site. A second call returning a label has no
effect on the first call's receiver set. When the same binding supplies
both names, the read still follows only pairs with equal names.

The project check rejects a helper that can return an unrestricted
atom. The application comparison checks the selected value and both
side effects in source order in native and actor builds across three
Mix configurations. A recursive result without a known bound remains
unsupported.

### Configuration parameters and handler modules

The analyzer now follows parameters of helpers that perform the read.
Each function instance records the finite choices for those positions
and which positions share a source binding. A second call with an
independent key and application must cover more cells even if the sets
of possible atoms are equal. The test checks this with reordered
arguments and missing modules in the two extra cells.

The second argument to `:logger.add_handler/3` selects a module. The
frontend follows forwarded arguments and links a known native provider
such as `:logger_std_h` even when the source has no call to that module.
The same atom passed as the handler ID or as data does not by itself
link any handler. A checked dynamic call can use the same receiver,
name and arity inside the true branch of a successful export query.
These changes use binding and argument positions. They do not introduce
new atom types or change atom equality.

### Auditing semantic comparisons

The [type identity audit](type-identity.md) classifies C3 decisions
by consumer and documents the script for comparing the Rust output of
two flake snapshots. The full comparison is required for C1, C2 and C3
before moving to separate interners.
All three comparisons passed on 2026-12-17. Each preserved all 1,622
generated Rust trees across 439 checks. See the audit for the comparison
procedure and mutation controls.

### Configured callback pairs

Matching a list of two-element tuples from a build-time
`Application.fetch_env!/2` can supply both operands of `apply/3`.
The compiler tracks the configuration cell, row and tuple field through
bindings and forwarded arguments. The location of each alias in the
configuration file connects the selected field to the source report.
Two equal atoms in different positions remain equal. Only a reached
module operand establishes a receiver.

The specialization requires a direct projection from the original list.
An inner list can have the same element index as the outer list. Its
pattern has a different prefix and cannot use the outer row. Relevant startup
scripts, writes, deletes and lifecycle changes also invalidate this
proof. An unknown function name still produces a compiler diagnostic.

The application comparison exercises direct callbacks and two different
pairs passed through the same two helpers. Its Rust checks distinguish
a repeated alias, an unused binding, a replaced setting, a nested list
and a missing target. These calls exercise the callback mechanism.
Dispatching complete reports from Logger startup is separate work.

For `Registry.dispatch/3` and `Registry.dispatch/4`, a dispatcher
triple supplies a receiver, a function name and extra arguments. Only
the first position selects a module. The Registry application fixture
uses the same module as an extra argument and as an unused configuration
entry. It checks each source location and compares the callbacks on an
actor with the callbacks in pinned Mix.

A helper can also receive the list inside a policy map. In that case
the pattern must first select a literal map key. The compiler connects
the list prefix to that field's match slot, then looks up the row and
tuple field. Unknown keys invalidate earlier entries they might replace.
The application test selects each of two keys holding the same module
and function. The source report must follow the selected setting even
though the result of calling it is identical.

The native runtime loader enumerates its possible write destinations
while constructing its load function. A boot script writing an unrelated
setting preserves the build-time proof for a configured pair. A possible
replacement of that same application and key, even with another pair
of the same layout, invalidates the proof. A captured loader without a
known write set is treated conservatively.

For [server startup](../../tests/project/gen-server/forwarded-start.ex),
both the source role pass and the actor compiler ask the same operation
which argument selects the callback. A named Erlang start takes the
registration first. The fixture passes the same atom in all three positions
through helpers. Only the two callback occurrences are module arguments.
Both clients retrieve the atom as ordinary state and registration still
uses that atom as the name.

For [supervised workers](../../tests/project/gen-server/forwarded-children.ex),
the role pass joins a bare alias or the first element of a pair to its
source by call site and child index. The pair carries no metadata itself.
A parameter forwarded into either position selects a child_spec module.
Its input remains data even if the same alias appears in both positions.

### Export identity and child callbacks

The export probe originally reported Api.echo/1 as exported on the
unrelated atom :Api. It also missed the implicit module_info exports
on a source module with no functions. Check the declared atom after
looking up a backend function ID. Use the module availability table
for implicit exports. The direct and runtime-selected variants match
pinned Elixir natively and with one, two and four actor workers.

Supervisor now consults these exports when a module comes through a
forwarding function. The comparison includes an absent module, a present
module without the callback, argument effects, and a successful child.
Neither the oracle nor its results supply the runtime callback.

### Receiver identity at call sites

With Api.echo/1 defined, the independent compiler used to call it for
:Api.echo/1, a forwarded :Api receiver and apply(:Api, :echo, [value]).
The receiver-identity comparison now verifies all three raise
UndefinedFunctionError with the original module, function and arity.
The argument prints once before the exception. A call through Api still
succeeds. Both profiles matched pinned Elixir, including actor runs with
one, two and four workers.

### External function captures

Previously the compiler rejected a program holding both &Api.echo/1 and
&:Api.echo/1 as ambiguous. Include the actual atom in the function shape
and its key. The capture-identity comparison checks loose and strict
equality, :erlang.make_fun/3, Function.info/2, a successful invocation
and a failed invocation after an observable argument. All outputs matched
pinned Elixir in native and actor runs with one, two and four workers.

### Primitive adapters and reverse collisions

Previously :IO.puts/1 called IO.puts/1, :"Elixir.erlang".is_atom/1
ran the Erlang BIF and Api.echo/1 found a definition on :Api.
Consult exact source declarations and the library and adapter inventories
before dropping the prefix. The adapter-identity comparison exercises
direct and forwarded receivers, captures, reflection, apply and an
ordinary :Api call. It matched pinned Elixir natively and with one,
two and four actor workers.

### Undefined call paths

A variable containing an argument list used to turn an atom mismatch into
an EXN-CALL compile error. Let the normal list dispatch raise at runtime.
The list probe now matches pinned Elixir in both profiles. The capture
probe also checks the order of callee and argument effects and equality
with a capture built by :erlang.make_fun/3 on the correct module.

An entry consisting solely of a missing call previously generated Rust
referencing an absent RuntimeError type. Use the error node itself to
decide whether to include that type. Verify a separate entry with no
rescue, no printing and no successful branch. The missing no_echo_here/1
call exits with status 1 and the expected banner with no stdout.

### Reporting a missing module

Pinned Elixir suggests Api.echo/1 in the uncaught :Api.echo/1 banner,
but Exception.message/1 inside a rescue contains no suggestion.
The independent build now distinguishes these paths. It retains public
signatures matching names at possible undefined calls, including functions
that would otherwise be pruned. A project declaration shadows the library
even if it exports nothing. The status, stdout and banner matched on native
and actor builds. Stack frame parity remains separate work.

### Two modules with identical short names

Defining Api.echo/1 and :Api.echo/1 in the same source used to stop
analysis with a duplicate definition. Keep distinct internal keys for
that pair. Avoid names already reserved by source modules, including
those without runtime definitions. Keep the declared atoms for equality
and reflection. The distinct-modules comparison covers direct calls,
forwarded receivers, apply, function captures, Function.info and export
queries in native and actor programs with one, two and four workers.

### Primitive names in a project with a colliding source module

A user-defined :"Elixir.erlang" displaced :erlang.is_atom/1 from the
adapter table. Give primitive modules their existing adapter keys and
use the printed source spelling for the other module when that spelling
is free. The primitive-modules comparison now calls both implementations
directly, through apply and through captures. It also calls Enum and
:Enum in the same program. Both profiles matched pinned Elixir, including
one, two and four workers. The reachability check requires both Api and
:Api under their ordinary printed names.

### Empty modules in configuration

A configured module can exist without contributing a function
definition. The direct compiler now checks its source declarations
as well as linked definitions. The larger reflection inventory also
contains library names without implementations, so membership there
alone cannot establish that a configuration value is callable.

With MyApp.Empty as both the handler and a label, only the handler
became a receiver. The module_info/0 export query returned true,
the run/0 query returned false and apply raised UndefinedFunctionError
with the original module, name and arity. Native execution and actor
execution with one, two and four workers matched pinned Elixir. A
declaration for :"MyApp.Empty" in place of MyApp.Empty triggered the
complete missing-module diagnostic from decision 0011.

### Configuration receiver coverage

The compiler follows module positions in apply/3 and export queries
through local bindings, helper arguments and returns. This includes
keyword and map projections, successful application environment
fetches, tuple fields and keyword selections from snapshots. It traces
the supplying assignment after a rebinding and distinguishes identical
atoms stored in different fields. Variables that supply both an
application and a key retain their correlation.

The startup analysis follows local bindings, conditional keyword
lists, finite choices for Keyword.put and application keys, and
branches that write different settings or keyword fields. This
includes case and cond clauses with local assignments and shadowing.
An unconditional replacement removes the previous choice. A branch
that leaves the original value in place retains that choice.

### Configured via directories

In a via address, only the second field supplies the directory module.
The key can hold the same atom without becoming a module reference.
A helper taking the address retains that distinction. The compiler
checks missing and unbounded names before lowering directory callbacks.
An unbounded runtime-only setting once produced a generic registration
error when :gen_server.start/4 ran without an earlier lookup. The
regression test checks the complete configuration diagnostic directly.

The storage layout includes the initial atom needed by the startup
loader. Dispatch after startup uses the surviving choices and any
additional ordinary writes. A test replaces an unavailable initial
module on both startup branches and distinguishes the two directories
by the registered key. Both branches matched pinned Elixir for
GenServer.start/3, :gen_server.start/4, lookup, state and cleanup at
one, two and four workers. A side effect in the key ran once.

A separate actor test selects a directory from a fixed keyword list
by bracket access, Keyword.get/2 and Keyword.fetch!/2. All three
lookups matched the reference at all three worker counts. An adjacent
unavailable module name remained data. The test checks the entire
missing-module message including the selected path. Narrowing requires
a known entry in an immutable list. Computed projections and arbitrary
writes still need further work.

An inline lookup originally lost the selected field before the analyzer
saw the address. Keep computed providers in the tuple until the analyzer
can associate a field with that position. The bracket lookup now matches
the local binding, including the error path for a missing directory.
The 32 project entries containing via addresses matched the separate
reference on stdout and stderr with one, two and four workers each.
Ordinary writes and keyword lists changed at startup remain outside
this particular refinement.

### Startup changes to a directory in a keyword list

For a literal keyword entry present at build time, use the final
startup assignments to determine the possible directory modules.
Check this path before lowering the lookup. Keep the resulting
type on the binding. Changing the return type recorded at a shared
Keyword.fetch!/2 call caused recursive analysis to fail to stabilize.

An actor regression replaces an unavailable initial directory,
selects between two implementations at startup and looks up the
chosen one by bracket access, Keyword.get/2 and Keyword.fetch!/2.
Both branches matched pinned Elixir on one, two and four workers.
Missing or unbounded directories produce the complete configuration
diagnostic with the key path. An adjacent label remains ordinary data.

Track writes when lowering ordinary and batch environment updates.
If a program writes a setting with projected startup values, exclude
that setting from startup specialization and repeat analysis. Each
additional pass excludes at least one more setting. The data regression
exercises both writes with unchanged storage layouts and checks the
resulting case arms. Those arms still worked in a control compiler
that ignored the exclusions. Two other controls detected the fault.
The control compiler accepted a missing directory after an ordinary
write and after a batch write. The normal compiler rejected both.
A directory whose possible modules are no longer
known still fails compilation. Computed writes and keyword entries
without a known initial value need separate support.

### Configuration diagnostics on December 18, 2026

Enforce EXN-CONFIG-MODULE before qualifying Phoenix. Check missing static and
startup modules and unbounded runtime choices against the full guidance in
decision 0011. Coverage includes apply, export queries and configured via
directories, including inline and forwarded fixed keyword entries and startup
replacements of known atom fields. Finish unrestricted writes, computed
projections, remaining module consumers and normal project adoption per the
owner decisions of 2026-12-05 and 2026-12-06

### Module roles on December 18, 2026

Prioritize module-reference metadata in the Rust compiler. Child
specification calls follow the callback in literal, saved and forwarded
pairs, preserving identical atoms in the argument and overrides as data.
Static and dynamic export queries distinguish Api from :Api and recognize the
module_info exports of empty modules. Direct calls, forwarded calls and apply
with explicit or saved argument lists preserve the exact receiver atom.
Captures retain that identity for equality, reflection and invocation.
Primitive adapters and source modules also honor the exact atom in both
directions. An uncaught missing-module error can suggest a matching export
while the rescued message stays unchanged. Api and :Api can both define the
same public function in one program. Primitive names remain available to
Erlang when a source module uses their Elixir spelling. Directory roles
follow with bindings and the selected fields of literal tuples, lists and
atom-keyed maps. Source roles distinguish callers, struct tags and receiver
arguments from ordinary atoms, including directories in saved asynchronous
requests. Standalone and Mix compilation now use the expansion environment to
resolve aliases introduced by macros. A reached apply/3 or export query
follows configured modules across local bindings, branch results, helper
arguments, return values and computed keyword or map lookups. Boot
configuration checks both startup choices, including inherited defaults and a
handler captured before rebinding. Finite write keys preserve each possible
handler. Local and conditional application reads retain module roles through
fetch results and environment snapshots. Helper arguments and results
preserve finite choices of applications and keys. Logger registration tracks
the handler module separately from the ID and options. Direct and forwarded
apply/3 calls select exact fields of immutable configured callback pairs.
Registry.dispatch now tracks the module in direct and forwarded callback
tuples separately from the extra arguments. Logger.Utils selects configured
translators through a policy map and recursive list patterns. Direct case
selection distinguishes rows even when two name the same module. The proof
survives primary filter storage and dispatch. Replacing the policy field
invalidates it. Preserve ordinary atom equality. Type::Atom already carries
an AtomSet (4b6d93b). Supervisor tracks bare and paired child modules and
explicit startup tuples through locally bound lists of literal shape. The
supervisor plan also confirms the alias in each selected child_spec startup
tuple. Unused callbacks and equal data atoms retain value roles. Forwarding
keeps the callback module separate from its arguments. GenServer and
gen_server startup track the callback separately from registration and state.
The via directory is also a receiver across inline, locally saved, forwarded
and helper-returned forms. The key stays data. Spawn and timer calls preserve
module roles across forwarding, with the function atom specialized
separately. Keep atom sets out of emitted Rust.

### Literal tracking and instance sharing on December 18, 2026

The 146 entry points produced identical packages and the same 134
analysis restarts. The earlier atom and shared helper comparisons
each matched generated Rust in 1,626 pairs across 439 checks.

The literal join and return comparison stopped at the first difference
in Base64. A second pass checked the complete paired inventory. Of
1,626 pairs, 1,612 matched byte for byte. Seven programs differed in
both profiles. Reviewing every changed line identified four causes.

- Base64, path handling and two process I/O programs gained twelve
  duplicate error arms per profile. The catch layout fix below removes
  the duplicate conversions.
- A missing atom in the map iterator example caused a scan and key
  encoding for every stored entry. A union key can use direct lookup
  when it contains the query's storage layout. Keep the fallback for
  compatible composite keys with different representations.
- String splitting renumbered three tuple types and their corresponding
  union alternatives. Each caught term still maps to its original
  payload type.
- Unicode rescue reordered two groups of three distinct downcasts.
  The type and payload pairing stayed the same.

All seven programs passed separate pinned comparisons in both profiles
after the fixes. The map regression requires two direct lookups for
present and absent atom keys. The previous compiler emitted a scan for
the absent one. These results cover the comparison milestone. Each
new consumer of atom knowledge still needs its own verification.


### Saved scanner requests and registry callbacks

A tuple can travel through local copies and helper parameters before an
I/O request or a registry dispatch. Follow the parameter position for each
protocol. Only a matching callback tuple contributes a module receiver.
The function selector can specialize a call while retaining its data role.
Rebinding the request, passing a second identical tuple in a different
argument or defining a project module named Registry must not change this.

Two scanner modules and two function selectors travel through helpers
that swap the argument order. The prior compiler rejected the request as
unresolved. All 19 observations now agree with pinned OTP at one, two
and four actor workers. The generated program contains no original
definitions, original expansions or unmeasured macro functions.

The receiver analysis now follows chained assignments, helper returns,
static apply/3 and both request envelopes and io.requests/2 lists.
It follows the request's module and function fields only when their
consumer expects that protocol. Registry.dispatch can use the Erlang
module :via as a callback. Only a server address treats the next
field as a directory module.

The expanded scanner comparison covers 29 observations including
two callback modules. The device comparison also covers empty batches,
nested output, newlines and successive reads. Both match pinned OTP
with one, two and four workers in both profiles. The batch helper
sends one message to a process device. These checks do not cover
all terminal request types or a host terminal as the default device.

An immediate call through &:io.request/2 or a saved copy of the
capture previously failed with EXN-TYPE-UNRESOLVED. The receiver
pass now uses the same signature as closure lowering. It checks
the invoked arity and follows versioned bindings. A different
function assigned to the same variable cannot inherit those roles.

Both captures and a macro wrapper agreed with pinned Elixir on all
19 scanner observations at one, two and four workers. The source
location test distinguishes the module from identical selector,
prompt and payload atoms. It also checks a copied capture across
rebinding, a changed target and an arity mismatch.

### Data atoms and module parameters

The direct frontend records module receivers separately from data atoms
used for literal specialization. A selector, constant map key or :eof
pattern still contributes to instance selection. It no longer causes
the configuration analysis to collect receiver origins for that argument.
A helper that returns a callback tuple keeps the module and selector
positions distinct. Only calls that feed a protocol contribute source
receiver sites.

The earlier implementation marked the parameter of parse(:eof) as a
module. The focused test reproduced that error. The corrected compiler
passed 159 CLI tests. Across all 248 project source entries the original
and revised direct compilers produced byte-identical packages and
diagnostics with an unavailable runtime search path. This comparison
covers the role change alone.

### Configured function names

A known atom can reach function_exported?/3 and erlang.make_fun/3
through a configuration read or local binding. Use an exact singleton
for a known name and for a capture owner. Keep argument evaluation in
order. An unrestricted runtime name still requires a diagnostic even
if its default is a known atom.

The project test checks an existing function, two absent functions
whose names look like modules, and a call through the resulting
capture. Only the callback configuration path is a receiver. The
independent native output agreed with pinned Elixir. Negative probes
still reject a missing configured owner, an unrestricted selector and
three mismatched captures after an export query.

### Catch layouts

The wider literal comparison found repeated Rust match arms for errors.
For example, two distinct atom sets in the second field of a tagged tuple
can reach the same exception handler. The analyzer needs both inputs when
joining the reason types. The emitter only needs one conversion for each
error kind and storage layout. Keep the join inputs and index the runtime
variants by representation.

A focused regression saw three arms for two tuple reasons and one atom
reason. Both targets now emit a plan with one tuple arm and one atom arm.
The existing collection and project comparisons still test the actual
values delivered by the error handlers.

### Captures through a variable

The Rust frontend lowers `&owner.id/1` through the existing
`make_fun/3` implementation when the owner is a variable. The
capture uses the value bound at that point. An alias or a parameter
can supply the owner. Another argument with the same atom stays data.
For a captured I/O request, only a matching invocation gives the
callback in the request tuple a module role.

The independent Erlang comparison invokes the capture, checks its
module and compares it to captures with matching and different
names. The actor test uses the variable capture to find a literal
capture in an ordered ETS table. For `&owner().id/1`, Elixir instead
expands a local closure. The comparison checks that two calls evaluate
the owner twice and report a local function.

### Configuration and capture owners

A resolved capture keeps its first operand as the module subject in
the lowered graph. This allows the configuration pass to trace a read
through a helper argument. The evaluator checks the configuration
before looking for an implementation, so a missing configured owner
reports the setting that supplied it. Startup assignments can replace
that setting.

The independent project test compares `&owner.run/0` with a capture
created by `:erlang.make_fun/3`. Both call the same function. The
receiver report identifies the two owner settings and the module
used in an export query. Neither the equal data setting nor a
function selector becomes a module. Replacing either owner with a
missing module produces `EXN-CONFIG-MODULE`, as does an unbounded
owner selected at startup. An unchecked variable capture with two
possible owners still fails with `EXN-TYPE-UNRESOLVED`.

### Exception constructor owners

A variable in `reraise owner, __STACKTRACE__` can hold a module.
The compiler resolves a known atom as a call to the module's public
`exception/1` with empty options. The module operand stays in the
lowered program so its effects run before that constructor. A computed
owner in the independent fixture prints once on both targets.

The source role reaches the owner through a helper argument. The
identical ArgumentError atom passed as data keeps its value role.
The native and actor programs produce the pinned message and original
source location. A receiver with two possible exception modules
currently reports `EXN-TYPE-UNRESOLVED`.

Plain `raise owner` keeps the normalization call until the argument
type is known. The constructor can receive an empty options list
for an explicit module such as ArgumentError or a user exception.
Both targets preserve variable text and existing exception structs.
In particular, an ArgumentError atom in a custom exception's data
field has no module role. The regression also rejects a fabricated
stack and one retained from a previous handler on both targets.

### Map inspection and shared storage

Checking a type once per Rust representation skipped the second of
two nested maps when their keys had different sets of possible atoms.
Keep one renderer per representation and validate each distinct type.
A key set that excludes `__struct__` permits ordinary map inspection.
The regression checks both orders, the unknown atom case, and an
integer value at the tag key. The safe-first pair exposed the skipped
check before the fix. This alone leaves two Erlang survey cases where
a shared call widens its keys.

A numeric value at `__struct__` stays numeric when an update adds
a different key with an atom value. Preserve this fact through
updates and merges only while the map cannot carry an atom tag.
For the bundled `:proplists.to_map/1`, atom entries and pair keys
bound the result keys at a particular call. Keep the shared fold's
return type intact and narrow the result at that use only when
the representation agrees. An ordinary atom in that key set does
not acquire a module role.

Regression coverage includes dynamic writes, merges and branch
joins that can introduce a tag, and both atom and pair properties
named `__struct__`. All five still fail inspection. Numeric tags
and ordinary properties now pass.

### Directories first assigned at startup

The compiler can now follow a via directory when runtime.exs adds
the directory field to an existing list or creates the entire setting.
It analyzes the loader first when it needs an initial keyword layout.
Only a nonempty update reaches the final merge. An optional write
alone cannot establish a missing field. Replacing the parent with a
scalar invalidates an earlier field assignment. Application writes
still invalidate a startup specialization.

For both new cases, both directory choices return the same results as
pinned Elixir 1.20.5 and OTP 28 with one, two and four actor workers.
An equal atom in the label field stays data. Missing and unbounded
providers produce EXN-CONFIG-MODULE for the directory path.

An isolated Keyword.fetch!/2 keeps the configuration path through
a forwarded address. The compiler records the native helper's
identity before naming specialized calls. A project definition with
the same module, name and arity receives no such treatment. The
directory tests check both cases and both orders of replacing the
parent setting and assigning the field.

### Heterogeneous application snapshots

When one setting was an integer and the handler was an atom,
Keyword.get on a snapshot joined the two types. The compiler then
reported EXN-TYPE-UNRESOLVED for apply/3 before it had a chance to
check the configured module. The same failure affected a forwarded
snapshot and a forwarded key.

Keep the keys on each tuple variant in the snapshot. For known keys
only matching variants contribute to the lookup result. A dynamic
key still checks the entire list. A pair with an unknown key widens
its variant, even when it shares storage with a configured entry.
The key itself never acquires a module role.

The three missing-handler checks require the complete diagnostic in
decision 0011. A single helper also reads a handler, an integer, an
ordinary data atom and an absent key. Both targets matched pinned
Elixir with one, two and four workers. The test includes a runtime
key, an alternate default type and prepended duplicate and new keys.

### Converting and updating configuration maps

The compiler follows the selected field across Map.new/1,
Map.to_list/1, Map.fetch/2, Map.pop/3 and Map.pop!/2. It checks
application writes at the path used by the call. This includes
whole settings, nested records, keyword entries and batch updates.
Integer and float keys cannot replace an atom field. An unrestricted
atom key can. The unbounded-module diagnostic distinguishes an
application write from a startup configuration expression.

A field's type describes successful lookups. It does not guarantee
that the key is still present after a removal. Rebuilding the storage
layout after deletion lost the owner PID in a telemetry handler and
used the wrong Rust union variants during Logger restoration. The
compiler keeps the storage layout and handles missing fields at the
lookup. Map.get returns the default and dot access raises KeyError.

The regression compares 12 lines with pinned Elixir for both targets
with one, two and four workers. It covers caller-supplied keys,
repeated removals, inspection, a caught KeyError and a missing module
used only as data. Both targets must reject eleven missing handlers
with the full diagnostic and one unbounded application write with
the selected key path.

### Local copies and pattern bindings

A local map can copy a configured module into a different field.
Keep the configuration path when that field reaches a receiver,
including through patterns, keyword writes, tuple results and
helpers. Resolve parameter keys at the call site. In particular,
writing a missing module under a label leaves a valid handler alone.
A right-hand map literal replaces its fields even when assigned
to a variable before the merge.

The extended comparison now checks 18 lines on each of the six
runtime configurations. Both targets reject 16 missing handlers
and the unbounded write. The tests include a helper choosing
between two fetch results, keys supplied to a keyword update, a
map pattern after a merge and a deleted field with a default.
The emitted reports still name only the handler under the live
setting as a configured receiver.

### Collecting pairs with different layouts

A single list can hold pairs with different key and value types.
The map collector accepts each two-element tuple variant and
converts both fields to the output layout. Each possible starting
map contributes its existing fields. Collection still rejects a
non-pair, a three-element tuple or a target that can be an integer.

The 71-line collection test matched pinned Elixir on native and
actor targets with one, two and four workers. It includes repeated
keys, nested stop reasons and map seeds selected at runtime.

### Dispatch after collecting pairs

A map consumes a list from left to right, so the final value for a
key wins. Keyword.fetch! selects its first occurrence. Preserve the
ordered pairs from the original binding to tell these operations
apart, even if the key is held in a variable. A selective comprehension
can rename a configured entry without changing the diagnostic path.

The first comparison covered 26 output lines on both targets, each
with one, two and four workers. Both targets rejected 24 missing
handlers with the complete diagnostic and an unbounded write with
the selected path.

### Selecting handlers inside a callback

Track the source of each key and value when a unary callback collects
pairs into a map. An earlier callback can invoke a missing module even
when its result is overwritten. A filter that rejects the current pair
leaves the old handler in the destination. The tests cover dispatch on
the pair key, value and a captured argument, including a closure stored
in a variable.

A keyword can contain the same key twice, even when loaded through
Config.Reader. The position of the entry matters independently of its
atom value. Record each occurrence within the selected field so a
separate configuration call that adds another key cannot move the
receiver to an unrelated alias. Required startup merges preserve the
relative order of untouched keys.

Both targets matched 43 lines of output from pinned Elixir with one,
two and four workers. They rejected 39 missing handlers and an
unbounded write. The reachability report selects nine exact paths
and distinguishes the earlier and later aliases of the same module.
Arbitrary callback bodies, conditional writes and computed filters
still need wider coverage.

### Duplicate keys introduced at startup

A call in `runtime.exs` can replace an earlier handler with two
entries for the same key. Remove the old entry once per call and
preserve both new entries in order. Keyword lookup selects the first
entry. Collecting the list into a map selects the last. The source
report must identify the corresponding runtime alias in both cases.

Before this change the compiler accepted a missing first handler
and rejected a reachable first handler when the last was missing.
Both targets now diagnose all 41 missing handlers and an unbounded
write, identify 11 receiver paths and match the 45 reference lines
with one, two and four workers.

### Optional keyword overrides

A single optional keyword call can produce two different lists. A
lookup takes the first matching pair within each list. A map collector
overwrites earlier entries within each list before joining the two
possible results. A callback still sees each pair, including values
that will be overwritten. Analyze alternatives separately per setting
so unrelated settings do not multiply the number of cases.

Before the change the compiler rejected two valid programs along
with the two invalid ones. Both targets now distinguish all four.
The larger fixture checks 15 aliases, 44 missing handlers and an
unbounded write. With and without the override, all 47 reference
lines matched for one, two and four workers. Later checks cover multiple optional
writes to the same setting and nested replacements.

### Dispatch from a mixed collection

An unrelated integer field used to make a direct keyword call fail
type checking. The same problem occurred after collecting pairs into
a map. Evaluate the module, function and arguments once, then select
the atom alternative for dispatch. Atom alternatives share a storage
representation, including true and nil. Keep source roles on the
original receiver when projecting that alternative.

The native and actor checks exercise a successful call, missing atoms,
ordinary data and maps containing a field named after the function.
They compare the raw error, the rescued message and the order of
argument effects. The 41 lines matched the pinned reference with one,
two and four workers per target.

The project regression checks 45 missing handlers plus an unbounded
application write and an unbounded startup choice. The source report
selects 15 aliases. Both startup outcomes match the 47 reference
lines in all six runs. An unknown argument list together with an
unknown module remains outside this dispatch path.

### Module references selected from literal maps

A field read can feed a remote call, an apply or a forwarded parameter.
Follow versioned bindings and nested fields to the selected map entry.
Use the original key and map position to find its source alias. A later
write with an unknown key prevents the proof.

In the reachability report for a map with the same Worker alias under
label and handler, only the handler at line 6, column 38 gained a
receiver role. The label at column 21 and a separate inspected Worker
kept their data roles. Tests also cover copies, shadowing, duplicate
keys, explicit lookups, a default argument and dynamic keys.

The unexpanded index requires both a line and a column. Skip generated
maps as well. The binding table is local to one clause. Each projection
can follow at most that many bindings, so a malformed version cycle
cannot keep the compiler in a loop. Literal nesting has no size limit
in this lookup. An atom field can still identify a dispatch owner.
Only an original alias gets an alias role.

## Keyword settings passed through helpers

A keyword lookup uses the first occurrence. Map.new inserts pairs in
order, so a map lookup uses the last. A conversion inside a helper must
wait for its caller to supply the ordered list. This also applies to a
list captured by a callback. Retain the parameter and its projections
until that point.

For successive conditional writes, track the possible orders for each
field. An unrelated write leaves that field unchanged. Test a missing
initial setting, different key sets, a mandatory first write and a
captured lookup. Both targets must select the same aliases.

Use the full key path for source positions inside nested settings.
On both targets, the equal-valued nested aliases selected by keyword
lookup were at column 41 on lines 2 and 4. The map lookups selected
column 62 on those lines. The nested project matched pinned Mix in
24 executions across the two targets and worker counts 1, 2 and 4.

## Ordinary application writes

A list element type can merge the values of handler and label. Keep
the key with the value until a helper's arguments are known. Record
the writes that reach the application environment, including batched
writes and the actor controller's argument references. Then check
the fields that can supply a module at a dispatch.

The original compiler accepted a missing handler passed through a
variable, a helper or a Keyword.put that changed only the label.
A computed atom also bypassed the diagnostic. Both targets now report
EXN-CONFIG-MODULE at the same key path. They accept a missing module
used only as a label or replaced before the application write.

### Duplicate keys in ordinary writes

Remember which entry supplies the first and last value when a list
is written directly, passed through a helper, or concatenated. A
list of lists retains its outer boundary until Enum.concat consumes
it. A computed last handler must identify the application write as
its source. The analysis revisits callers and callbacks when a
summary changes.

The initial stored settings test covered 17 diagnostics and four successful
entries on each target. Four separately compiled entries matched
pinned Mix in 24 runs across both targets with 1, 2 and 4 workers.
The generated manifests contained no original functions, macro
expansions or unmeasured macro functions.

### Successive writes to the same key

Write a valid first handler and a missing last handler, then invoke the
first. Replace the list with the handlers in reverse order and invoke
the last through Map.new. The compiler previously joined both writes at
both reads and rejected this sequence. The native and actor programs
now match pinned Mix with 1, 2 and 4 workers.

Walk straight-line control flow backwards. A complete replacement stops
earlier writes from reaching the next read. Associate each projection
with the read that obtained the snapshot, even when the program saves
it until after another write. Keep the conservative union for uncertain
branches, recursive writers, escaping callbacks and possible concurrent
writers. Retain the key path when a field had no initial value.

The focused matrix accepted 12 valid programs, reported 32 missing or
unbounded module errors and rejected four calls with unresolved types.
The stored settings regression script checks six successful entries per
target and 41 diagnostics across both targets, including a spawned writer.

### Settings copied into another key

A receiver can come from a setting copied into another one, including
a single field under a different name. Follow the selected path back
to each source. Keep a set of visited projections so a cycle of copies
terminates. Overwriting the handler removes that dependency. The label
remains data even when its value is identical to a callable module.

Before this change, both native and actor builds
accepted a missing handler copied directly or through a field, and an
unbounded runtime handler. Both targets now report the source setting.
Tests cover copies through an intermediate key, a cycle, first and last
selection, unrelated fields and overwrites. With the same handler at
four sites, the only receiver aliases were on lines 2 and 4 at column
35. The valid program matched pinned Mix in six runs.

### Equality filters in map comprehensions

A literal, a local binding and a helper argument can all select the
same key. Preserve a symbolic argument until the call supplies it.
If the result retains the original key, an unrestricted filter cannot
move a label under the handler key. If it renames a selected field,
check every value the filter could select. Keep the seed when the
key can be absent. A known match replaces the seed.

The original compiler rejected the missing handler for a literal
filter and accepted the same program with a bound or computed key.
Both targets now reject all three. The valid program chose aliases
at line 2 column 59 and line 3 column 65 and matched the three lines
from pinned Mix in all six runs.

### Helpers that return pairs

Follow a direct chain of helper calls back to the arguments of the
comprehension or Enum.into callback. Parameter versions belong to
each separate helper. A reordered key and value must keep their
positions. Stop on recursive calls or expressions that cannot be
resolved by substitution.

Each target used to accept four missing receivers in these probes.
Each now reports all four and accepts four valid controls. The
combined program printed the same five lines as pinned Mix across
both targets with one, two and four workers. The two receiver
locations in the configuration stayed unchanged.

### Excluding a key

Both != and !== can exclude a key from an ordered keyword list.
Carry a helper's comparison to its caller, preserving fields shared
by both outcomes only once. The last surviving write wins. Keep
a seeded value when no row survives.

Ten probes on each target found five missed handlers and one
spurious error per target before the change. All twenty outcomes
now agree with the expected selection. The valid program matched
eight lines of output from pinned Mix in all six runs.

### Choosing between a configured default and an application write

A straight-line replacement of a keyword field can make the
configured default unreachable. Require evidence of a replacement
at each reaching write and no earlier read. Keep startup choices
for optional writes, escaped writers, copies, and layouts that
might contribute independent map fields. Distinguish uses of a
shared write helper by their call sites.

Expanded arguments can lose their own locations. Use the original
call, parameter index and resolved atom to restore the alias site.
Carry that site with the written value through helper calls.
Only a selected argument is a receiver. An identical label in the
same call stays data. An overwritten config alias loses its receiver
flag even when the replacement names the same module.

The old diagnostic named Missing.Default even after unconditional
replacement. The new checks require Missing.Handler when that is
the replacement, and Missing.Default on an earlier read, a saved
application snapshot or a conditional write. Both compilers
passed their Rust tests. Both targets matched all seven lines of
the pinned Mix program at one, two and four workers. The source
report selected seven argument sites and excluded the label.

### Nested environment reads

Passing the result of Application.fetch_env! directly to
Keyword.fetch! used to keep a stale default that disappeared if
the read was first assigned to a variable. A nested expression
that can only read the setting contributes all possible reads.
An embedded writer or a call that can change it still requires
an evaluation order.

The regression uses two independent settings. Its control may
skip the replacement and must still report the missing default.
The combined program selected nine receiver arguments. All six
runs matched the nine lines printed by pinned Mix.

### Removed fields and literal keyword arguments

A whole-list assignment can remove a handler. A subsequent
Keyword.get then returns its own fallback. The previous contents
of that setting must no longer trigger a missing-module error.
When the new list has a single computed key, the written value
can supply the handler. Keep checking that value for every field
it can supply. An optional write can still leave the old handler.

The source index now retains literal alias positions within
keyword arguments. For each nested list require the same keys in
the same order in the original and lowered forms. Confirm the
resolved name against the source occurrence before assigning
the position. An identical atom under label stays data.

The compiler previously left both occurrences unmarked. Direct
and batch writes now select only the handler at line 30 column 52
and line 32 column 78 in the stored-settings regression. A closure
reading after a write still reports a missing module. The combined
program printed the same fourteen lines as pinned Mix on native
and actor builds with one, two and four workers. The focused tests
include a missing replacement under a computed key and a conditional
write that can retain the default.

### Replacing a whole setting

The old check rejected empty lists, deletes and batches containing
another setting. It also accepted a missing last handler passed to
Map.new when a computed key appeared between two literal handlers.

Keep the list and the read demand for each setting within a batch.
A delete or a complete replacement removes the previous fields. A
saved read before a delete can still observe the original handler.
A computed key might supply the requested field unless a literal
key takes precedence. Keyword.get selects the first match. Map.new
selects the last one.

Both targets diagnosed the missing last handler. They selected
three exact alias locations and left an equal label atom unmarked.
The handler and the fallback print different results. For both
values of the computed key all seven lines matched pinned Mix on
both targets with one, two and four workers.

### Handlers between the first and last rows

A reader that visits every matching pair can call a module that
neither Keyword.get nor Map.new would choose. The old check accepted
a missing handler between two valid entries. Pinned Mix reached
Missing.Middle.run/0 when the computed key was handler. With label
as the key the same comprehension called only the two valid handlers.
A list with three literal handler keys always reached the missing one.

Retain the source of each row through the generator pattern or the
built-in Keyword.get_values call. Check the matching values even when
the two endpoints are valid. A separate control reads both endpoints
from one batch and leaves the intervening alias unmarked. For an
argument containing a variable key, match the source location before
relocating its values. For a call key also require the name and arity.
A literal map that replaces a deleted setting can supply the handler.
The same module under a label in the map remains data.

Both targets rejected the three missing middle handlers and passed
the two endpoint controls. The combined regression checked eight
receiver positions and a separate handler location in the map. All
twelve runs matched the twelve output lines and stderr of pinned Mix
with the computed key set to handler or label, on native and actor
targets with one, two and four workers.

### Helpers that read and write a list of modules

A helper can supply the list, the field name or the handler itself.
A generator or Keyword.get_values can reach repeated entries that
neither endpoint lookup would see. The compiler previously accepted
a missing middle handler through both a reader and a writer. Pinned
Mix called the missing module. It also called the module selected
by MODULE when a writer accepted an unrestricted atom.

Keep the selection until the call supplies the arguments. Track
each direct getter at its call site. A startup read of label may
precede a write that replaces handler. It does not read the old
handler or the new label. A saved snapshot still sees the old
handler. A runtime key must cover every matching entry.

Both targets checked 17 selected locations in the combined program,
including the startup label. Separate entries checked the two
endpoints, an unbounded handler, a saved snapshot and positive and
negative key filters. The focused script passed 50 checks across the
two targets and the earlier stored settings script passed all 89.
The combined program matched pinned Mix on all 27 output lines and
stderr at one, two and four workers for each key on both targets.

### Reading edited keywords

Keyword.put replaces just one key. A handler on another key stays
reachable. Keyword.delete with two arguments removes all entries for
the supplied key. Keep these exclusions when iterating either pairs
or the result of Keyword.get_values. A value inserted from a second
setting retains that setting as its source.

Before this change both targets accepted a missing configured
handler after put on a label. They also missed an inserted handler
from a second setting and incorrectly rejected a list after deleting
its handler. Pinned Elixir called Missing.Default and Missing.Second
respectively and yielded no values for the deleted handler. Both
targets now agree on which configuration entries supply modules.
A local, unconfigured literal passed to apply still follows ordinary
runtime dispatch under decision 0011.

The extended script passed 60 checks and the stored settings script
passed 89. The two key choices again matched pinned Mix in all 12
native and actor runs, including stderr.

### Iterating values selected by the caller

When the caller passes Keyword.get_values into another function, the
loop consumes modules directly. Previously the compiler only looked
for pairs at that parameter. It accepted both a missing startup
handler and a missing middle handler that pinned Elixir called.
Carry the distinction through forwarding functions until the caller
supplies the list. Preserve the selected configuration location even
when another entry contains an equal atom.

Both targets rejected the missing and unrestricted handlers. The
valid label identified only the expected alias. The 68 checks and
89 stored settings assertions passed. Both key choices produced the
same 29 lines and stderr as pinned Mix on both targets with one, two
and four workers.

The preceding default Nix compiler also emitted the same Rust,
Cargo inputs, reachability and source maps as the focused compiler
for all 60 native and 202 actor programs. With only Nix on PATH it
built the binary codec and GenServer defaults examples. Both matched
pinned Elixir with an empty runtime PATH, including the actor's
compile-time output and runtime output at all three worker counts.

### Endpoints and reductions over selected values

List.first, List.last, hd and list patterns can supply a module.
The first and last values can have the same spelling at different
locations. Attribute each endpoint to the corresponding expression.
Track the input to a reduction separately from its seed. The source
runs before the initial accumulator. For an into comprehension the
seed runs first. Pinned Elixir confirmed both orders.

A projection with no known origin must retain its atom layout when
used in a write. The initial implementation lost that fallback when
a helper took the first element of an ordinary list. Pinned Mix called
the module from MODULE in ten variations, including writers and
readers in separate helpers. The revised compiler rejects unbounded
choices while preserving the original location of a literal handler.

Plain lists need the same treatment. A review found that a write to
a list could leave the startup rows active. Pinned Mix called Missing.W
from the new list while the compiler accepted the startup handler.
The compiler now checks the written elements. It uses the element type
when the write has no individual row information. The new probes also
exercise the difference between taking a tail after Keyword.put and
after Keyword.delete. A put prepends a pair. After deletion the first
surviving pair belongs to the old list. A snapshot read before a later
write keeps its original order when the write cannot reach dispatch.

List.first evaluates its arguments in order, including a fallback.
Reading and discarding a direct getter result adds no module demand.
The tests distinguish a discarded read from a saved result invoked
after a replacement. A copied element retains its original location.

The 130 focused assertions cover both targets. They include first and
last positions, a missing middle value in a reduction, direct and
forwarded writes, and equal literals at both ends of a list. All 89
prior stored settings assertions and 16 positive compilation checks passed.
The executable produced the same 31 lines and stderr as pinned Mix in all 12 comparisons.

### Source roles in the default Linux AMD64 compiler on December 19, 2026

The 262 entries in `projectSourceArgs` cover 213 source files. Run
`explain-reachability` with each file, target and entry point using
the default compiler with an empty command search path. Removing
`source_aliases` from each report must give the complete reachability
object emitted for that application. All 262 matched. The standalone
compiler also reproduced the generated Rust, Cargo files, source maps
and reachability reports from the focused compiler for all 262.

For an independent check, use Elixir 1.20.5 with OTP 28.5.0.8 to
parse each distinct file with columns and token metadata. Run
`tests/parser/alias_oracle.exs` separately on the same files.
It compiled all 213. Join the quoted positions and trace events
by file, line and column, using file and line for module definitions.
Keep distinct module names at the same definition site. One
`defimpl` defines both the Integer and Float implementations.

| Source of the module name | Distinct occurrences |
| --- | ---: |
| Alias reference events | 3,216 |
| Defined modules | 438 |
| Literal directive targets | 15 |
| Total | 3,669 |

The quoted forms contain 3,662 alias nodes. Five `as:` bindings
introduce names and five quoted references are template data.
The two calls inside `unquote` in the before-compile fixture still
count. Ten definitions use explicit atoms and seven implementation
modules come from six `defimpl` forms. These account for the
difference between alias nodes and reported occurrences.

Classify calls, structs, definitions, directives, behaviours and
`use` by their enclosing form. The two child IDs are names. Other
argument occurrences are values. Comparing file, line, column,
module atom and role for each program gave 4,625 matches including
repeated targets. Across distinct source sites there were 2,223
confirmed calls and 48 confirmed struct uses. A source call only
counts as confirmed if expansion keeps the same module and site.
For example, a Process call rewritten to an Erlang primitive
retains its source role without that confirmation.

Of the 636 value occurrences, 297 supply a receiver. In 43 program
reports the same module atom occurs both as a receiver argument and
as an ordinary value. The source and trace checks establish the
names and syntactic roles. The paired positive and negative handler
tests establish which values can actually supply a receiver.

The default compiler built the binary codec and the GenServer
defaults program with only Nix on the command search path. The
executables matched the separate reference with an unavailable
command path, including both output streams and all three actor
worker counts. The compiler and both programs passed the build
input and runtime closure checks. The validator uses the pinned
PCRE2 10.50 fork. The separate runtime serializer uses PCRE2 10.47.

The preferSafe compiler produced the same 262 complete reports as
the default compiler, including every occurrence and receiver flag.
A separate control found an outstanding precision issue for fixed
lists. Selecting the second item of a list with a missing first
module can reject the program even when only the second item is
called. The same problem affects List.last after tl. Preserve the
selected position while retaining all possible rows for a recursive
walk.

### List positions and recursive calls

A pattern can discard the first module and call the second. A
two-item prefix can bind the suffix starting at the third. Carry the
position through helper calls and keep each write separate from the
startup list. A tail call can revisit the same helper with a shorter
list. The analysis stops adding offsets once it reaches the longest
known list. A joined element type without a known position can still
supply any element.

Pinned Mix called the second module after a missing first entry and
the last module after a two-item prefix. A recursive walk called
both valid handlers before failing on Missing.Late. The original
compiler rejected the valid selections and missed that final call.
The new controls check three separate source locations when a walk
visits three equal atoms. Taking only the second item selects one
location. A neighboring variable or local call must match its
original occurrence before the compiler assigns an alias position.

Both targets passed all 34 position checks. Both output streams
matched pinned Mix for two environment values with one, two and four
workers on each target. All 130 overwrite assertions and 89 prior
stored settings assertions passed as well. Keyword.get_values still
needs a separate check because it counts only matching keys.

### Positions after Keyword.get_values

A label between two handlers does not advance the index in the
result of Keyword.get_values. Count the occurrences of the selected
key before each row, separately for each possible order. Defer
selection through a helper until its caller supplies the key. With
an unknown order, retain all possible values for a later position.

The separate Mix probe called the valid second handler in three
forms. Traversing the suffix called that handler and then failed on
Missing.Third. The compiler previously reported Missing.First for
all six probes. Both targets now select the expected source location
or diagnose Missing.Third. The 46 position assertions include these
12 cases. The 13 lines of output and the error stream matched Mix
on native and actor targets for both environment values with one,
two and four workers. All 219 previous overwrite and stored settings
assertions passed.

### Module references in emitted packages

The Rust frontend now writes the source alias array to
`source-aliases.json` in the output directory of `emit-rust`.
Both commands use the same function to classify each occurrence.
`reachability.json` keeps its previous format. A frontend frame has
no original alias table, so that input produces no alias file.

Across the 262 source programs, every new file contained the exact
array from `explain-reachability`. All generated Rust, Cargo files,
source maps and reachability objects matched the preceding compiler.
The separate configuration probe checks three occurrences of the same
module in a single list. The alias at column 40 supplies the receiver.
The aliases at columns 25 and 55 remain data. Both targets passed
all 48 checks for list positions and source locations.

### Reproducing the source comparison

Run `nix build .#legacyPackages.x86_64-linux.projectRoleComparison`
for the default profile. The `independentFrontend` and
`preferSafe-independentFrontend` checks both include the comparison.
The program manifest comes from `projectSourceArgs` and the role
files come from the same Rust compilation as the executable tests.
The separate reference reads the parser suite's compiler traces.
It matches each source by basename and contents, rejecting a missing
or ambiguous match. The trace must include a successful compilation
of every source.

Compare the exact multiset of positions, names and syntactic roles
for each entry. Pinned Elixir must also trace each call or struct at
its corresponding function name or percent sign. These events say
what Elixir saw. To verify what survived Rust expansion, the checker
also requires the observed coverage of 2,223 distinct confirmed calls,
297 receiver arguments and 43 programs using one name as both receiver
and data. Every struct in this corpus is confirmed. Focused tests
check individual forwarding and configuration choices. In particular,
a rewritten Process call can have a trace and no confirmation.

The focused comparison matched all 4,625 rows. Its controls reject
missing, repeated, moved and misclassified aliases, changed names,
invalid flags and omitted programs. Other controls clear confirmed
calls or erase a receiver used alongside an equal data atom.

Both source test builds had 1,354 input derivations each. The
repository walker and the Nix store query produced identical lists.
Only the separate reference contained the VM, Elixir and the two
trace and role oracles. The suite injects these dependencies under
a generated application and under a source test build to verify
that the input check rejects both paths.

### Recursive configuration writes

Follow ordinary and tail calls backwards from the entry. At a branch,
combine the reads that can reach each arm. A whole-setting assignment
stops later reads from observing an older value. For a recursive call
with the same continuation, start with no reads crossing the cycle and
accumulate them until they stop changing. Only the final walk determines
the set of reachable writes. The finite set of read sites bounds the
possible demands.

An empty input can return without a write. Preserve the original rows
in that case and select positions separately in each possible assignment.
A base clause that always writes before returning can replace all the
original rows. An escaped callback or concurrent writer prevents this
proof. The compiler still checks the possible modules in those cases.

The position fixture exercises a base clause that reads the previous
iteration's write. It must diagnose Missing.Inside. For an optional
write with identical handlers, report the original and replacement
occurrences separately. The stored-settings fixture previously expected
the original router to supply a receiver after both calls overwrote it.
Pinned Elixir ran even with Missing.Startup in that position. The test
now checks the two actual sources, then exercises the original router
directly and requires the missing-module diagnostic on that path.

### Receivers in exception handlers

A rescue observes the last assignment completed before the failure.
Walk a protected block backwards, adding handler reads at each possible
failure. A direct literal store cannot raise, so it replaces the value
that a later rescue sees. A possible exception before the store keeps
the startup value live. Fall back to the conservative set when a nested
writer or controller might fail during the assignment.

The separate Mix run raised through Missing.Rescue after the write.
The compiler formerly named Missing.Raw. Both targets now distinguish
that case from raising before the assignment. The position fixture also
uses mutually recursive functions and a forwarding getter. Its 21 output
lines and empty error stream matched pinned Elixir for two input values,
both targets and one, two and four workers.

### Source role verification in both release profiles on December 19, 2026

Both independent frontend checks passed with the source role comparison.
In the default and preferSafe builds, all 262 programs matched the
expected standard output and error streams. The full set of emitted
alias files also matched in each build. The separate emission comparison
preserved the generated Rust, Cargo manifests, source maps and
reachability reports. This completes the corpus comparison. Coverage of
unrestricted configuration writes remains a separate task.

### Separate configuration reads at dispatch

Preserve the specialized function and input expression along with the
configuration path. A caller may pass the same field to several lookups.
Each lookup needs evidence for its own generated branches, including
when the lookup is in a helper.

A generated startup loader executes before the entry point. Separate its
assignments from application replacements when no caller can reenter it
and it neither escapes nor reads the selected value. Shared callees remain
in the caller analysis.

### GenServer directory projections after writes

For actor addresses, keep a field only if each assignment supplies it.
Use the first matching keyword and keep ordinary data in its original
representation. A numeric retry count must not obscure the directory.
A numeric directory cannot borrow an atom from an earlier configuration
or from a later duplicate.

Check the candidates again against the writes that reach each dispatch.
If a lookup loses its evidence, fail at its own span before emission.
In a control build, changing the identity of the third lookup in
`query/0` rejected that expression on line 21 even though two other
lookups of the same field retained their evidence.

The actor program and the separate Mix run agreed on saved and current
values, including a numeric sibling. A registration probe using
`GenServer.start/3` and `:gen_server.start/4` matched the reference
output and error stream with one, two and four workers. The committed
directory tests also cover missing names, unbounded writes, loader
replacements and computed keys used with `Keyword.fetch!/2`.

### Computed directory keys after a startup merge

A keyword read with a computed key can return a value inherited from the
original setting or a replacement from the startup loader. Use the merged
field names and the final choices at each field. A finite key set excludes
unrelated fields. An arbitrary atom can select any first occurrence.
A failed `Keyword.fetch!/2` raises before dispatch. A `Keyword.get/3` can
instead return its literal fallback when a key is optional. Keep the
original call and evaluate its arguments even when a fallback cannot win.

With the previous compiler, the dynamic lookup failed with EXN-GENSERVER
and the finite lookup tried to call the overwritten Missing.Replaced.
Both now select the inherited label and replacement directory. Separate
Mix runs confirmed both choices and the optional fallback. The executable
checks exercise one, two and four workers. A missing unrelated module is
ignored under the finite selector and diagnosed under an arbitrary key.
The fixture compares the complete missing-module and unbounded-module
diagnostics against decision 0011.

### Computed directory keys after application writes

Track the fields common to all assignments separately from the union of
possible fields. Only a complete inventory can bound an arbitrary key.
A numeric value in the first matching row cannot borrow a module from a
later duplicate. Verify fields with omitted candidates against the writes
that can reach each dispatch. A fully covered optional field can disappear
after a whole-list replacement. Its absence needs no extra branch.

The regression uses a dynamic loader, an optional extra key, a stale
application assignment and a final batch replacement with a duplicate.
Only the two first matching module occurrences from the batch supply the
calls. Pinned Mix and the independent actor program agreed on both keys.
The negative controls cover a name introduced on only one branch, a
missing first value followed by a valid duplicate, and a computed module
name written by application code. These cases cover direct keyword
reads. They do not establish completeness for arbitrary transformations
of configuration values.

### Computed directory keys in mixed keyword lists

The type of a keyword list includes every value. A numeric retry count
may share a list with two directory modules. A finite selector lets the
compiler check just the selected fields while preserving the original
list and its full element type. A non-atom first value blocks that key,
even if a later duplicate names a compiled module.

A recursive lookup reads before it writes and swaps the two directories
for its next call. The previous compiler rejected the lookup. Both key
choices now match pinned Mix with one, two and four actor workers. The
source role check covers the two original values and both replacements.
A missing replacement reports the affected key and module. A numeric
first value followed by a module still fails the directory check.

### Fixed directory keys before recursive application writes

An empty startup merge and a merge of only a sibling field preserve the
original directory. Without a startup loader the initial value also
applies until the first write. Revisit these reads when analysis finds
a later write, even if it leaves the storage layout unchanged. Only a
direct lookup can use a field to bound an otherwise mixed result.
A conditional may supply another value.

The no-loader and empty-merge executables agree with pinned Mix. With
one, two and four workers each prints the original directory on the
first call and the replacement on the second. Only these two source
occurrences have receiver roles. Controls reject conditional choices
and numeric first values. Missing initial and later modules have
key-specific diagnostics. Arbitrary transformations of the list remain
outside this proof.

### Initial non-atoms and startup replacements

A required startup assignment of a known module replaces all initial
occurrences of its key. A numeric first value in the initial list can
then no longer reach the lookup. A conditional assignment may leave it
in place. The final list still determines the first matching value of
the key.

The earlier compiler rejected the required replacement. The new check
accepts it and verifies the selected source positions for the inherited
label, the startup directory and both application writes. Both key
choices match pinned Mix in an actor program at one, two and four
workers. The optional assignment still fails. A runtime numeric field
reports the configuration path instead of using the initial module.

### Application writes reached through a spawned function

The spawned writer sends a completion message after replacing both
directories. The parent waits for the message before its next lookup.
This tests the compiler's treatment of a write reached through another
actor without depending on execution order. Both selector values
produce the same output as pinned Mix at one, two and four workers.
The startup merge of a sibling field also runs as an executable at
each worker count. The source checks retain both initial and both
written module references for the computed selector.

### Configured GenServer callbacks in mixed keyword lists

Both GenServer.start and the named Erlang gen_server.start can take a
callback selected from a list that includes integers. Check the same
configuration choices as for a via directory, while using the callback
argument itself for dispatch. Preserve Erlang's leading address and
the order of the other arguments. A registration tuple passed as the
callback is an error.

The previous compiler required a literal callback in all of these
cases. The actor program now selects either of two modules, then swaps
their fields before a recursive call. The state of each server agrees
with pinned Mix for both keys at one, two and four workers. The role
checks include the selected occurrences in the initial configuration
and application writes. A label naming the same module stays data.
Missing and unbounded names report the selected callback path. A
missing initial module overwritten before use does not reach startup.

### Distinguishing omitted callback fields from numeric values

A complete list of keys can include a numeric retry count. Track keys
whose first value can be a non-atom separately from the union of possible
module values. A missing key raises in Keyword.fetch! before startup. A
present numeric value can reach startup and must prevent specializing
that key, even when a later duplicate names a module.

The combined program reads the original setting, starts registered and
unregistered servers, swaps two callback fields and then drops one key
in a final replacement. A second version changes the starting callback
in the loader. Both now agree with pinned Mix on each input at one, two
and four workers. The separate negative control rejects a numeric first
value in an application write.

### Server callback defaults in a configured keyword lookup

Preserve a literal fallback's own source location through the call that
selects a GenServer callback. A caller can supply the same atom as a
label. Keep the fallback separate from configuration writes when checking
which modules must exist. Revisit the fallback when the compiler discovers
a write later in a recursive function.

With the original entry point both keys exist throughout the loop. The
default at line 33, column 71 of the fixture does not supply a callback.
A second entry point drops one key and calls the loop again. The same
alias now supplies the third callback for that key. Before this change the
compiler left it unmarked in both programs. The new test checks both
source reports. The state of each server agrees with pinned Mix for
both key choices at one, two and four workers.

### The implicit nil in Keyword.get/2

When every possible key is present, a get without an explicit default
can still select a finite set of callbacks. Check the initial assignment
before the first recursive write and require that each later assignment
preserves the guarantee. With a final replacement that omits the key, the
VM produced nil and the independent compiler rejected callback dispatch.
The earlier compiler rejected both entry points.

The actor test also passes an explicit timeout to the named Erlang
startup API and checks that the registered process is the returned pid.
The adjacent lookups of identical fallback aliases have different roles.
Only the first is a callback. Unrestricted keys that can select a numeric
field and numeric initial duplicates remain rejected.

### Configuration written from a local keyword list

Track the first value for each literal key while a whole keyword list
is bound or copied. A binding can precede the first access to the setting.
Carry the original alias positions through expansion by matching the
assignment and its key sequence. A field projection cannot inherit the
whole list.

The original compiler rejected a copied list containing a callback, an
integer and a label. Preserving just the field types allowed the call
but attributed both aliases to the equals sign. The actor test checks
the selected alias at column 23 and the state returned by the second
server. A missing module or runtime name now identifies the callback key.
A numeric first duplicate still fails before emission.

### Lists forwarded to a configuration writer

Follow the value parameter of Application.put_env and :application.set_env
through helper calls. Include the known fields in the specialization
of these parameters so two lists with identical layouts can select
different callbacks. These facts are internal to the Rust frontend.

The test passes two lists through the same two helpers. They contain
the same atoms with the callback and label exchanged. Pinned Mix and
the actor executable at one, two and four workers start the second
callback through GenServer, then the first through the named Erlang
server. Only the two callback occurrences supply modules. Missing or
unbounded replacements are rejected at the selected key.

### Reading a list before replacing its callbacks

A direct read can be ignored when the program discards the built-in
IO.inspect result or binds the list to a variable it never uses. Keep
the original read when a final assignment returns it, even if the
name never appears again. A regression test sends that result to a
receiver after replacing the list. Keep untracked uses conservative. A message, a map, an ETS row or a
server argument can preserve the old settings across a replacement.
Tests check the exact key and missing module on each path, both with
a numeric field and with only atoms in the list.

The actor test prints Missing.Stale and starts MyApp.Second after a
write. Only the replacement alias supplies a module. A second test
starts both servers after the write, using a saved list for the original
one. Both states match pinned Mix at one, two and four workers.

### Startup arguments and init/1

The lowered call to init/1 has a placeholder for the startup argument.
Resolve the parameter against the actual argument before tracing the
callback. A saved list can select a module inside init/1 without any
later read of the setting by the parent.

With MyApp.First configured the server prints {:ok, {:first, :probe}}
and reports :done as its state. Missing.Old produces EXN-CONFIG-MODULE
at the callback key. When init/1 prints that atom instead of calling
it, only the server alias supplies a module. Both runnable cases match
pinned Mix at one, two and four workers.

### Helpers returning a configured callback

Retain a returned field projection when the callee has finished lowering.
Use the field selected at the invocation, since another call can observe
a different version of the same setting. A getter can return the whole
list or one of its fields. Preserve the effects of the arguments.

For discarded reads, follow only built-in inspection and known lookup
operations. A helper that forwards its arguments to Keyword.get_values
can feed an unused List.first result. An untracked use still retains
the startup setting. Passing the list through an actor message tests
the difference between a discarded result and an escaping one.

One test calls the label in the original list and the callback after a
write. The other field in each version names an unavailable module.
The program prints the same two states as pinned Mix. The source roles
identify precisely the two selected sites.

### Passing a saved list across functions

An argument can carry an earlier snapshot to a helper even when the
application has replaced the setting. Propagate that fact into the
function instance. Follow chains of zero-argument wrappers when
identifying a getter, with a traversal bound for cycles.

Separate programs check a list captured before a write, a write that
runs during argument evaluation, and a recursive call that sees the
new settings on its second iteration. Another program passes through
two wrappers and starts both the old and the new server. The states
agree with pinned Mix at one, two and four workers.

### Replacing a callback with Keyword.put

A literal key supplied to Keyword.put replaces every prior occurrence.
Keep other fields available and carry the inserted atom through an
application write. Narrow the observed fields only for an input read
consumed directly by the put. A saved input can still be used after
the replacement, including through a message.

Tests use a missing original module, a missing replacement, an
unrestricted computed name and a numeric value. The state and output
of the valid counterparts agree with pinned Mix at one, two and four
workers. A batch write exercises the same source roles.

Calling the same writer with a forwarded setting and an updated
setting can produce two specialized functions. Check the callers of
each store before ruling out the original setting. A whole setting
copied through a getter supplies the source field when the getter
has one known return source.

### Updating a label in the same setting

An update of an unrelated key carries the initial callback forward.
Join every reached assignment before relying on that fact. Leave
copies from other settings and runtime configuration replacements
conservative. The actor check starts the original server after a
label change, verifies its precise source site and rejects a missing
callback at the same key.

### Callbacks in messages sent to self

Track a local send to self as a possible input to subsequent receive
clauses in the same function. Distinguish exact atom tags using both explicit
comparisons and the variants selected by the receive pattern. A list
sent before a replacement keeps the original callback even when
the program never reads the setting again. The test executes the
saved callback, checks its source, then changes the receive pattern
to select a missing module in the other message. Other processes,
helper calls and general mailbox ordering still need separate analysis.

### Arithmetic requirements at private calls

The independent compiler follows a parameter through private functions
whose bodies are direct calls. Integer division and remainder require
integers. Addition, subtraction, multiplication and division accept
numbers. A wrapper can change the order of its parameters or leave some
unused. The warning belongs at the incompatible call, and the analyzer
also reports the operation that can fail.

Pinned Elixir 1.20.5 and the Rust frontend both flag a string forwarded
to integer division. They agree on the position of the first invalid
call. Rust also reports subsequent incompatible calls in the same body.
This analysis does not infer types across guards, multiple clauses or
arbitrary expressions.

The comparison also covers two-element tuples, tuple constructors
and maps. Quoted calls and variables also use tuples internally.
The checks keep a valid numeric expression and an unknown parameter
free of spurious warnings.

### Invalid default arguments

When the expander supplies a default value to a private arithmetic
helper, check that value against the required operand type. Report
the source location of the default argument. Pinned Elixir 1.20.5
and the independent frontend selected the same location for a bad
divisor in a direct helper, a forwarding helper and an unused
default. A valid integer divisor produced no such warning.

### Selecting a local callback

The actor compiler keeps the possible atoms for a guaranteed keyword
field through local bindings and helper arguments. Only dispatch uses
this information. A helper returning a mixed list still has the layout
of the full list. A saved value survives a later replacement.

Match each expanded branch result to its original alias before recording
the receiver. An equal label, a hidden duplicate and an unused fallback
remain data. The checks compare the exact source sites and the states
observed with GenServer.start and :gen_server.start against pinned Mix.

### Computed keys in local lists

A finite choice of keys can supply a callback when every key is
present and every selected value has a finite set of atom names.
The test rejects a choice that includes a number. Both outcomes
of the valid choice print the eager fallback and start the server
selected by the key. The native actor checks use one, two and four
workers and compare with pinned Elixir 1.20.5. After an update,
two different positions can supply the same module atom.

### Local updates that preserve configured callbacks

A local Keyword.put can change retries while keeping the original
callback. Track the source cell and the set of replaced keys together
through bindings and arguments. Check a retained key against the same
application assignments as a direct read. A replaced key can only
select the local value.

The actor test covers both the original and an updated setting, two
successive local replacements and equal names in separate branches.
A saved list still refers to a missing original module even after
a later application write. A computed module with unrestricted input
also fails at the callback path. The valid outputs matched pinned
Elixir at one, two and four workers.

### Required map lookups with computed keys

Map.fetch!/2, :maps.get/2 and :erlang.map_get/2 raise if the key is
missing. When every possible key is known, only fields that can be
returned contribute to the result type. Keep the full map layout for
storage and for exceptions. A numeric field unrelated to the choice
does not prevent a callback from running. A choice that includes the
numeric field cannot be used as a module.

The actor checks run both outcomes against pinned Elixir 1.20.5 and
exercise a rescued KeyError. They check each source occurrence,
including an equal alias used as a label, and reject an absent module
at the selected key while permitting the same value as ordinary data.

### Replacing a callback with Map.put

Record a literal map update as proof of the inserted key only. If the
input is the map read directly or that read has just one use in the
update, the old field cannot supply the later callback. Keep the
original field when the input also serves another lookup. Track uses
in the existing function traversal.

The checks replace a missing callback through both inline and bound
reads. They reject the missing module if a saved map still supplies it
or the write only updates a label. Both callbacks in the saved case
produce the same state as pinned Elixir with one, two and four workers.

### Saved updates and computed map lookups

When a map update passes through a variable, resolve the binding
before deciding which field it replaces. Carry exact callback choices
through local lookups of an updated map. A computed Map.get selects
the possible fields and still evaluates its fallback.

All seven tested paths agree with pinned Elixir 1.20.5. The actor
checks cover a missing original callback, a local update, and both
choices of a computed lookup with a numeric sibling. Each runs with
one, two and four workers and checks the selected source occurrences.

### A runtime key in a map assignment

A map read from a setting can acquire a wider storage layout when the
application stores a modified copy. Preserve its origin through a union
of map layouts. For each initially known atom field, join its original
values with possible replacements from writes to the same setting.
An unknown key can replace any of them. This proof does not assert
that the resulting map contains only those keys.

The tests select the original or new callback by changing the key,
retain both aliases when reading a saved copy, and reject the missing
original module if it can still reach dispatch. Unrestricted callbacks
report the selected configuration path. A numeric replacement or a
read of the unrelated numeric field cannot supply a module.

### Successive map writes and saved callbacks

Use the fields read between stores when deciding whether a module
can reach a call. Putting a label into a map from the same setting
forwards the other fields. A map saved before the first write can
restore the original callback. A read of a different setting or one
with a default cannot establish this relation.

The actor checks cover both a missing intermediate callback and an
unrestricted one followed by a definite replacement. They also read
the intermediate value through a saved map, retain both source
locations when both values reach a call, and check the state after
restoring an earlier map with a modified label.

### Computed updates held in variables

Keep the original setting and the key and value types of a Map.put
through a binding or an argument to a writer. Use these facts only
when storing back into the same setting. Complete map layouts can merge
a callback with a numeric field and lose the distinction.

Direct and forwarded forms check both outcomes of the runtime key,
the original and inserted aliases, a missing original callback and
an unbounded value. A finite key provides a separate control. The
actor outputs agree with pinned Elixir 1.20.5.

### Required and optional lookup origins

Check each possible key of a required map lookup against the same
application assignments as a literal key. Optional lookups can take
the same path if the selected fields start present and the writes
preserve them. An unrestricted module written to the callback reports
the setting and field. The same write to an unrelated label does not
affect dispatch.

On an immutable configured map, a literal fallback supplies a module
only if a selected key can be missing. The argument is still evaluated.
The Erlang three-argument lookup binds its operands in source order
before passing the key and map to the common lookup. Resolve these
bindings for the report without changing execution order. Actor tests
exercise both key outcomes and check the exact alias locations for
Map.get and :maps.get, with pinned Elixir 1.20.5 as the reference.

A whole-map assignment can remove a previously present callback key.
For a finite lookup, inspect the selected fields of each possible map.
A missing field can select the caller's default, including a value
saved in a variable. An unrelated field can still hold a number or a
module-shaped atom without becoming a callback candidate.

The actor checks distinguish a missing configured module from a
missing initializer supplied by the caller. A write to a sibling
preserves the configuration error. A replacement that drops the key
lets both Map.get/3 and :maps.get/3 use their defaults. An undefined
initializer then returns the GenServer startup error observed with
pinned Elixir 1.20.5.

### Callback keys added after startup

Map.put replaces its field on every successful input. Join the other
fields if they have the same keys, even if some inputs already contain
the inserted field. A required lookup can see a write before analysis
has finished joining the environment layouts. Include that write in
the candidate set and check the full layout on the next pass.

An unrestricted atom at a selected field reports the application
setting and key even when the initial map had no such key. A missing
module and a number have distinct diagnostics. The tests compare
Map.fetch!, Map.get and :maps.get against pinned Elixir 1.20.5.
The source report excludes the default only when every reaching write
supplies the field and no read can still see the old value. Both
outcomes of a conditional insertion keep their source locations.

### Runtime insertions and saved maps

An update to a map from the same setting can supply a field absent
at startup. Keep named insertions and insertions with an unknown atom
key separate. A lookup must include all matching values and, when the
key may be absent, the caller's default. A numeric field or an unrelated
input map cannot establish this proof.

For fields absent at startup, the backwards pass can discard stores
after the last read if every reaching store has a concrete value in
the trace. A saved map keeps the writes that preceded its read, even
when dispatch happens later. Check the startup path separately before
excluding any fallback. The tests exercise repeated reads on both
sides of a write, missing initializers, and computed insertions that
either hit or miss the selected key. They compare the output against
pinned Elixir and check each selected source location.

### Unrestricted values and new callback fields

A new field can receive an unrestricted atom before a definite
replacement, or after its last read. At a direct lookup, propose
the finite branches including a possible caller default. Verify
the choices against the stores that can actually supply that field.
When every store follows the last read, only the default can apply.
A saved map that retains the unrestricted atom still fails with
EXN-CONFIG-MODULE and the path of the new field.

The tests check a late assignment after both a literal lookup and a
computed insertion, a replacement, a separate field, and a saved read.
The runnable cases compare the selected aliases and actor output for
one, two and four workers against pinned Elixir 1.20.5.

### New map fields at apply/3

Native and actor calls share the same history of inserts into a
configured map. A write after a read cannot change a saved snapshot.
The output and the receiver aliases agree on both targets for a
missing module stored after a read and an unrestricted name stored
after dispatch. Reversing the order of the missing module and the
read produces the full configuration diagnostic.

Presence is separate from the type of a module. Inserting a number
at a runtime key can still leave the fallback reachable. If the
lookup returns that number, apply/3 raises ArgumentError. The tests
exercise both outcomes and check the fallback alias against a control
where the numeric key is always present.

A rescue that never observes the setting preserves the ordinary
sequence of writes on success. When a failure can expose an earlier
write in the rescue or after recovery, both targets still diagnose
the missing module at that write. Pinned Elixir attempts to call it
in both cases and raises UndefinedFunctionError.

### Lookup through a finite set of map keys

A lookup can choose between an initial field and one inserted by
a write, or between two fields absent at startup. Keep the fallback
as a possible receiver unless every selected field is present. The
native and actor tests check both source locations when the startup
module and the fallback are the same atom. They also cover a missing
module in a write and an unrestricted name at a computed key.

### Callbacks after deletion and replacement

An update can forward a setting to a later read. If the update itself
cannot reach any receiver, its single-use input contributes no module.
A separate read or a saved snapshot retains its own source location.
A batch replacement can drop a field, and deletion can make the caller
use a default map. Check which snapshot the replacement reaches before
marking a lookup default. An unrestricted key can miss a finite map.

The tests compare native and actor calls on both sides of a replacement,
including the diagnostic for an unavailable startup module. The runtime
cases agree with pinned Elixir for a new key, a startup key and a miss.

### Reading an added field through a saved map

A read before an insertion can select the caller's default even when
a later read must use the inserted value. Compare the writes that can
reach each read separately. Check insertion, whole-map replacement
and restoration of a removed field. The tests compare both calls
against pinned Elixir and reject missing modules at the written key.

### Registry callbacks from application settings

Resolve the callback module at the point Registry.dispatch captures it.
Require every reachable value to have a compiled branch. Preserve a saved
value and decline to assume an ordering when another process writes the
setting. Exercise both worker and GenServer writes. Compare the evaluation
order of all three tuple elements and the selected callbacks with pinned Elixir.

### Registry callback exports after a write

Resolve record/2 only on modules that can receive the callback. Keep
the resolution error for a saved read or conditional replacement. A
setting overwritten with a missing module must identify that write,
even when the startup module is missing or lacks the export.

### Map argument warnings

Compare incompatible map arguments with pinned Elixir 1.20.5 by
function, line and column. The independent checker uses expanded
calls, including the rewrites of Map.keys/1 and Map.values/1. A
non-map literal in the container position warns. A list used as a
key or a parameter of unknown type does not. The program can still
rescue BadMapError when warnings are allowed.

### Computed Registry fields and saved reads

A finite selector over guaranteed map fields keeps the path of each
candidate until dispatch. Reading a separate label from the same
snapshot does not keep a replaced callback live. Reading the original
callback or passing the whole map to another function can still do so.

Compare both choices against pinned Elixir. Test removal of an optional
field with a fallback and with a required lookup that raises KeyError.
The negative cases check the full configuration diagnostic, including
the key that names the missing or unrestricted module.

A helper forwarding either Map.get/3 or :maps.get/3 into GenServer.start/2
regressed when the field analysis discarded the known receiver set.
Both selected keys exist, so the missing fallback never supplies the
callback. Preserve the receiver set if a projection cannot refine it.
Both APIs retain the two expected aliases and match pinned Elixir on
both keys at one, two and four workers.

### Runtime keys and missing callback fields

When a runtime key selects among known module atoms, keep missing
candidates tied to the fields that can supply them. The final analysis
must account for every omitted candidate before generating code. Keep
a caller fallback separate from an identically named configured module.

Compare a runtime key with both available fields and with an absent
key. Check replacements and the diagnosis of a newly inserted field.
Recheck optional and required lookups after a complete replacement
removes an invalid initial module.

### Configured modules captured by closures

Follow the environment of the specific closure invoked when a field
supplies the receiver of apply/3. Replacing the application setting
does not change the map or the atom a closure already captured.

Compare seven outputs with pinned Elixir. Check both targets at one,
two and four workers, including two closures reading different fields
and a missing module printed as data. Require the complete configuration
diagnostic in five receiver cases per target.

### Registry callbacks returned by local closures

For a single required field or captured atom, identify the input of
the invoked function that supplies the result. Check the provisional
callback exports against the final reaching values before emission.

Compare seven Registry dispatches with pinned Elixir at one, two and
four workers. Check captures before and after a replacement, including
a missing module that survives only as ordinary callback data. Check
the exact diagnostic in five missing receiver cases.

### Configuration reads at invocation and saved map restores

A direct local invocation observes the setting when the function
runs. Track uses of closure values separately from their call edges.
Keep the conservative order check for passing a closure elsewhere.
Identify such uses once per program during receiver analysis.

A saved map can replace a temporary write. Keep any earlier store
that supplied the snapshot, an intervening read or a branch where
restoration is conditional. For a captured map used as the input
of a single Map.put, follow the capture to the parameter by position.
A second use in either scope can still expose the previous handler. Compare thirteen results with pinned
Elixir, including Registry dispatch. Check both targets for the twelve
non-Registry outcomes and require eleven full diagnostics per target.

### Conditional callback fields

Follow every possible result of a local closure. Check each selected
field in its own configuration setting, retaining literal alternatives
and their source positions. Match an expanded literal to the original
closure result using the source arrow and module name. Exclude the
condition, guards and arguments carrying the same atom as data. Reject
unbounded alternatives.

Compare both outcomes of four Registry calls with pinned Elixir.
Run each with one, two and four workers. Check every receiver location,
six configuration errors and one unsupported dynamic callback.

### Choosing a callback before invocation

An invocation can select a closure before reading its captures.
Match the dispatch tag to the closure that built the environment.
Keep its setting and field independent of the other choices.
Check all possible return values before resolving the callback.

Compare seven examples against pinned Elixir with both selector values
and one, two and four workers. Check exact source positions, including
a literal return whose atom also appears as data. Check ten configuration
errors, two unknown choices and three invalid literal targets.

### Callback results through apply/2

A projection from a captured map can also reach Registry.dispatch
through apply/2. An argument count mismatch raises before entering
the function. Its captured field does not supply a callback.

Compare ten examples with pinned Elixir at both selector values.
Run each at one, two and four workers. Cover empty and nonempty
argument lists, a rescued BadArityError, fourteen configuration
errors, three unknown choices and three invalid literal targets.

### Configured closures for OTP startup

A callback selected by a closure can supply GenServer or Supervisor
startup. For a registered Erlang call the name precedes the callback.
Keep that argument order and check each field at the consuming call.
A write to a label field leaves the callback intact. An unbounded write
to the callback itself must report its setting and field.

Both selector values, a direct read, a replaced callback, a sibling
write, a registered Erlang server and both supervisor APIs matched
pinned Elixir at one, two and four workers. The negative cases compare
the complete diagnostics for six missing modules and one unrestricted
write. The source roles exclude an equal module atom in a label field.

### Reads at callback invocation

An application setting read inside a closure takes its value at the call.
A direct call and apply/2 must both report the configuration field if a
write can supply an arbitrary module. The same rule applies to GenServer
and Supervisor. If a separate closure computes an arbitrary module
without a setting, report the unsupported callback at its use.

The eight additional rejection checks compare the complete messages.
The same eight pinned startup outcomes still match across three worker
counts. Supervisor startup now shares the projected choices with the
final proof. For apply/2, a list variant and its prefix must refer to
the same argument slot.

### Default values in callback closures

Map.get and :maps.get evaluate a supplied default even if they return
the configured field. Preserve that evaluation. When the field is absent,
follow the actual returned module through a helper to the original alias.
For a field inserted later, a captured map can still use the fallback
while an environment read at invocation sees the new value. A write to
another key leaves the fallback in place. Check both invocation forms.

Fifteen startup outcomes matched pinned Elixir at one, two and four
workers. The source report selects only the module that can supply
the callback. Six rejection checks cover missing modules, an unbounded
write and a fallback computed from the environment.

### Replacing the whole callback map

A literal replacement can introduce a callback field even when the
initial map omits it. A numeric sibling does not change the choices
for that field. A replacement omitting the key uses the caller default.
Distinguish an empty write history from one with an opaque assignment.

Eighteen pinned startup results matched on three worker counts.
Eight exact diagnostics include a missing module and an unrestricted
module supplied in whole-map replacements. In a separate comparison,
a caller-supplied missing module produced the same undef result through
a literal, a map default and a closure as it did on OTP. It did not
come from a configuration write.

### Choosing a callback field at runtime

When a closure reads a configured map, check every atom in the exact
key type. Recover the argument type at the call site when the function
shares a widened parameter. Keep a separate proof per field, including
when the lookup happens before the closure is created.

Both keys select the same GenServer state as pinned Elixir in five
forms. Keep argument positions through apply/2 so an ignored argument
cannot select a field. The source roles exclude the repeated data alias.
The focused fixture checks 28 startup results with one, two and four
workers and 15 diagnostics, including a missing target in one of the
fields, an unrestricted update and a key whose type is open.

### Required fields and replacements that remove keys

A required fetch raises on absence. An optional lookup can instead
return nil or its explicit fallback. Track these separately when a
closure supplies a GenServer callback. Check each insertion and only
accept an omitted field without a receiver row when all reaching
stores prove it absent or the insertion occurs after the last read.

The focused comparison covers 34 pinned startup results on three
worker counts and 18 exact diagnostics. The new cases exercise a
required fetch after Map.put or a literal replacement, a replacement
omitting a previously present key, a non-atom branch, an unrestricted
write and a missing callback module.

### Keys read from a list position

Keep the exact atom alternatives of the selected element for hd/1
after literal tails and for root list patterns. The list expression
still executes. Read-only analysis needs the same bound on list
positions as write analysis. Previously two tails could select the
second element's source site when the program used the third.

All 39 startup results matched pinned Elixir on three worker counts.
The 19 diagnostics include a missing module at the selected key.
An unreachable missing module in a skipped element stays ordinary data.
Elixir 1.20.5 also issued three compile warnings that the first tail
might be empty in the nested calls in skipped/0, picked/0 and active/0.
All three inputs have three elements. The Rust check retains their
positions and does not issue those warnings. The independent runtime
comparison checks stdout, empty stderr and the exact source roles.

### Invalid list access

Warn at the call when hd/1 or tl/1 receives a definitely empty list
or a value such as a tuple, map or atom. The tail of a singleton
literal is also known to be empty. A nonempty improper list is valid.
Keep the original expression so a caller can rescue the exception.

On both targets the independent compiler reports seven definite
errors at the lines and columns of the corresponding Elixir 1.20.5
warnings. The messages give the expected type in brief. The eighth
pinned warning concerns the second tail of a three-element literal,
which has two elements at that point. The independent check does not
warn there. The previous compiler reported none of the seven.
Both targets also ran a rescued hd([]) followed by valid nested
list access. Their output matched the separate pinned run.

### Selecting the value of a successful fetch

Map.fetch/2 and :maps.find/2 can return a module inside a tagged
pair. Preserve the source setting through success bindings, element
access and closures. A two-clause case that returns the value on
success and a literal on absence also has to distinguish the source
of that fallback. A guard can change which branch is taken, so only
an unconditional success pattern qualifies for that rule.

The focus test matched 13 pinned startup results with one, two and
four workers. It checked the exact receiver locations and nine
diagnostics covering missing targets, an unrestricted application
write and accidental use of the tag as a callback.

### Saving the complete fetch result

A closure can capture the pair returned by Map.fetch/2 or :maps.find/2
before extracting a callback. Keep the map and key attached to the pair.
Convert them to a field reference only when the value position is used.
A later application write cannot replace a result already fetched.

The fixture compares 17 pinned startup results on three worker counts
and 15 exact diagnostics. A separate check retained the missing startup
module in a captured map across a store that omitted the key. Reading
after the store selected the fallback. An unrestricted insertion was
rejected both with and without a startup value.

### Guarding the fetched callback

A guard can narrow a heterogeneous map value to its atom variant.
Check that the variant comes from the value position of the same
successful fetch. Require the key to supply an atom on every path
before omitting the fallback. Integer guards cannot use this proof.

The fixture compares 21 pinned results on three worker counts and
19 exact diagnostics. It includes a guarded callback, a map captured
before a write dropped the key and a case over :maps.find/2.
An integer written before the read selects the fallback even if the
startup module is missing. A write that constructs an unrestricted
atom still requires a closed set of modules.

### Capturing a map before a numeric write

An atom guard on a saved map sees the callback from the original read.
A fresh read of the same key after a numeric store takes the fallback.
The fallback can discharge a pending callback check only at the matching
dispatch site and only once the earlier field has been ruled out.

The fixture compares 25 pinned results on three worker counts and
22 exact diagnostics, including two orders of closure construction
around a write, an unrelated field update and a floating-point value.

### Atom guards on a numeric configuration field

A numeric startup value fails an atom guard. A snapshot captured
before an update still takes the fallback. A new read can select the
written module, and a write to a different key preserves the fallback.
Keep plain fetches separate because a numeric key is still present.

The fixture compares 31 pinned outcomes on three worker counts and
25 exact diagnostics. It checks both the Elixir and Erlang forms of
a guarded fetch, an absent field, a numeric field and an unrestricted
atom write to that field. The last diagnostic names the written key.

### Updating an unknown key after saving the original map

Look for keys at the receiver when the insertion key is unknown at
build time. A read of a saved map cannot see a later insertion, even
when the key was absent or held a number at startup. Keep the original
checks for which writes can reach the read and what they supply.

Compare fourteen pinned results on three worker counts and three full
diagnostics. The same unknown key and value must fail on a fresh read.
The fallback still has its own source location. Repeat the earlier 93
actor executions and 25 diagnostic comparisons after separating lookup
defaults from the traversal of writes.

### Source defaults with an unavailable callback initializer

An unavailable module supplied by configuration must fail the build.
A fallback written at the lookup site follows the GenServer startup
protocol. When the child invokes a missing initializer it returns the
OTP undef error. Keep that dispatch branch even when another candidate
is a compiled startup module. Mark the fallback site only if it can run.

Check four startup failures after a numeric write, a missing key, a
numeric startup field and a replacement that drops the key. Compare
18 return values against pinned Elixir on three worker counts and
three complete configuration diagnostics. The reference runs use the
OTP startup suite's logger setting to separate child error reports
from the returned values.

### Numeric updates through computed map keys

A numeric write to a variable key can select the fallback of a
guarded callback lookup. When the key has a single known value and
matches the lookup, exclude the old module. For a choice of keys
or an unrestricted key, keep both reachable sites. A write to a
different key leaves the startup field intact.

Compare 26 return values with pinned Elixir on three worker counts.
Check complete source roles and three exact configuration diagnostics.

### Matching the result of an earlier map fetch

A closure can capture the result of Map.fetch/2 or :maps.find/2 and
match the success tuple after the application changes its setting.
Keep the read attached to the saved value. A match can refine both
the pair and its payload. Only the payload supplies the callback.
A later store cannot change which module the closure captured.

Compare 36 results with pinned Elixir on three worker counts. Check
complete receiver locations and four configuration errors, including
a closure that reads the new invalid module before saving the pair.

### Missing modules on both sides of a saved lookup

When every configured candidate is missing, a literal source default
can keep dispatch available until the final analysis identifies the
module read from configuration. If the read precedes a write, the
diagnostic must name the startup module even if the later name sorts
first. Reverse the order of the read and write to check the new name.

Compare seven full diagnostics and 36 pinned results on three worker counts.

### Source roles for the fallback of a captured fetch

When a closure matches a captured pair, the caller supplies the
original read. Associate the fallback with the selected key and
read site at that call. A replacement can remove the key or set it
to a number. The fallback becomes a receiver only when that change
can precede the saved read.

Check guarded and plain matching with Map.fetch/2 and a guarded
:maps.find/2. Compare 42 results with pinned Elixir on three worker
counts, exact source roles and seven complete configuration errors.

### Fetching and matching inside the same closure

A closure can capture the configuration map, then bind and match
the tagged result when called. Resolve a local fetch assignment only
when its simple binding supplies the exact matched variable. Keep
the guard and fallback on that lookup.

Compare both fetch operations, a numeric payload and an absent key.
The suite checks 46 pinned values on one, two and four workers, all
receiver locations and seven configuration errors.

### Callback fields in startup maps

An unconditional map literal in runtime.exs replaces the earlier
configuration map. Keep its possible module names and source locations
per field. An absent key or a number rejected by an atom guard can
select the fallback. Resolve a captured fetch at the original read,
including when a later write changes that callback.

Compare twenty pinned results across both environment selections on
one, two and four workers. Check the exact source roles and diagnostics
for unknown names and missing modules at the selected field.

### Choosing between startup maps

When every branch replaces the map, preserve that fact at the join.
Retain the choices of a field supplied in every branch. Two numeric
alternatives still cannot pass the atom guard. A missing field in one
arm cannot justify inheriting the build configuration.

Check both the choice of a map and the choice of a single field inside
a map against forty pinned results, with exact alias locations for each.

### Computed keys and overwrites in startup maps

A computed key can replace an earlier callback. Preserve later literal
fields and use a guarded fallback for numeric and binary literals.
Keep the startup choices available to a captured lookup when a later
application write drops its field. A fresh read uses the fallback.

Compare fourteen additional pinned outcomes on three worker counts,
including a computed key that can select either callback or retries.
Check the configuration error at the exact unresolved key.

### Defaults for conditional map fields

A branch replacing a map can omit a key or supply a value that
fails an atom guard. Keep both facts separate from the possible
module names. Map.get/3 uses its default only for absence. A guarded
fetch can take its fallback in both cases.

Compare nineteen pinned results on three worker counts, including a
three-way case, a capture before a later write, and an always-rejected
payload. Check source roles and reject both missing and unrestricted
configured names even when the other branch has a valid default.

### Captured defaults from configuration

A closure can capture its map and its default from different settings.
Resolve the fallback at the invocation. An immutable literal map with a
known key excludes the default from dispatch. Evaluation of the argument
still occurs, including output produced before the lookup.

Check five pinned results on three worker counts, exact source roles and
the diagnostic for a missing module in a selected configuration default.

### Required reads before a numeric update

An unguarded callback lookup can use the original field when the
final ordering analysis proves no store can reach that field at any
read. Require positive evidence for the startup read and reject the
projection when the proof is incomplete.

Compare a write after the call with one between capture and invocation,
with two keys and three worker counts. Check the complete message and
call site for fresh reads after numeric updates at fixed and computed
keys. Keep the lookup and duplicate-key analyses in separate modules.

### Callback maps copied between settings

A whole-map copy can supply a guaranteed field from another setting.
Build the branches at the dispatching read and check each selected
atom at the original setting. Preserve the original read position when
a saved map is copied after its source changes.

Compare five cases with Elixir, including stale names on both sides,
an earlier snapshot, a fresh read, and a change to a sibling field.
Check exactly which source occurrence supplies the callback and compare
the state of the running server with one, two and four workers.
Both negative cases must identify the missing module at the original
setting and field.

### Multiple writes to copied callback maps

Check what each read of the destination can observe before tracing its
source. A store may be invisible after a second copy or a replacement.
A branch can still expose the startup value. Preserve a snapshot when
a separate use can pass its contents to another process.

Compare fifteen outcomes with pinned Elixir across three worker counts.
Check the exact source roles for a chain, successive copies, stored
snapshots, an independent message, partial updates and conditional
writes. Require the original setting and field for each of three missing
module errors.

### Cycles between settings with different map layouts

After a callback update, copying the map to another setting and back
could make the two settings exchange their inferred atom sets on every
compiler pass. Preserve the union of successive atom facts when the
storage representation is stable and the setting is in a copy cycle.
Use the ordered write analysis for the final module names.

Check two- and three-setting cycles with different layouts, equal
layouts, extra fields and stale startup names. Compare the resulting
server states against pinned Elixir for three worker counts. Verify
that only the inserted callback is marked and a missing callback
reports the original setting and field.

### Nested maps copied into callback settings

When an application copies a nested map into another setting, check
the destination callback against the original field. Preserve its
complete path for missing-module diagnostics. Carry the finite keys
of a saved fetch together only when they refer to the same read.

Track possible and required keys separately. An absent key and a
numeric field can both take the fallback of an atom guard. Keep
rejecting an unguarded dispatch that could select a number.

Compare 28 outcomes with pinned Elixir across three worker counts.
Check the exact source locations, including key choices, sibling data,
dead defaults, and later replacements. Check both unsafe unguarded
calls and the complete diagnostics for two missing nested modules.

### Callback snapshots sent to self

A process can send itself a tagged configuration map and save the
result of Map.fetch/2 in a local closure. Trace the selected receive
body back to the original read. A later replacement of the setting
does not change that message. Require an adjacent send, an exact tag
and a single unguarded receive clause without a timeout.

Before using the projection, check the reachable senders. A second
send with the same tag can win even when the most recent send appears
immediately above receive. Until we can distinguish their destinations
and order, also reject unknown sends, message timers and plain replies
that could interfere with the proof.

Pinned Elixir chose the first callback both with an empty mailbox and
with an earlier message under another tag. The two generated programs
must agree at one, two and four workers, including the precise module
role. Earlier matching sends and plain replies selected the second
callback in Elixir. Check conservative diagnostics in these cases,
the timer, wildcard and timeout controls, and the complete missing
module error for the original configuration field.

### Distinguish competing messages from unsupported receive clauses

An ambiguous mailbox has its own explanation at the callback call.
Test it against an earlier send, a message sent through a variable,
a timer and an explicit GenServer reply. The guarded, wildcard and
timeout controls fail earlier during projection. An exact diagnostic
distinguishes those failures from the final sender check.

### Configured module references across actor messages

Keep the source of a configured value when a process sends it to
a helper or another actor. A saved map keeps its original contents
when the application later changes that setting. Carry both message
and pid parameters to the call site before interpreting them. A
receive in another function can then select the field that reaches
apply/3. The original module must be available at build time.

Compare 20 cases with pinned Elixir at one, two and four workers.
Include a pid returned from a helper, a recursive relay, a message
sent through another actor, both timer layouts and a plain GenServer
reply. Check that an unrelated tag, a sibling's mailbox and a child
sending to itself do not mark a second module. Verify the full
diagnostics for 20 missing modules and 11 unrestricted writes.

The analysis joins deliveries by lowered function. Multiple instances
of an actor running the same function can still share possible inputs.
It does not prove the order of concurrent sends.

### Configured callbacks in spawned processes

Carry module origins through nested tuples, larger message tuples,
and local pid lists and registrations. Preserve the distinction between
a child sending to itself through a helper and a child sending to a
captured parent. Name resolution here covers local registrations.

A GenServer init/1 callback can spawn a process whose configured
apply/3 can in turn call init/1. For a recursive async dispatcher
with a retained call and a spawn, return a boxed Send future. Rust
checks Send at that boundary. The tail loop stays inside the future.

Compare 14 outcomes with pinned Elixir, including init/1, handle_info/2,
a choice of two keys, a monitored child and Process.whereis/1. Run
each at one, two and four workers. Compare all 13 missing module
and 13 unrestricted write diagnostics. These callback tests cover
a setting read without a subsequent update inside the callback.

### Local registration across helpers and OTP message ordering

Carry local registrations across function calls. Resolve pid parameters
before publishing possible destinations to readers of that name. The
analysis joins possible registrations and makes no claim about which
process owns a name after concurrent changes. Preserve the outer message
layout when a plain GenServer reply or an Erlang timer wraps a tuple.

Compare five registration and lookup paths and two wrapped messages
against pinned Elixir. For each, check the complete errors for a missing
module and an unbounded name. Exercise a running GenServer separately.
A call to its own pid with infinite timeout and an Erlang call to its
registered name with timeout zero must both exit with calling_self.
The next cast sees the updated state. A plain message between casts
doubles the incremented state. Run all eight cases at one, two and four
workers, with the expected output recorded independently of the build.

### Snapshots saved during GenServer startup

An omitted timeout and a literal infinity both wait for init/1. Walk
the registration and argument in source order, which differs between
the Elixir and Erlang APIs. Preserve a callback saved before a write
during initialization or after start returns. Keep the pre-start value
when registration can fail. If a later read might see a partial update
from failed initialization, keep all possible writes. Other callbacks
and directory operations must leave the setting alone for this proof.

Runtime apply/3 includes public functions with the same name and arity.
If every clause first compares a bare parameter to a different literal
atom, the call cannot reach that body. Its arguments still execute.
Use this fact only for configuration ordering and preserve the actual
dispatch and failure behavior.

Compare eleven valid programs with pinned Elixir and at one, two and
four native workers. Check 23 missing modules and eleven unbounded writes.
Cover a competing writer, another read in init/1, a read after startup,
a matching literal, a catch-all, a tuple, an alias, a captured closure
and a handle_continue/2 callback. Swap a read and a write between
the registration and the startup argument to distinguish the two APIs.
A projected registration evaluates the entire tuple before extracting
the local name.

### Configured modules in GenServer requests and replies

Associate each server with its startup expression. Match calls and
casts to callback inputs using the operation and payload layout. Trace
self-casts, local names, initial and updated state, callback replies
and explicit GenServer.reply/2. A synchronous self-call cannot supply
the server with a request. A helper may receive a pid as a parameter.
Resolve its pending reply inside containers before substituting another
caller's parameters, including when the caller has fewer arguments.

Compare 21 results with pinned Elixir at one, two and four workers.
Inspect module roles, including a second server and two possible keys.
Check all 20 missing module and 20 unrestricted write diagnostics.

Multiple instances of one startup expression can share possible inputs.
This analysis does not establish the order of concurrent requests.

### Configured modules in GenServer messages and continuations

Follow raw OTP requests and ordinary messages to their respective
callbacks. Keep sends to self within the server. Carry configured
values and deferred reply destinations through continuation arguments,
server state and handle_info/2. A helper can project a server pid from
one tuple and extract the reply from another.

Compare 13 results with pinned Elixir at one, two and four workers.
Check receiver positions and all 13 missing module and 13 unrestricted
write diagnostics. Include a second raw cast whose payload is ignored.
The analysis combines possible states and messages at each startup
site and does not infer a schedule.

### Configured modules returned through OTP messages

Associate replies to explicit raw calls with the sender's mailbox when
the request supplies its own pid. Keep reference-tagged replies out of
receives that require a literal atom. Resolve registered names inside
tuple arguments. Limit pending projections to the depth of the actual
reply type so recursive helpers cannot accumulate unbounded paths.

Compare seven results with pinned Elixir at one, two and four workers.
Check the source roles and all seven missing module and seven unrestricted
write diagnostics. Include an ignored reply with an invalid module and
a guarded cast. Compatible replies at a shared startup site can still
join. This analysis does not identify individual reference values.

### Configured modules read by system state queries

A system query observes the state associated with its destination
without invoking handle_call/3. Keep the initial state and callback
updates separate from ordinary replies. Carry the query through
a helper even when it unpacks both the pid and the returned state.

Compare six results with pinned Elixir at one, two and four workers.
Assert the exact source positions and all six missing module and six
unrestricted write diagnostics. Include a cast before the query and
a different server initialized with an unused missing module. The
analysis joins possible states at a startup site. It makes no claim
that a particular update must have run before a query.

### Configured modules and state replacement

Trace a replacement function's captures and the prior state into the
protected server invocation. A successful result can supply both the
reply and a later state read. Keep closure environments associated
with their own callable alternatives. Two functions may use the same
capture index for unrelated configuration values.

Compare 20 outcomes across 17 programs with pinned Elixir, each at one,
two and four workers. Assert exact role positions, 17 missing module
diagnostics and 17 unrestricted write diagnostics. Include a failed
replacement followed by a read or call, successive replacements,
separate servers and both branch orders for closures sharing a slot.

The analysis joins possible states and replacement requests with the
same startup site and function layout. It does not infer a schedule.

### Configured modules during code changes

Route system commands to the running server and carry configured
values from the old version, state and extra arguments into code_change/3.
The module field in the system command does not select the callback.
Preserve the result of a successful try expression through TryValue,
including an explicit else that projects a field. Join the possible
handler results. Resolve nested patterns from the subject stored
in each pattern slot so a returned error can wrap a callback result
without losing a field. Keep unrelated modules in discarded fields as data.

Compare 13 outcomes in 11 programs with pinned Elixir at one, two and
four workers. Check source positions, 11 missing module diagnostics
and 11 unrestricted write diagnostics. Cover state reads after an
upgrade, errors returned by a callback, and ordinary try expressions
outside a server. This analysis does not prove suspension order.

### Configured modules in throw and exit reasons

Carry configured values through explicit throws and exits. Keep their
origins separate in each function summary and bind the selected reason
at the handler. Use the same exhaustiveness check as catch inference
to let unmatched reasons reach enclosing handlers. A transfer from an
else clause or a handler goes to the surrounding scope. Child process
callbacks have their own handlers.

Check 14 outcomes across 11 programs with pinned Elixir and native
executables at one, two and four workers. Verify the module source
positions and compare all 22 missing and unbounded diagnostics. Include
a helper, nested patterns and handlers, and both kinds of transfer
from code_change/3. Explicit throws and exits do not establish the
provenance of arbitrary exception structs or implicit runtime errors.

### Thrown GenServer callback results

Include thrown values in the outcome of the particular callback
that threw them. Keep the effects of evaluating a name or timeout
in the caller. Test init, call, cast, info and continue separately.
Use the same thrown tuple shape in a startup option and init with
different configured values to detect cross-process contamination.

Compare 11 results from eight programs against pinned Elixir at one,
two and four workers. Verify exact module positions and 16 missing
or unrestricted module errors. Exits do not update server state.

### Configured lists of maps

Retain the selected list position independently of the key path in
each map. Keep equal aliases in different rows distinct. Track
reachable application writes to list fields and keep startup rows
when a conditional write can leave them in effect.

Compare 12 results in 10 programs with pinned Elixir. Run both native
and actor builds at one, two and four workers. Check source positions
and 26 exact diagnostics for missing or unbounded modules. Cover
list heads and tails, last elements, nested fields, a helper,
a computed key, unconditional and conditional writes.

### Computed keys in written map rows

A computed key can supply a field named only by its consumer. Record
definite later insertions that prevent that key from winning. Keep
these exclusions through calls and list construction. Retain the
original alias location when the written field reaches dispatch.

Compare 18 results from 16 programs with pinned Elixir, running the
native and actor targets at one, two and four workers. Verify 40 exact
diagnostics and check both endpoints of written lists, repeated aliases,
a helper, an empty initial list and an overwritten computed field.

### Map callbacks inside keyword pairs

Carry the physical row and key through tuple destructuring, head and
last selection. Match repeated keys by parent occurrence even if a
neighbor has the same alias. Keep an unrelated alias as ordinary data.

Check eleven pinned results in both modes at one, two and four workers
and verify 22 full missing-module diagnostics. These cases cover initial
settings. Application writes need their own positional evidence.

### Maps inside keyword pairs after application writes

A positional read takes its key and map from the same pair. Keep the
ordinal within each assignment, including identical keys and values.
Remember which startup rows can reach a read before or around a write.
A later merge of an unrelated key preserves earlier source locations.

Compare 13 results from 11 programs against pinned Elixir. Both targets
check source locations, execute at one, two and four workers and check
26 full diagnostics including a module computed from unrestricted input.

### Keyword pairs constructed through helpers

Keep a map parameter attached to its position until the caller supplies
the fields. Test the key parameter with an empty startup list and a different
startup key. A pair bound to a variable has already been evaluated.
Project its key and value from that binding. Check the keys and the
original alias before carrying its position into the expanded expression.

The written-pair checks now compare 26 pinned outcomes from 22 programs
in both modes with one, two and four workers. The 52 complete diagnostics
include a missing module and an unrestricted value through a helper.

### Positional selection with unrestricted pair keys

A runtime atom may label a pair whose map contains a module reference.
When the code selects the pair by position, that map still supplies the
callback regardless of the key. Keep the known field path and its exact
source. An unrelated default must not supply a guessed key name.

Compare 30 results from 24 programs with pinned Elixir, running both
targets with one, two and four workers. Check 58 complete diagnostics,
including a computed callback under a computed key without a default.

### Empty replacements and positional reads

A conditional empty write reaches the read but supplies no list rows.
Keep the ordinals of the startup list and any nonempty assignments.
Check both positions with an unrelated missing callback in the other
startup row. After clearing the setting, both patterns fall through.

Compare 36 outcomes from 26 programs with pinned Elixir. Run both
targets with one, two and four workers and check 62 full diagnostics.
Check the source of each generated fixture before testing its variants.

### Saved callbacks across list assignments

A keyword read can save a callback before a later positional read sees
the replacement. Use the getter identity to recover the exact startup
row when no store can reach it. Preserve distinct source positions for
the original and written callbacks, even when both names are equal.

Compare 42 outcomes from 32 programs with pinned Elixir, reusing 36
results after comparing all program and configuration inputs. Run both
targets with one, two and four workers and check 82 full diagnostics,
including missing startup modules invoked only after a write.

### Configuration defaults after deletion

Deleting a setting can expose the list supplied by a later getter.
Keep the default rows local to that read. A delete after the read
cannot change the saved value, and an explicit empty list is present.
Verify both row positions and reject missing callbacks in reachable
defaults. Exercise saved aliases through a helper, duplicate keys and
a runtime choice of key.

Compare 57 outcomes from 40 programs with pinned Elixir, reusing 42
results after comparing the inputs. Check 342 native and actor runs
with one, two and four workers and 98 full diagnostics.

### Branch results and missing startup settings

A conditional can return a pair or an unrelated value. Preserve each
result map's original location through expansion. Evaluate conditions
in order and consider only result expressions for callback selection.
A skipped first write can expose a default if the setting started absent.

Compare 73 outcomes from 48 programs with pinned Elixir, reusing 57
results after comparing the inputs. Check 438 native and actor runs
with one, two and four workers and 114 complete diagnostics.

### Two snapshots of the same configuration list

Restrict each positional projection to the startup list and assignments
that can reach its getter. Keep the union when a conditional write can
be skipped. A getter's own default remains local to that read. Check
the exact selected locations even if every field uses the same atom.

Compare 81 outcomes from 55 programs with pinned Elixir, reusing 73
after comparing their inputs. Check 486 native and actor executions
with one, two and four workers and 132 complete diagnostics.

### Configuration helper arguments

A getter can accept its default as an argument. Keep its value and
source location with the read that can return it, including a second
invocation after deletion. Distinguish independent calls that store
different lists through a single writer.

Compare 86 outcomes from 60 programs with pinned Elixir, reusing 81
after comparing their inputs. Check 516 native and actor executions
with one, two and four workers and 142 complete diagnostics.

### Getter arguments with a single known setting

If a helper's arguments select just one application and key, its lowered
atom checks can still identify the getter at the invocation. Keep that
read distinct from another call to the same helper after a write.

Compare 88 outcomes from 62 programs with pinned Elixir, reusing 86
after comparing their inputs. Check 528 native and actor executions
with one, two and four workers and 146 complete diagnostics.

### Atom and pair alternatives at one list position

When a branch returns either a module atom or a pair containing a map,
keep both sources at the same position. A pair pattern can project a
callback from the map. An atom guard can dispatch on the atom itself.
A clause that ignores one alternative leaves its aliases as data.

With the earlier compiler, a reachable missing atom passed validation.
Pinned Elixir reached the call and raised UndefinedFunctionError.
The compiler now reports the missing module at the setting and reports
a missing map callback at its selected path. Source tests include a
project helper and a key rewritten to an Erlang built-in.

Compare 26 outcomes from 12 programs with pinned Elixir. Check 156
native and actor executions with one, two and four workers, exact
source positions and eight complete diagnostics.

### Applications that restore a saved list

A getter takes a snapshot. Writing it back to the same setting preserves
the source of each row, even across intervening writes or deletions.
For a missing setting the snapshot can contain the getter's default.
Follow chains of restores while retaining the selected row and field.

The earlier compiler reported a deleted callback and could assign a
receiver role to the startup alias instead of the default. Check both
directions with pinned Elixir, including a saved startup list, a second
write, duplicate keys, conditional deletion and an explicit atom.

Compare 13 outcomes from 12 programs with pinned Elixir. Check 78
native and actor executions with one, two and four workers, exact
source positions and six complete diagnostics.

### Selecting callbacks through saved lists and other settings

A restore carries the demand from its consumers back to the getter.
A keyword lookup reads the first match, even when the list is saved
and restored before lookup. An explicit pattern can still reach a
middle duplicate. Retain the origin of an atom read from another
setting when a neighboring branch supplies a tuple.

Pinned Elixir returned the first callback where the previous compiler
rejected an unused duplicate. It also reached Missing.Live.run/1 in
a branch the compiler had accepted. Check 16 outcomes from nine
programs, eight complete diagnostics and all source positions. Recheck
the saved lists and GenServer fixture for 177 executions across both
targets and one, two and four workers.

The self-call fixture also checks that the request and timeout expressions
run in order before the PID or registered name causes a calling_self exit.
Self-casts share the mailbox with ordinary messages. The current callback
returns 1 and saves 11, then the queued increment and double yield 24.

### Saved module atoms and defaults after deletion

A scalar read can still observe a configured or startup value. Keep
only application writes that can reach a read, including a read in a
helper or the atom arm of a list. If a deletion reaches the getter,
check the default it selects and retain the source of that alias.
An explicit atom keeps its ordinary representation.

The earlier compiler rejected a later assignment to Missing.After even
though pinned Elixir used the saved value. It also accepted a missing
default that pinned Elixir called after deletion. Check the original
module, the default, and an unbounded module name independently.

Compare 33 outcomes from 16 programs on both targets with one, two and
four workers. Check all source positions and twelve full diagnostics.

### Defaults before the first required assignment

If an application or runtime.exs assignment can be skipped, a getter
can return its default. Track the reaching reads separately. A raising
fetch cannot supply a value on the absent path. When the default
comes from a second setting, keep its source for diagnostics. Required
assignments hide the default, and ordinary data retains its atom role.

Previously a program with a conditional assignment could pass analysis
even when pinned Elixir called Missing.Fallback.run/1. Check default
choices in helpers, in the Erlang API, in branches and in saved reads.

Compare 37 outcomes from 18 programs on both targets with one, two
and four workers. Check source coordinates and twenty full diagnostics.

### Reading one setting as the default for another

A getter evaluates its default eagerly. When that expression reads a
backup setting, validate the value visible at the backup read, even
when a later write replaces it before dispatch. Follow nested defaults
from the outer setting to the inner one. Keep map and keyword selectors
so diagnostics include the selected field. A folded getter with a
literal default keeps the source position of that literal.

The earlier analysis missed a module behind two optional assignments
and rejected a valid saved backup after a later write. Cover both,
together with deletion, repeated reads and a value that is only printed.
Compare 36 outcomes from 17 programs in native and actor builds at one,
two and four workers. Check source positions and 24 full diagnostics.

### Computed map keys without an initial row

A list of maps can have no statically named keys. Keep a row in the
first pass so the consuming read can identify its field. Replace that
row with the actual assignments and preserve the full diagnostic path.
A whole map with tracked atom values replaces previous fields, but a
computed key alone cannot establish presence. Check skipped writes
and Map.get defaults separately. A missing local fallback still raises
UndefinedFunctionError at runtime.

Index receiver aliases once per file on the first remote key lookup.
Match the receiver token even when expansion inlines the call. The
index test checks two resolutions among 1,024 unrelated modules and
excludes duplicate, assumed and typespec facts.

Compare 23 pinned outcomes from 20 programs, including a rescued local
error, on both targets with one, two and four workers. Verify positions
and 30 complete missing-module diagnostics.

### Computed fields copied from other settings

A whole-map assignment can store a module fetched from another
setting. A tracked read with resolved field selectors gives the
copy pass the same evidence as a literal. Preserve that origin and
exclude an older module only when the write reaches every read.
Keep the startup choice when the application can skip the write.

Compare 14 pinned outcomes on both targets with one, two and four
workers. Verify copied fields and their diagnostic paths, key order,
cyclic defaults and direct uses. The keyword default of a never-set
key retains the alias token in the source map. Ten missing-module
diagnostics cover the selected setting, field and conditional path.

### Configuration keys computed at both write and dispatch

When both ends compute a key, the same runtime atom can reach a
callback even if startup configuration names no such field. Intersect
the selectors and retain literal exclusions. Distinguish an unknown
key from an unknown module in diagnostics. Use the depth of actual
writes when an unnamed parent would otherwise hide nested fields.

Compare 14 pinned outcomes on both targets with one, two and four
workers. Confirm all eight invalid requests reach the missing module
on the reference VM, and check all 16 target diagnostics. Check exact
source positions for copied, conditional, list and nested callbacks,
including reads before or after an unrelated replacement.

### Repeated runtime keys in application map updates

A fetch through the same bound atom as a preceding Map.put cannot
see the startup value. A later insertion through another variable
can still replace it. Track the last insertion for each key variable
and retain all later updates through the read. Only apply this proof
to a verified sequence of updates to the current map. Preserve startup
possibilities for saved maps, conditional writes and unrelated keys.

Compare 12 pinned outcomes with equal and distinct runtime keys on
both targets with one, two and four workers. Validate exact positions
for the live modules and verify 14 diagnostics against seven missing
module calls on the reference VM. Include the three-level projection
and literal sibling controls from review.

### Bound keys in application map expressions

Map literals, Map.put and Map.merge retain the final field for a
repeated key. Follow copies of the same variable and keep possible
collisions between distinct variables. Evaluate overwritten values for
their effects. A read from a saved map may still use the startup module,
even after a fetch from the updated map through the new key.

Compare 32 successful results and nine undefined callbacks with the
pinned VM. Require the exact source positions for live receivers, all
192 native and actor executions with one, two and four workers, and
18 diagnostics with the module name and key path.

### Optional lookups through inserted keys

Track the specific reads where an earlier insertion guarantees a key.
Map.get, bracket access and :maps.get can then exclude a default from
the set of receivers while preserving its effects. Respect Erlang
argument evaluation order. A numeric value may fail an atom guard,
and a subsequent whole-map write may remove a field. A saved map
retains the fields it held when it was read.

Use known map writes to type Map.fetch on a previously unset setting
in the first analysis pass. Check the refined layout on later passes.
Record the source column of a bare module result in a clause even
when expansion places the atom at the arrow.

Compare 38 outcomes and ten missing callbacks with the pinned VM.
Check 228 native and actor executions with one, two and four workers,
the exact receiver locations and all 20 diagnostics. Include a
closure and a helper that read the setting after replacement.

### Numeric map updates and prior assertions

A numeric Map.put wins over earlier values at the same bound key.
Keep the fallback when a subsequent atom guard rejects the number.
An earlier assertion that a setting is absent checks its value without
retaining it. Keep the startup value if the earlier read actually
selects a receiver or a branch may skip the write.

Verify 12 outcomes and four missing callbacks with the pinned VM.
Check 72 executions and eight full diagnostics on both targets.
An empty replacement selects the local fallback. A local module
missing at that point raises UndefinedFunctionError with its original
module, function and arity.

### Binaries and tuples at a computed key

A binary or tuple replaces the earlier value at the same bound key.
An atom guard then selects its fallback. The original sources of
tuple fields remain available for projections. A lookup through a
second binding can still select the missing callback when the keys
differ, so both targets must report that configuration error.

The extended guard tests compare 18 successful outcomes and six
missing callbacks with pinned Mix. The native and actor tests check
108 runs across three worker counts and 12 full diagnostics.

### Tuple positions in configured values

An application write can supply a tuple through a computed map key.
Only a field that supplies the module to a call needs a receiver role.
For example, either occurrence of `MyApp.Second` in
`{MyApp.Second, MyApp.Second}` can be data while the other is a callback.
Keep the token location separate from the enclosing diagnostic span.
A missing module in the second field has a path ending in `elem(1)`.

The previous compiler accepted a missing module and an unrestricted
choice inside a tuple. The regression checks cover tuple patterns,
`elem/2`, helper parameters, Erlang map lookup and nested fields.
Pinned Mix produced 26 successful outcomes and eight undefined calls.
Both independent targets check 156 runs at one, two and four workers
and eight complete diagnostics, including the zero-based positions.

### Callback selection from application settings

A conditional runtime configuration write can leave the original module
in place. The compiler already accounts for both paths during startup.
Counting the loader again as an application write hid a missing default
handler. Both targets now check each missing alternative.

An entry from `Application.get_all_env/1` carries its setting and the
location of the read. A comprehension can select a key in its pattern or
in a filter, including a filter supplied by a helper. Replacing a setting
after the read leaves the saved list unchanged.

Pinned Mix produced seven successful outcomes and six undefined calls.
The independent native and actor tests verify 42 executions at one, two
and four workers, the exact receiver locations and 12 diagnostics.

### Conditional callbacks in maps

When two keys can refer to the same entry, a later write can replace
the first callback. Keep each possible module at its return expression,
including values read from settings, even when another branch returns
a number. Conditions and unrelated fields do not designate callbacks.
An atom used as data keeps its original value.

Across 29 programs and four input combinations per program, pinned Mix
produced 97 successful outcomes and 19 undefined calls. Both independent
targets reject the eight programs with a reachable missing callback.
The remaining 21 programs check the receiver locations and run under
all four inputs with one, two and four workers for 504 executions.

### Callbacks selected from a list

For a list with known elements, the first and last positions retain
their own atom choices. A later application write can use that
information even through a local binding or a direct selector helper.
A default argument still runs for a nonempty list. Only the selected
element supplies the callback. If the list could be empty, the
default remains a possible result.

Pinned Mix ran 28 programs with two inputs each. It returned 46
successful results and raised 10 undefined calls. Both independent
targets check the exact source locations and compare 264 executions
with one, two and four workers. Six programs with a possible missing
or unbounded callback are rejected on each target.

### Choosing between lists of callbacks

A branch can supply a whole list. Track the selected position on
each return path. If any list is empty, account for its explicit
default. A first matching keyword pair can also supply a module
even when bare atoms occupy other list positions.

The source report distinguishes repeated aliases at separate list
positions and preserves each branch token. Number and string literals
alongside an alias do not hide its location. A raw atom can select
the same module without contributing an alias token.

The expanded test set covers 55 programs. Pinned Mix produced 94
successful results and 16 undefined calls. The two independent targets
check 90 source reports, 540 executions and 20 exact diagnostics.

### Configured modules selected by list index

Trace a module selected by `Enum.at/2`, `Enum.at/3` or `Enum.fetch!/2`
before an application write. Resolve each negative index against the
length of its own list. Keep positions distinct even when two elements
contain the same atom. Evaluate every argument, including a default
that cannot be returned. An out-of-bounds fetch raises before the write.

For forwarding functions, follow bound argument positions and literal
defaults. Pair branches only when the same bound subject is tested by
the same ordered atom patterns or the same false-or-nil guard. Separate
evaluations and arbitrary guards can have different results.

The regression cases in `tests/m0/independent-config-endpoints.sh` check
source positions, callback output, eager fallback effects, and build
diagnostics for unbounded and unavailable modules on both targets.
An absent implicit default, a non-atom receiver or an unresolved
projection can still reach the general write diagnostic. Continue
checking computed writes under decision 0011.

### Writes inside comprehensions

A loop can run zero times. Preserve a setting's prior value on that
path, and follow reads at the top of one iteration back to stores at
the end of the previous iteration. Track both outcomes of a filter.
The analysis joins possible iterations and does not infer an exact
trip count from the source list.

### Defaults after list transformations

A zero-argument helper that only forwards another getter can supply
the same fixed list even before its summary is available. Stop on
cycles and keep the usual snapshot tracking for mutable settings.
Reversal and sorting preserve length. Literal take and drop counts
change the bounds. An unknown count or duplicate removal requires
a separate proof before discarding a possible default.

The regression fixture checks selected atoms and reachable defaults
after each kind of slice. Pinned Elixir and the independent programs
also agree on eager evaluation and the chosen callback for six valid
entries with one, two and four workers in both modes.

### Branches and duplicate removal in Enum.at

A list with no tracked values still has a length. Losing the empty
branch of a conditional used to hide a missing fallback module on
both targets. Mark the length separately in that case. A proper list
with tracked elements already records its length in each row.

For immutable lists of known atoms, use the same ordered rows to
compute the result length and identify the selected source occurrence
after deduplication. For writes or uncertain elements the default
remains possible. It is evaluated in all cases.

Thirteen checks per target cover direct expressions, bindings, helpers,
views, an available fallback, duplicates and writes. Five runnable
entries agreed with pinned Elixir for two branch inputs at one, two
and four workers on each target. The configured module and fallback
are both reported when either can be selected.

### First and last with explicit defaults

Evaluate both arguments of List.first/2 and List.last/2. A default
can supply a module when the list might be empty. A known nonempty
slice or deduplicated list selects an element instead. Pinned Elixir
and seven independent entries agreed on the selected callback and
eager output in both modes with two inputs and one, two or four workers.

A branch returning an integer or string list can still select a
configured default. For example, at index 1 a one-element list uses
the fallback even if the other branch returns three modules. The
previous compiler missed this case and its negative-index counterpart
on both targets. Retain a length for any proper literal with no tracked
elements. When a literal is longer than the maximum configured length,
do not rely on a composed view for a proof of its length. Its offsets
can be capped to keep recursive summaries finite.

### Configured atom lists joined with ++ or Enum.concat/2

An output position and a configuration position are different. If
the left list has three entries, index 3 selects the original first
row on the right. A negative index counts back from the combined end.
This also matters when both reads refer to the same setting.

Bound composed slices by twice the largest known input when the program
appends lists. A bound for one operand could discard the last drop or
take and report the wrong callback. Reads with a single complete layout
can use exact row positions. Treat uncertain offsets conservatively
and keep the keyword lookup rules separate.

The regression checks selected locations and missing modules in both
modes, including a replacement before the append. Twelve runnable
entries matched pinned Elixir with one, two and four workers on each
target. The eager fallback prints even when the selected module comes
from a list element.

### Alternative inputs to concatenation

A direct wrapper can pass its arguments to ++ or Enum.concat/2 in
either order. Resolve its operands by parameter identity after evaluating
the arguments. A shorter branch can move a module from the second list
into the selected position. Keep the lengths of the alternatives
separate. A fixed slice of an immutable list can also supply the original
configuration rows at new positions.

A plain literal module passed to apply/3 follows the runtime dispatch
rule in decision 0011. The missing module raises UndefinedFunctionError
whether the literal is selected before or after a concatenation.
The same position containing an application setting is a configuration
receiver and must be checked when compiling. A stored value printed
as data does not make the module callable.

The regression checks both target modes. Six runnable entries agreed
with pinned Elixir for one, two and four workers. They include a wrapper
with reversed arguments, a read after an application write, ordinary
data and the rescued module, function and arity from a missing call.

### Forwarding through multiple functions

An append can sit behind several helper functions. Trace each operand
back through parameter positions and whole-value assignments. A helper
can swap or repeat arguments. Stop at a cycle or a transformation that
cannot be resolved. Keep argument effects in their original order.

The positions tests include a literal prefix and a configured suffix.
They check the location of the chosen callback and reject an unbounded
write when that element is selected. Five runnable entries agreed with
pinned Elixir in 30 native and actor runs with one, two and four workers.
A getter reached inside a wrapper after an argument writes that same
setting requires a separate check for the read site.

### Reads after argument evaluation

A wrapper can read a list after one of its arguments writes the
setting. Use the same getter invocation as the ordinary call analysis.
The write supplies the value in that case. If the caller saved the
list before evaluating the argument, use that earlier read instead.
The order fixture checks the exact source location in either case.

The helper and local assignment examples used to accept a missing
module in the new list on both targets. The direct call now gives
the same diagnostic as both helpers. Six executable cases agreed
with pinned Elixir over 36 runs with one, two and four workers.

The fixture now lives in `tests/m0/positions-order.ex`. The parser
checks it with and without token and column metadata. The separate
expansion check compares its entire module with pinned Elixir.

### Module references in lists with a tail

In `[a, b | rest]`, the two heads occupy positions zero and one. The
first element of `rest` moves to position two. Keep each source location
as the list passes through helpers or becomes either operand of `++`.
A read saved before a write still refers to the earlier list. A getter
in a helper runs after the caller evaluates its arguments.

Bare atoms do not supply keyword keys. A lookup of `:handler` past an
atom still selects the first matching pair, including when its module
is missing. Retain the original key path in that diagnostic.

For an improper list ending in an atom, keep the terminal after the
heads. A read of the head skips the terminal. Consuming every head
with `tl/1` or binding the remainder in a pattern can return that atom.
Keep a finite bound for positional summaries using the widest prefix
and the count of list-producing calls and constructors in a function.
A forwarding call can add heads even when its own body contains no
list literal. The bound still permits conservative answers for
unknown lengths and recursive growth.

The position fixture checks 52 additional entries on each target.
Nineteen successful entries ran with one, two and four workers per
target. All 114 outputs agreed with separate runs of pinned Elixir.
The missing-module controls also check calls on the reference runtime,
including a missing keyword value behind an atom and an atom bound by
a tail pattern.

### Reading a list before replacing it

A callback can come from the old value of a setting. For example,
after saving `[prefix | old]` in that setting, index one refers to the
first item in `old`. A computed prefix can be irrelevant to that call.
The same applies if the caller saved the old list, changed the setting,
then built a replacement from the saved value.

Track the read when the length is still unknown. If the reaching
writes prove that only the initial list can supply it, resolve the
offsets and repeat the write analysis once. A possible intervening
write still needs checking. The position fixture includes a conditional
replacement with a missing module in the newly selected row.

To report a written module, match the quoted head and tail against
the corresponding expanded expressions. Require both shapes to match
before assigning tokens. Identical aliases can occupy different
positions. A quoted atom with the same spelling has no alias token.

The fixture adds 26 checks per target. Sixteen successful programs
matched pinned Elixir over 96 runs with one, two and four workers
on both targets. Ten missing-module controls on the reference runtime
verify the attempted call, including the unrestricted input cases.

### Following consecutive replacements

After writing a list, reading it, then prepending an element, index one
can identify the first element of the earlier write. Trace the setting
at the time of the read. A later assignment cannot change the saved
list. A shared writer has one parameter in its body, but each invocation
can put a different list into the same setting.

Resolve a saved list only when one assignment reaches the read and
accounts for every position, including the possibility of an empty
list. Keep the read site with its layout. Repeat only when another
read has been resolved. A cycle without a known layout stops there.
This can require a new pass per dependent prepend.

A literal branch can describe every position and still omit another
branch that builds its list at runtime. Preserve that unknown value
through calls and retain the possible element types at dispatch. When
all paths overwrite a startup list of atoms, exclude its old names
from the diagnostic.

The fixture checks 29 entries on each target. Twelve successful entries
match pinned Elixir with one, two and four workers. For the other 17,
pinned Elixir attempts the missing callback with inputs chosen to
exercise the failing path. The compiler must identify the missing
module or report that the runtime choice has no known set of names.

### Known positions before a computed tail

After storing `[Handler | runtime_list]`, a read of the first item can
only select `Handler`. This holds even when no module in the tail is
known at compile time. If the read instead selects the last item, the
tail can matter.

Record the literal heads before merging list operands. A tail that
is exactly one getter can link to the prefix visible when the getter
ran. Each new assignment keeps its own heads and shares the rest.
An intervening assignment cannot change a saved value. A reverse,
a drop or a branch with an unknown alternative can change the first
item, so a read through those operations cannot reuse the old prefix.

Restrict these proofs to selections from the front with a known
offset. Keep the source locations of written aliases separate from
the rows examined by other selectors. The fixture covers twenty
programs on each target. Pinned Elixir runs nine successfully and
attempts a specific unavailable callback in the other eleven.

### Prefix arguments and eager defaults

A function that stores `[module | tail]` can receive a different
module each time. Bind its parameter at each invocation of the writer.
Check the expression being stored before transferring a prefix from
an argument. A sorted or reversed list can have a different first
item, even when the set of names stays the same. Refresh the proof
when new information arrives about the function.

For `Enum.at/3`, use a known prefix as a lower bound on length. Every
possible index must be present to discard the default as a receiver.
A negative index can be in bounds without identifying the selected
module. Preserve the effects of evaluating the default either way.
In particular, a default can replace the list after the lookup has
already captured the input.

The fixture checks twenty more programs per target. Eight run
successfully. The execution comparison runs both values of the
conditional index on each target with one, two and four workers.
Pinned Elixir attempts unavailable callbacks in the other twelve
programs. Two print a successful result before the write in the
default becomes visible to the following read.

### Successive list assignments

A setting can hold a list with a runtime tail for one read and a
complete literal for another. A single fixed length for the setting
does not describe either lookup. Retain the positions of a proper
literal when a write or a direct writer argument supplies one. Use
them only when the read has a unique reaching assignment. An
unresolved branch or a transformed list still needs every possible
callback checked.

The fixture exercises both orders and a default that overwrites the
setting after the first read. It checks the selected source locations
and the name of the missing module when a later read fails. Changing
the branch input in the last example can turn a successful call into
an unavailable callback, so the compiler must reject it.

### Local list bindings and repeated head copies

The helper can store its argument through an intermediate list. For
example, it can bind `xs = [m]` and pass `xs` to a single writer. Bind
the list elements at each outer call. Visit each function in the
backward pass, counting the forwarding step once. The intermediate
call uses symbolic parameters and adds no separate assignment.
Restrict this proof to simple lists of literals and parameters, with
no intervening checks, guards, effects or rearrangement.

Writing `[hd(get())]` transfers the first item of the previous
snapshot. It says nothing about later positions. Follow this
dependency from read to read. A cycle with a known initial module
can preserve it. A cycle without an input cannot prove a module.
An unknown assignment or a second origin invalidates the unique
source for that read and every copy that depends on it.

A writer can also build the singleton inside the helper. For
`build(hd(get()))` with a body that stores `[m]`, track the argument
at the caller. The getter observes the setting before the store.
Keep the call sites distinct even when several calls reuse the same
list expression. A branch returning different lists cannot borrow
the known source of just one of them.

The getter may read a different setting. When its source is a
fixed, nonempty startup list of atoms with no application writes,
the copy preserves the source setting and row zero. A runtime
replacement invalidates the original layout. A conditional write
or a transformation such as reversal also needs a separate proof.

A selected position can travel through a local binding or a function
that builds a new list. Keep its original setting, getter and row.
This applies to `List.first/1`, `List.last/1`, a pattern binding the
first or second element and a reversed list with a known layout.

A deletion changes whether the setting exists without supplying a
replacement list. Check for writes and deletions separately from the
length of the startup list. An optional replacement in runtime
configuration also invalidates the initial layout. The fallback of
a getter or a list operation may itself name an unavailable module.

When a caller binds `m = hd(mods())`, writes the setting and then
stores `[m]`, the head belongs to the earlier read. Retain its getter
without evaluating it again. For a mutable setting, use the startup
head only if no assignment reaches that particular read. Consider
each invocation of a shared writer. A getter that may run on both
sides of a store cannot assume it sees startup.

The copy and snapshot fixtures include 85 entries. Twenty-nine run
under both tested inputs. The other 56 can call an unavailable module
for at least one input. Check the handler locations separately from
the output. The controls include an eager fallback, optional
deletion, repeated reads in a helper and recursion, and a closure
selected from a list. Unit tests cover 4,096 linked copies, a cycle
with no input and a late conflict.

### Empty list views with explicit defaults

Dropping two elements from either an empty list or a two-element
list leaves no receiver. When all the possible inputs are empty,
the fallback of `List.first/2` or `List.last/2` supplies the only
module. Keep the fallback's location and the effects of evaluating
both arguments. If a branch can still contribute an element, its
module needs checking too. A deletion can expose a different list
without writing a replacement. The initial length alone cannot
prove that a mutable setting is empty.

The snapshot fixture adds ten cases to the earlier 85. Two more
programs run with both inputs. The other eight can reach missing
code, including a handler installed by an eager default. Check
the configuration key and the selected module in both targets.
For a computed module the diagnostic must report the uncertainty.

### Forwarding writer calls

A chain of helpers can forward the same arguments to a writer. Walk
the entire chain during the backward pass so every relevant function
is accounted for. Keep the demand from each outer call distinct.
Only collapse a call that passes the parameters in their original
order without doing anything else. A cycle proves nothing.

The writer can construct a list with literals and parameters in
different slots. Record the source of each selected module. A getter
used as a tail still needs its own proof. The fixture checks repeated
calls, a saved list, a swap and a runtime replacement.

### Indexed callbacks

For a configured list, trace the element chosen by `Enum.at/2`,
`Enum.at/3` and `Enum.fetch!/2`, including negative indices and
forwarding helpers. A supplied default runs even for a valid index.
Only a reachable default contributes a possible callback. An earlier
pass may visit a caller before its getter, so preserve a known
fixed-length getter at the first visit. A spurious module origin
would persist as the analysis accumulates facts.

The positions fixture checks the selected locations and diagnostics
on both targets. A separate comparison with pinned Elixir exercised
six entries under both targets with one, two and four workers,
including the printed effect of an unused default.

### Minimum and maximum atoms

Taking a minimum or maximum keeps the first occurrence on a tie.
Trace the winning input row after applying any earlier list operations.
If a computed value can change the winner, check all remaining
candidates. A program that only prints an extremum assigns no module
role to the selected atom.

Both targets cover repeated atoms, reversed input, a helper, a missing
module and an unrestricted write. Four independently compiled examples
matched pinned Elixir on both targets with one, two and four workers.
### Sorting and removing duplicates

`Enum.sort/1` orders the full atom names. For equal atoms, keep the
source order. `Enum.uniq/1` keeps the first occurrence in its input,
including after a reversal. Group rows by the assignment and length
that supplied them before applying either operation. If an unknown
value can change the rank, retain every candidate for dispatch. The
first row of a nonempty list is still the first after removing duplicates.

Two stable sorts in sequence require only the final direction. Removing
duplicates once suffices since sorting, reversing and slicing cannot
introduce new copies. Together with the length bound on slices, this
keeps the set of summaries finite for recursive callers.

A concrete model checks all 7,776 five-operation sequences over a list
with repeated atoms. The positions tests check both targets, including
ordinary data, dispatch through helpers and replacement writes. Seven
independently compiled programs matched pinned Elixir on both targets
with one, two and four workers.
### Counts and selected list segments

A positive count acts on the front of the current list and a negative
count acts on the back. Taking a suffix preserves its order. A helper
can therefore select a different element after reversing the input.
Resolve each selection against the length at that point. For a runtime
count, retain all rows the preceding operations could still expose.

Only keep operations that can reduce the maximum remaining length.
This bounds the number of operations in a recursive summary. The unit
test compares triples of operations with concrete list results, including
zero, counts beyond the end and an offset as large as the machine word.
The positions checks cover both targets. Five independently built
examples matched pinned Elixir with one, two and four workers on each.

### Reversed lists and copied lists

A list view records how many rows have been consumed from each end and
whether enumeration runs backwards. Reversing switches the end used by
the next tail operation. Each read still points to its original row in
the configuration or the most recent write. Apply the view separately
to each possible length, after substituting the caller's list. Copying
a list with `Enum.to_list/1` preserves the same rows.

The unit test checks every sequence of eight tail and reverse operations
against concrete lists of length zero through six. The positions checks
cover module selection, missing code, unrestricted writes and an ordinary
data use on both targets. Six independently built examples matched pinned
Elixir on both targets with one, two and four workers.

### Tagged list fetches

`Enum.fetch/2` returns `{:ok, value}` or `:error`. Trace a receiver
only through the second field of a successful result. A missing index
contributes no receiver. Resolve a negative index against each possible
list length, including when a forwarding function receives the list.
If the index is unrestricted, check every row it could select.

For a scalar configuration write, narrow a bound result only when the
list and position alternatives are completely known. Include every call
to a helper that stores a parameter. A trace containing one literal
can still omit a computed branch, as in a list built by prepending a
computed element to a known tail. Retain the wider type in that case.

The positions tests exercise both targets, including repeated calls,
a computed element that remains ordinary data and a computed element
used for dispatch. Seven independently compiled programs matched pinned
Elixir on each target with one, two and four workers. The comparison
ran separately from the program builds.

### Nested list generators

In `for row <- [list], x <- row`, the outer generator supplies an
entire list to the inner generator. The compiler now passes the
origins of its elements through that binding. Use this rule only
when iterating the whole outer list. A summary of all rows cannot
identify the first row, the last row or a suffix.

The regression cases in `tests/m0/independent-config-endpoints.sh`
cover both a read before the next write and a filter before a write.
Previously the report included only the initial module. It now
includes both list elements at their own source locations. The
ordinary atom beside the selected item remains data. The native
and actor tests also check the missing module diagnostic.

The focused comparison on December 20 covered 24 runs with one, two
and four workers plus two exact diagnostics. The two successful
programs matched pinned Elixir for both inputs. The failing program
reaches the missing callback on the second iteration in Elixir.
ExNative diagnoses that callback at build time under decision 0011.

### Computed keys and duplicate rows

A computed key can repeat an earlier literal. Given
`[{:handler, A}, {key, B}]`, a first lookup always returns A.
When the key is `:handler`, a map made from those pairs selects B
and enumeration sees both. For `:label` only A is a handler.
Keep the source occurrence of each possible receiver, including
when A and B name the same atom.

The order proof visits both operands of a map lookup in reverse
evaluation order. For a key expression that changes the setting,
`Map.fetch!` and `Map.fetch` see the previous map. The corresponding
Erlang calls `:maps.get` and `:maps.find` see the updated map.
The tests in `tests/m0/independent-positions.sh` check the exact
module sites and missing-module diagnostics in both target modes.

On December 20 the focused comparison against Elixir 1.20.5
covered both keys and all three selections. The six answers matched
in 36 native and actor runs with one, two and four workers.
The four operand-order examples also matched the reference. The
two map-first cases reach the missing module in Elixir and receive
a build-time diagnostic in ExNative under decision 0011.

When one write feeds several lookups, keep each field with its
lookup direction. In a list with a literal handler, a computed key
and a literal label, the first handler and last label always come
from the literals. Looking up the first label and last handler
instead can expose the computed value. The regression checks both
directions, including the case where the middle module is missing.

### Eager lookup defaults

The result of a lookup and the effects of its arguments are separate.
Both `Keyword.get/3` and `Map.get/3` evaluate the collection before
the key and default. If a default overwrites a setting, the lookup
uses the snapshot already taken, and later lookups see the new
setting even when the first lookup found its key. The argument order
of `:maps.get/3` puts the key first.

The source-position fixture covers inline and nested getters, a write
from the key, and a write from a default on a hit. The initial
duplicate handlers have distinct missing module names so a check
cannot pass by rejecting the wrong one. On December 20 the five
successful entries matched pinned Elixir across 60 native and actor
runs with two keys and one, two and four workers.

### Writes inside collection operations

A predicate can change the next receiver even though it returns a
boolean. For example, if `bad_map()` installs a missing handler and
`set_handler()` restores the real one, `Map.has_key?(bad_map(),
set_handler())` leaves the real handler installed. In
`:maps.is_key(set_handler(), bad_map())`, the missing handler wins.
The same distinction applies to `Map.put/3` and `:maps.put/3`.
Use the typed operands in source order for eager operations. Branch
bodies and callbacks still require separate control flow.

On December 20, pinned Elixir 1.20.5 selected the real handler in
14 of 16 examples and reached the final missing handler in two.
Both targets had previously blamed the initial handler in all 16.
The corrected build matched all 32 receiver checks. The 14 valid
examples also matched the reference in 168 native and actor runs
across two keys and one, two and four workers.

Order tests need two writers. The grouped regression includes
competing writes in map entries, list elements and tails,
and the index of `Enum.take/2`. The Kernel and Erlang predicates
take their map arguments in opposite positions. The `:maps.get/3`
adapter also evaluates the key first. A second comparison used two
available handlers to check the runtime result in both directions.
The 48 executions and all 192 runs through the grouped example
agreed with pinned Elixir. The grouped cases reuse one compiler
invocation per target.

### Strict operands and duplicate keyword entries

When two operands write an application setting, the second evaluated
operand determines what a subsequent read observes. A backwards walk
therefore visits eager operands in reverse. A skipped operand of
`and` or `or` cannot be counted on to replace the startup value.

A conditional replacement can leave the original keyword list
visible. `Keyword.fetch!/2` takes the first occurrence. `Map.new/1`
retains the last. Track each endpoint's module choices, source
locations and origin of uncertainty separately. An unrestricted
module in the other position is ordinary data for that lookup.
An unrestricted selected module still requires
`EXN-CONFIG-MODULE` pointing to its source.

The positions fixture checks both target modes, including distinct
locations for repeated occurrences of the same module. In a separate
comparison against pinned Elixir, 17 scalar branches and four
conditional reads agreed for two keys with one, two and four workers
on each target (252 runs). Swapping the dynamic entry between the
two ends added 48 matching runs. These include a missing module
supplied at startup in the position the program never calls.

### Literal handlers at either end of a runtime list

An append can determine which handler a program calls even when its
result has no fixed length. For example, after writing
`computed() ++ [Missing.Label, MyApp.Handler]` to an application
setting, `List.last/1` selects `MyApp.Handler`. The other atoms are
data. Store the literal positions at each end with the write and
resolve the read against its reaching writes. A saved read keeps its
own positions after a replacement. An index in the unknown middle
still requires `EXN-CONFIG-MODULE`.

A reverse exchanges the ends. A take can hide one end even if its
count exceeds every fixed list in the program. For example, taking
the first 1,000 items can still remove the final handler from a
1,001-item runtime list. The projection records which original ends
a folded cut could hide. The Rust test compares these projections
with concrete lists longer than its analysis bound.

The positions check covers direct appends, `Enum.concat/2`, a helper
that exchanges its parameters, defaults, saved reads and reversals.
Eight valid entries also matched the pinned Elixir output in 144
executions across the native and actor targets, with one, two and
four workers and three input lengths. The longest runtime operand
contained 1,001 atoms.

### Appends across list-building helpers

A function can supply one end of a configured list even if the rest
depends on runtime data. For example, given
`defp suffix(rows), do: rows ++ [MyApp.Handler]`, the call
`suffix(computed())` fixes the last item. Recording that item at the
call site would lose the original location inside the helper.

The full layout and partial endpoint analyses use the same walk through
the helper calls. They follow whole-value bindings and argument
permutations back to the operand that supplied the value. A helper's own
expression retains its defining scope. Only an argument that reaches the
outermost caller can use the caller's local bindings. The walk stops at
a repeated call and never executes a second copy of an argument's effects.

The position fixture checks both ends, a binding, nested calls, swapped
arguments, a nested append, a named missing module and a computed choice.
Eight successful entries matched the pinned Elixir output in 144 native
and actor executions over one, two and four workers and three input
lengths, including 1,001 runtime items.

### Positions across adjacent fragments

In `(rows ++ [MyApp.Handler]) ++ [label]`, the label occupies one
position even if its value comes from the environment. An index of
`-2` selects the literal handler. An index of `-1` still requires the
usual analysis of the label. Replacing `[label]` with a list of unknown
length makes the position of the handler relative to the end unknown.

Walk the append operands from each end in order. Skip empty lists, count
each literal slot and stop at the first unknown width. A computed slot
has no source witness of its own and must fall through to the regular
receiver analysis. The width bound includes a chain of adjacent literal
fragments. The compiler counts these slots in a single traversal of
the syntax tree, without following recursive calls or counting lists
inside an unrelated element as part of the outer list.

The position checks include both associations of an append, nested
`Enum.concat/2`, helper arguments, reversal, an empty fragment, a
12-fragment prefix, runtime values, missing modules and a take that can
remove the endpoint. Eight entries matched pinned Elixir in 144 native
and actor executions with one, two and four workers. Separate probes
also checked literal runs of up to 32 fragments on both targets.

### Duplicate keys in replacement lists

A definite overwrite removes the previous member from the named lookup. Converting a failed equality test for that member into an unknown write prevented positional analysis from using the stored rows. Preserve per-row positions and separate first and last selectors, while still propagating unknown choices from reachable writes.

The original compiler rejected four cases per target in the written-pair fixtures. The corrected compiler accepted all 62 positive examples on both native and actor targets. The four affected examples identified the correct callback occurrence at column 58 or 144. The eight corresponding missing-module controls and six unrestricted-write controls were still rejected. The complete project checks remain part of the broader configuration validation task.

### Positional reads across duplicate keys and helper returns

A first-match lookup can skip a shadowed keyword member. A list pattern
or endpoint still sees the original tuple. Track its key and value at
the same physical position and shift the tail when a local expression
prepends pairs. A helper can also supply the key that shadows a literal.
Retain the exclusion through caller substitution so that an impossible
named field cannot invalidate a reachable positional write.

When a named helper returns a literal list directly, match the expanded
result against that clause's source before attaching alias positions.
The repeated token used as a label stays an ordinary atom. A call that
selects a different callback gets its own source location.

The earlier compiler accepted an unavailable last module in a literal
list, in a prepended list and through a helper. Pinned Elixir 1.20.5
selected that module in all three. Both targets now diagnose that exact
module and accept the available first one. The comparison also covered
32 list variants, changing key order, the selected end and where the
write occurs. All 64 native and actor reports identified the selected
token. Fourteen independent negative checks retained the missing-module
and unbounded-write diagnostics.

### Matching and collecting local pairs

A tuple in a list prefix can have a more precise atom set than the
tuple used for storage. A match against a two-element list built by
prepending a pair used to abort the compiler. Match the stored
alternative by representation for containers, preserve intersections
for individual atoms and let the nested pattern check its literals.
Use the same rule for a list pattern and a projected list item.

Recover complete local pair sequences by length and physical position
after substituting helper arguments. A map collector sees the last
matching pair. Keyword.get_values/2 preserves the order of the matches,
and Keyword.fetch!/2 still sees the first. When a position lacks a
unique key or a field, keep the existing general analysis.

Pinned Elixir 1.20.5 supplied the independent outcomes for 45 programs,
including both placements of an unavailable module. Both compiler
targets passed all 90 decisions and occurrence checks. The isolated
local-pairs fixture compiled 32 native and actor programs and ran them
with one, two and four workers. It compared the complete diagnostics
for bad configurations, including the named setting.

### Keeping local pair alternatives in order

Lists of the same length can put different keys at the same index.
Keep the tuple fields of each alternative together so that a name
and a value from two different branches cannot become a new pair.
The physical view includes tuples introduced through a local binding.
A put removes every prior occurrence of the key and prepends one entry.
A delete keeps only the other entries. When a helper supplies the key,
resolve the exclusions at the call site.

The previous compiler accepted six missing-handler programs and
rejected four programs after a deletion or replacement removed the
missing handler. The controls exercise both map construction and
enumeration. Pinned Elixir 1.20.5 provided 56 independent outcomes
for the 28 new inputs with and without the branch flag. The isolated
local pair check built and ran 68 native and actor programs with one,
two and four workers. Each negative test compared the full diagnostic.
A separate sweep checked 66 target decisions and repeated 90 earlier
receiver and source-position checks.

### Conditional keys and duplicate callbacks

A conditional entry can change the length of the matching list without
changing which callback comes first or last. Track the number of possible
matches on both sides of each value. When a key expression has several
known results, apply each put or delete to the original sequence. A put
must remove the same key that it prepends.

The previous compiler accepted four possible calls to a missing handler
and rejected six uses of a configuration atom as data. Pinned Elixir
1.20.5 ran all 21 selectors under both branch choices separately, then
ran the combined fixture. The compiler checked each selector individually
in both targets and identified only the handler in the combined source.
The independent fixture runs the combined native and actor binaries with
both choices and one, two and four workers. Combining the runtime checks
adds two Cargo builds while retaining the separate diagnostic checks.

### Keyword edits with a runtime atom

An atom made from an environment variable can be a name already in
the list or an unrelated name. In the second case deleting it leaves
the original order intact. A put also adds its own pair at the front.
Retaining only the first named field lost the last duplicate in four
missing-handler examples and rejected two uses of an atom as data.

The reference ran each of the same 21 selectors with the key set to
callback and with the default label, and repeated both choices in a
combined program. Both targets check each diagnostic separately and
run the finite and unrestricted key programs with one, two and four
workers. The scoped Nix check builds 72 independent programs in all.

### Bounding recursive keyword merges

A bound on list length does not bound the work of enumerating every
combination of branches. Merging a build setting with a nested runtime
override produced 1,686 ordered sequences in one recursive helper at
a maximum length of eight. The original compiler passed 12 GiB of
resident memory on the project check. A separate run with a 1 GiB
address-space limit reproduced the failure on three consecutive
revisions. The three preceding compilers all completed under that limit.

Bound distinct ordered alternatives as well as list length. Keep facts
from earlier passes and fold an overflowing batch into unranked tuple
fields and possible named values. This avoids choosing a subset based
on traversal order. An overlong keyword update must retain the same
information instead of discarding its remaining fields.

Rust tests count the retained alternatives and require convergence for
two and six branches. They also check a short length bound and repeated
edits with an unknown key. The isolated check runs the original runtime
configuration fixture under the 1 GiB compiler limit, then builds and
executes the emitted program. Pinned Elixir 1.20.5 independently
confirmed both settings, including the nested HTTP port and the limits
merged across configuration files. The focused run includes all 72
earlier native and actor programs plus this configuration program and
244 independent receiver decisions.

### Recursive list reconstruction

The compiler can keep a caller's list origins when every successful
return reproduces the input. Check both the exact empty case and the
recursive step. Require a single original head or every tuple field
in its original position, followed by a call to the same instance
on the unchanged tail. Other bodies use ordinary call analysis.
The original call and its effects still run.

In an independent 48-case sweep, the prior compiler missed twelve
possible missing-module calls and twelve source roles across both
targets. Pinned Elixir 1.20.5 supplied the reference outcomes. Separate
fixtures also replace a field and check that the old origin disappears.
Both targets run the generated programs with one, two and four workers.
