# Rejected twice: two segments of one bitstring, each with a bad type.
defmodule ExpanderReject do
  def f(x, y), do: <<x::binary-signed, y::utf8-size(8)>>
end
