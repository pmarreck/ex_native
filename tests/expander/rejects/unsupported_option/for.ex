# Rejected: a comprehension given an option it does not take.
defmodule ExpanderReject do
  def f(l), do: for(x <- l, foo: 1, do: x)
end
