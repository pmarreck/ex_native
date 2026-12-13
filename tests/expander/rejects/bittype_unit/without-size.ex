# Rejected: a unit on an integer segment without a size.
defmodule ExpanderReject do
  def f(x), do: <<x::unit(8)>>
end
