# Rejected: | outside a list or map update.
defmodule ExpanderReject do
  def f(x, y), do: (x | y)
end
