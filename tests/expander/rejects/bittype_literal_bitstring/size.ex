# Rejected: a size given to a literal bitstring segment.
defmodule ExpanderReject do
  def f, do: <<(<<1>>)::size(8)>>
end
