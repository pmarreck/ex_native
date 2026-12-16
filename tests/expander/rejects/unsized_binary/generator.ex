# A generator must know how far to advance even at the last segment.
defmodule ExpanderReject do
  def f(data), do: for(<<x::binary <- data>>, do: x)
end
