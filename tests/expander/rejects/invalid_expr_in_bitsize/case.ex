# Rejected: a case in a bitstring segment's size, which a pattern expands
# as a guard.
defmodule ExpanderReject do
  def f(<<x::size(case 1 do _ -> 8 end)>>), do: x
end
