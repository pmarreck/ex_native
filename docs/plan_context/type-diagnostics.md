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

## Definite type predicates in conditionals

The Rust frontend uses the type_check metadata from expansion to
recognize an if. The evaluator answers unary Erlang type predicates on
literals. The check also handles negation and atom patterns in an
explicit case. It leaves the expression and its effects in the program.
It does not infer the types of unknown parameters or evaluate calls
inside containers.

Both targets matched Elixir 1.20.5 on the text and line numbers of
seven constant conditions and four case warnings in one comparison.
The cases include a pattern incompatible with the result and a final
wildcard after all possible values have matched. With warnings treated
as errors both independent checks failed as intended.

A separate function printed once from the else branch and once from
the case catch-all. Its output matched on both targets with one, two
and four workers. Elixir warned at the first condition in this function.
ExNative also reported the impossible case pattern later in the same
function. Both warnings describe definite results.

### Named catch-alls after a definite type test

When a case pattern has already consumed the only possible boolean,
an unguarded binding cannot match. Report the inferred value and the
source of the binding. Ignored bindings have no type trace. Stop when
a guard or an unknown subject leaves coverage uncertain.

Both targets matched pinned Elixir on the two new warning messages,
including the binding location, and on the positions of all four
warnings. The following wildcards keep the existing warning about the
previous catch-all. Both programs ran on both targets with one, two and
four workers. All twelve outputs matched pinned Elixir. The eleven
earlier predicate messages and line numbers still agree.

## Lists passed to map operations through variables

Elixir 1.20.5 warned at Map.fetch!/2 when the argument was a
variable assigned a literal keyword list and when a required
is_list/1 guard constrained a parameter. Both independent targets
previously accepted these calls with warnings treated as errors.

The Rust frontend checks the variable version against the known
literal or the single positive guard for the current function clause.
Rebinding the variable to a map changes its version. An alternative
guard allowing maps leaves the type open. Keep the operation and
the original runtime exception so a rescue can still observe it.

Both targets matched both reference locations. With ordinary warnings
a rescued Map.fetch!/2 still returned the original list in BadMapError
on both targets at one, two and four workers. Controls include
rebinding, a disjunctive guard, an unknown parameter and a later
clause with no list guard. A second comparison matched 11 map
operation locations and names and 11 condition and clause messages
with their line numbers. Elixir participates only in verification.

## Conditional warnings after literal assignments

The earlier table records the baseline. The independent compiler now
warns on a list passed to Map.fetch!/2 and constant type predicates.
For example, after `value = :ok`, the test `if is_integer(value)` is
always false. Report the source assignment, inferred type and result.
Use the version of the variable at the test so a later assignment to
an unknown argument cannot inherit the earlier fact. Keep both branches
and the normal exception and rescue behavior.

Compare warning text and line against pinned Elixir for 13 cases
involving scalar bindings, including reassignment, negation and a case
clause that cannot match. Both independent targets agreed. Also check
11 map call sites and 11 literal condition and clause warnings per
target. This covers direct assignments of literal atoms, integers,
floats and binaries. Compound bindings and aliases need separate
origin information before reporting their inferred types.
