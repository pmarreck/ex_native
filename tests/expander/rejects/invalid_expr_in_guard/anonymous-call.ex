# Rejected: an anonymous function called in a guard.
defmodule ExpanderReject do
  def f(g) when g.(), do: g
end
