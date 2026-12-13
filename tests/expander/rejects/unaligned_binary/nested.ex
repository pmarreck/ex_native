# Rejected: a nested bitstring of one bit spliced as a binary.
defmodule ExpanderReject do
  def f, do: <<(<<1::1>>)::binary>>
end
