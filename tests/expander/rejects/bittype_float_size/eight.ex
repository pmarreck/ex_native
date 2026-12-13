# Rejected: a float segment eight bits wide.
defmodule ExpanderReject do
  def f(x), do: <<x::float-size(8)>>
end
