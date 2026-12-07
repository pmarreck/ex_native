# Accepted: Elixir's tokenizer drops a newline before `//`, so the `fn`
# before it records none.
fn
  // 0 -> 1
  1 -> 2
end
