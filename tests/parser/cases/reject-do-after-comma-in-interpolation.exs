# Elixir's tokenizer rejects a `do` after a comma as it reads it, in
# interpolated code too (found by the whole-error rescan of the mutation
# seeds).
"#{f(a, do.: 1)}"
