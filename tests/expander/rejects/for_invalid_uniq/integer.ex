# Rejected: a uniq option that is not a boolean.
defmodule ExpanderReject do
  def f(l), do: for(x <- l, uniq: 1, do: x)
end
