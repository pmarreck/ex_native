# Rejected: a comprehension whose last argument is a list of no pairs:
# Elixir skips what is not a pair and finds no :do option.
defmodule ExpanderReject do
  def f(l), do: for(x <- l, [1])
end
