# Comparing type diagnostics

Elixir 1.20 [infers types without requiring annotations](https://elixir-lang.org/blog/2026/06/03/elixir-v1-20-0-released/).
Its warnings can reveal bugs even when the compiler exits successfully.
Use the pinned reference in separate comparisons. Keep the Rust compiler
independent of checker chunks and reference recordings.

The expansion comparison already checks a subset of checker diagnostics.
In a separate test, `def classify(x) when is_integer(x)` appeared before
`def classify(7)`. Elixir and both independent targets reported the same
redundant clause at line 3, column 7 with the same inferred integer type.
The reference filter in `tests/expander/oracle.exs` currently selects
these warnings, shadowed clauses and missing macro requirements. It
does not select incompatible argument or constant condition warnings.

## Focused comparison on 2026-12-19

Compile each expression as the body of a separate public `main/0`.
Collect Elixir 1.20.5 diagnostics with `Code.with_diagnostics/1` around
`Code.compile_file/1`. Run `exn check` with `--warnings-as-errors` on
each target and no Elixir or Erlang executables on the search path.
Both independent targets gave the same results.

| Expression | Elixir | ExNative |
| --- | --- | --- |
| `String.upcase(123)` | Argument type warning | EXN-TYPE |
| `elem({:ok, 3}, 2)` | Tuple size warning | EXN-TYPE |
| `Map.fetch!([a: 1], :a)` | Argument type warning | Silent |
| `if is_integer(:ok), do: :bad, else: :ok` | Always false warning | Silent |
| `case {:ok, 3} do {:error, _} -> :error; _ -> :ok end` | Silent | Silent |
| `String.upcase("hi")` | Silent | Silent |

The map call is guaranteed to raise if executed. An enclosing rescue can
observe that failure. A separate program caught `BadMapError` and printed
`{:rescued, [a: 1]}` on Elixir and both independent targets with one, two
and four workers. Preserve these effects and attach a warning to the
offending call. Compare the warning category and location, with positive
controls for a valid map and conditions with both outcomes reachable.
Keep the existing checks on type errors and ordinary compiler warnings.

## Required map lookups

The earlier comparison exposed a missing warning for a list passed
to Map.fetch!/2. The independent compiler now warns at the call when
a literal or constructor cannot produce a map. It checks the second
argument for :erlang.map_get/2 and :maps.get/2. Variables and mixed
branches are outside this check. A unit test models the same name in
library and source exports. Only the library entry gets the warning.
The CLI also accepted a local replacement with a module redefinition
warning. An imported fetch!/2 produced the expected type warning.

Both independent targets matched the warning sites from Elixir 1.20.5
for the three calls and a rescued Map.fetch!/2. With warnings treated as
errors all four programs failed checking. The valid and mixed inputs
passed. With ordinary warnings the rescued program printed the same
result on both targets at one, two and four workers.

A separate control checked a private helper forwarding a signed float
to integer division. Both signs already warned at the same call site in
Elixir and the independent compiler. A negative integer and a float
passed to addition remained valid.
