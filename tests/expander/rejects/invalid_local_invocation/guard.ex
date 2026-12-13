# Rejected: a local function called in a guard.
defmodule ExpanderReject do
  def f(x) when g(x), do: x
  def g(x), do: x
end
