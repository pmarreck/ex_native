# Rejected: a size given to a literal string segment.
defmodule ExpanderReject do
  def f, do: <<"ab"::size(2)>>
end
