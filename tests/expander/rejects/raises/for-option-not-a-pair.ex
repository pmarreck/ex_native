# Rejected with a FunctionClauseError: a comprehension's options hold
# something that is not a pair, which Elixir's option check skips and its
# validation has no clause for.
defmodule ExpanderReject do
  def f(l), do: for(x <- l, [1, do: x])
end
