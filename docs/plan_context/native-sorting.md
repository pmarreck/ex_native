# Native sorting

Native `Enum.sort/1,2`, `Enum.sort_by/2,3`, and `lists:sort/1,2` run
OTP's `lists` merge sort, translated from Erlang, over linked list cells.
BEAM must sort that way because its data is immutable: each merge pass
allocates new cells. Native code can copy a list into a contiguous buffer
once, sort it in place with Rust's slice sorts, and rebuild the list, or
skip the copy when the list is uniquely owned.

Rust offers two sorts. `sort_by` (driftsort) is stable; `sort_unstable_by`
(ipnsort, a pattern-defeating quicksort) is not but is faster. Both use
monomorphized comparisons, so sorting integers compares machine words
instead of generic terms.

Constraints that keep results identical to BEAM:

- Elixir documents `Enum.sort` as stable, so elements that compare equal
  keep their order. The unstable sort is only safe when equal elements
  cannot be told apart: integers, atoms, and binaries can, for example,
  but `1` and `1.0` are equal in term order and distinguishable, and any
  comparator function or `sort_by` key can make distinct elements equal.
  Those use the stable sort.
- A comparator function returns whether its first argument precedes or
  equals the second. A stable sort needs "strictly before", which is
  `not fun(b, a)`, so the translation calls the function with arguments
  swapped.
- Since Rust 1.81, the slice sorts may panic when the comparison is not a
  total order. BEAM never fails for a bad comparator; it returns some
  permutation. A comparator that native analysis cannot prove consistent
  needs a sort that cannot panic.
- The number and order of comparator calls differ between algorithms. A
  comparator with side effects, or one that raises only for some pairs,
  can observe that, so those keep the translated `lists` merge sort, which
  makes exactly BEAM's calls.
- Float term order: OTP 27 and later distinguish `0.0` and `-0.0` in
  exact comparisons; the native comparison must use the same term order
  the rest of the runtime uses.
