# Rejected: signed on a binary segment.
defmodule ExpanderReject do
  def f(x), do: <<x::binary-signed>>
end
