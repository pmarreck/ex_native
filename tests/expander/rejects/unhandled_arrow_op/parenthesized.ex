# Rejected: a -> clause outside any construct that takes clauses.
defmodule ExpanderReject do
  def f(x), do: [(x -> 1)]
end
