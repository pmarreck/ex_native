# Accepted: a `//` starting the line after `...` or `@` is their unary
# operand: Elixir's tokenizer drops the newline, and only a `/` on the same
# line makes `...` or `@` a name.
...
//1
x = ...
//1
@
//1
