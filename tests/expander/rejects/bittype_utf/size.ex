# Rejected: a size on a utf8 segment.
defmodule ExpanderReject do
  def f(x), do: <<x::utf8-size(8)>>
end
