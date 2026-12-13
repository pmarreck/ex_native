# Rejected: two types for one segment.
defmodule ExpanderReject do
  def f(x), do: <<x::integer-float>>
end
