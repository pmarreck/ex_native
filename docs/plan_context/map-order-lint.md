# Linting code that assumes a map order

Elixir guarantees no map order, yet code, including Elixir's own tests,
sometimes compares map-derived sequences as if it did. ExNative can warn
about it with the same compile-time dataflow analysis as key taint
(map-key-taint.md), tracking order dependence instead of untrusted input
(owner suggestion, 2026-11-27).

- **Sources:** values whose content depends on iteration order:
  `Map.keys/1`, `Map.values/1`, `Map.to_list/1`, `Enum` functions and `for`
  over a map, and `inspect` of a map that may hold more than one key.
- **Sinks:** order-sensitive observations: equality or a pattern match
  against a fixed list or binary, and positional access such as `hd/1`,
  `Enum.at/2`, `List.first/1`, and `List.last/1`.
- **Cleared by** operations that remove order: `Enum.sort/1,2`,
  `MapSet.new/1`, `Map.new/1`, and order-insensitive folds such as
  `Enum.sum/1`, `Enum.count/1`, and `Enum.member?/2`.
- **Not flagged:** printing an order-dependent value, which is merely
  unspecified, not wrong.

The warning, `EXN-MAP-ORDER`, names the comparison and the path from the
map. Builds report it for reached code; `exn lint` checks every function,
since test code is rarely reached from an entry point. Run over the Elixir
tests that tests/upstream extracts, it lists the candidates for the
order-independent rewrites that decision 0006 calls for.
