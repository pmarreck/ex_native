# Rejected: :: outside a bitstring or typespec.
defmodule ExpanderReject do
  def f(x, y), do: x :: y
end
