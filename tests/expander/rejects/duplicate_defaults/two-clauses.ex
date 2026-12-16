# Rejected: defaults declared in two clauses of one definition.
defmodule ExpanderReject do
  def f(:a, b \\ 1), do: b
  def f(:b, b \\ 1), do: b
end
