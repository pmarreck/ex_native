# Rejected: a try with neither rescue, catch nor after.
defmodule ExpanderReject do
  def f(x) do
    try do
      x
    end
  end
end
