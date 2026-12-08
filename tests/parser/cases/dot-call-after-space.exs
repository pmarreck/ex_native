# Elixir's tokenizer skips spaces and newlines after a `.`, so a `(` after
# them still calls an anonymous function.
f = fn -> 1 end
f . ()
f .  ()
f.
  ()
g = fn x -> x end
g . (1)
