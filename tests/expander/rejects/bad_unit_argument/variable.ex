# Rejected: a unit that is not an integer.
defmodule ExpanderReject do
  def f(x, y), do: <<x::size(8)-unit(y)>>
end
