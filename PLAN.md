# PLAN

See [completed work](docs/PLAN_LOG.md) and [the compatibility matrix](docs/compatibility.md).


## M3

- [ ] Extend structural matching and guard narrowing across multiple compatible shapes and complete source errors.
- [ ] Extend M3 control flow to strict boolean operators, nested binding expressions, and closures.

## M4

- [ ] Lower synchronous native tail calls and verify direct and mutual recursion on a bounded stack.

## M5

- [ ] Lower runtime bitstring construction with checked sizes, truncation, and float and UTF segments.
- [ ] Qualify Unicode, charlists, and built-in and custom sigils.

## M6

- [ ] Resolve custom `Enumerable` and `Collectable` implementations through reachable functions and cleanup, and qualify remaining collector and accumulator types.
