# Rejected: a bitstring type no macro defines.
defmodule ExpanderReject do
  def f(x), do: <<x::foo>>
end
