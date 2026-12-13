# Rejected: a macro of a module not required, called in a guard.
defmodule ExpanderReject do
  def f(x) when Integer.is_even(x), do: x
end
