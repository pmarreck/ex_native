# Rejected: reduce with a body that is not -> clauses.
defmodule ExpanderReject do
  def f(l), do: for(x <- l, reduce: 0, do: x)
end
