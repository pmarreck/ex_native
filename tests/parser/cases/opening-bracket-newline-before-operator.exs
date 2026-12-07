# Accepted: Elixir's tokenizer drops a newline before a binary operator
# that cannot be unary, `//` among them, so neither the bracket nor the
# operator before it records that newline.
f(
// x)
value =
// utc_value(year)
