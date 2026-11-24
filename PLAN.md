# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).


## M2

- [ ] Qualify the remaining M2 native type contracts, struct values, and structural equality.
- [ ] Extend G03 coverage to float arithmetic and integer radix conversions.

## M3

- [ ] Lower ordered clauses, structural patterns, pins, guards, and source errors, with differential checks for bindings and fallthrough.
- [ ] Lower control flow including `with` and verify scope, failure values, and unmatched `else`.

## M4

- [ ] Lower synchronous native tail calls and verify direct and mutual recursion on a bounded stack.

## M5

- [ ] Lower binary and bitstring construction and matching, with differential coverage for aligned and unaligned segments, signedness, endianness, dynamic sizes, failure, and trailing bits.
- [ ] Qualify Unicode, charlists, and built-in and custom sigils.

## M6

- [ ] Lower `for` comprehensions with list, range, and binary generators, pattern filtering, guards, and collection options.
