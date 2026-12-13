# Rejected: a float as a bitstring type.
defmodule ExpanderReject do
  def f(x), do: <<x::1.5>>
end
