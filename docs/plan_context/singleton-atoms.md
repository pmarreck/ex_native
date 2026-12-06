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

Add a shape kind for a finite set of atom names, for example
`Shape::Atoms(BTreeSet<String>)`, interned like other shapes. It has the same
run-time representation as `Type::Atom`, so emitted code does not change. The
lattice rules:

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

1. Add the kind and a `Shapes::is_atom(ty)` predicate, and replace exact
   comparisons with it mechanically. Widen atom sets to `Type::Atom` at every
   join, so behavior is unchanged and the suite stays green.
2. Keep atom sets through tuple elements, map fields, and function returns,
   and widen them only at joins that exceed the bound, through kinds.
3. Use the sets where they pay off: restrict closed-world dispatch candidates
   for `apply/2,3` and `function_exported/3`; narrow case clauses on literal
   atoms (replacing `known_atoms`); and trace application environment cells to
   dispatch sites for EXN-CONFIG-MODULE.

The owner approved this staged plan on 2026-12-06: stage 1 proceeds alongside
the native parser, and stages 2 and 3 use the parser's alias fact table once it
exists. Each stage is verified by the full suite. Stage 3's dispatch restriction has
a direct control: the Logger default-handler comparison drafted with the
startup code, which fails today with the typing error above.
