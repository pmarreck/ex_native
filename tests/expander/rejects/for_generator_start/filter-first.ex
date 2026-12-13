# Rejected: a comprehension that starts with a filter.
defmodule ExpanderReject do
  def f(l), do: for(true, x <- l, do: x)
end
