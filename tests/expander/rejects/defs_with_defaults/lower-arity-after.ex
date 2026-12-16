# Rejected: a definition of an arity that another definition's defaults
# already fill.
defmodule ExpanderReject do
  def f(a, b \\ 1), do: a + b
  def f(a), do: a
end
