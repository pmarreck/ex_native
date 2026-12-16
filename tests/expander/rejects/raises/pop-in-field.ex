defmodule ExpanderReject do
  def value(x), do: pop_in(x[:a].b)
end
