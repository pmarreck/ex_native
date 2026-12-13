# Rejected twice: an undefined variable in each of two functions. Elixir
# logs the first and expands the second function too.
defmodule ExpanderReject do
  def f, do: x
  def g, do: y
end
