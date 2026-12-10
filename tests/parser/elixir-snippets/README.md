# Elixir snippets

Copies of the `.ex` and `.exs` files of the
[elixir-snippets](https://github.com/pmarreck/elixir-snippets) repository at
commit `8f72ff7`, unmodified apart from the names below, under its license
(`LICENSE`). They are part of the parser corpus, like every `.ex` and
`.exs` file under `tests`: the parser oracle records what pinned Elixir's
`Code.string_to_quoted/2` returns for each one, ExNative's own parser must
return the same, and its alias resolution must name the modules the compiler
traces in each file it can compile on its own
([native frontend](../../../docs/plan_context/native-frontend.md)). Nothing
here is built or run; `tests/snippets` holds adapted copies of some of them
that the native checks build and run.

Names with spaces or quotes have underscores here, as the rest of the
repository's names do:

| Original | Here |
| --- | --- |
| `cool function to pull out a cookie value from an array of tuples.exs` | `cool_function_to_pull_out_a_cookie_value_from_an_array_of_tuples.exs` |
| `example of "for" syntax.exs` | `example_of_for_syntax.exs` |
| `example of using ExCrypto.exs` | `example_of_using_ExCrypto.exs` |
| `example use of Stream.unfold to generate a Fibonacci series.exs` | `example_use_of_Stream.unfold_to_generate_a_Fibonacci_series.exs` |
| `how to hash some data.exs` | `how_to_hash_some_data.exs` |
| `how to update a changeset value on the fly.exs` | `how_to_update_a_changeset_value_on_the_fly.exs` |
