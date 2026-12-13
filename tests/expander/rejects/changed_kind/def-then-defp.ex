# Rejected: a function defined with def and then with defp.
defmodule ExpanderReject do
  def f(x), do: x
  defp f(x), do: x
end
