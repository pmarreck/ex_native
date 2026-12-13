# Rejected: a try with two rescue blocks.
defmodule ExpanderReject do
  def f(x), do: try(do: x, rescue: [(_ -> 1)], rescue: [(_ -> 2)])
end
