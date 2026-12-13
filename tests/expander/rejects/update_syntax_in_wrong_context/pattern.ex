# Rejected: map update syntax in a pattern.
defmodule ExpanderReject do
  def f(%{x | a: 1}), do: x
end
