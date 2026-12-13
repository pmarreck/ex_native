# Rejected: a try given an option it does not take.
defmodule ExpanderReject do
  def f(x), do: try(do: x, after: :ok, finally: :ok)
end
