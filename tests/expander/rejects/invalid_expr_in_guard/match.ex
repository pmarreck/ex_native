# Rejected: a match inside a guard.
defmodule ExpanderReject do
  def f(x) when (y = x), do: y
end
