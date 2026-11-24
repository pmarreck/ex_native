# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).


## M3

- [ ] Extend ordered matching to function clauses, list/map/struct patterns, guard refinements, and source errors.
- [ ] Lower control flow including `with` and verify scope, failure values, and unmatched `else`.

## M4

- [ ] Lower synchronous native tail calls and verify direct and mutual recursion on a bounded stack.

## M5

- [ ] Extend binary and bitstring construction and matching to dynamic lengths, binary tails, other segment types, and arbitrary bytes.
- [ ] Qualify Unicode, charlists, and built-in and custom sigils.

## M6

- [ ] Lower `for` comprehensions with list, range, and binary generators, pattern filtering, guards, and collection options.
