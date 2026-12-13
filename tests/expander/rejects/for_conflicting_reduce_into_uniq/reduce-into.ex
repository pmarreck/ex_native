# Rejected: reduce together with into.
defmodule ExpanderReject do
  def f(l) do
    for x <- l, reduce: 0, into: [] do
      acc -> acc + x
    end
  end
end
