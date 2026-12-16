# Rejected: defaults that fill the arity of another definition with
# defaults.
defmodule ExpanderReject do
  def f(a, b \\ 1), do: a + b
  def f(a, b \\ 1, c \\ 2), do: a + b + c
end
