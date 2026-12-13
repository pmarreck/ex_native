# Rejected: the same key twice in a map pattern.
defmodule ExpanderReject do
  def f(%{a: x, a: y}), do: {x, y}
end
