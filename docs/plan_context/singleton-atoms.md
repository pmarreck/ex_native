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
