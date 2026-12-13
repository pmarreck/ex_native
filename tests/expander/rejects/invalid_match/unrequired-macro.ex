# Rejected: a macro of a module not required, called in a pattern.
defmodule ExpanderReject do
  def f(Integer.is_odd(x)), do: x
end
