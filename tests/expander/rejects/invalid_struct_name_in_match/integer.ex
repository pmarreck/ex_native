# Rejected: an integer as a struct's name in a pattern.
defmodule ExpanderReject do
  def f(%1{}), do: 1
end
