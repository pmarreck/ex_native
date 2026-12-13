# Rejected: a function of a required module of Elixir's, called in a guard.
defmodule ExpanderReject do
  require Integer
  def f(x) when Integer.parse(x), do: x
end
