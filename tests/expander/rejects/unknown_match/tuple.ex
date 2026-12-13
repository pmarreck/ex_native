# Rejected: a tuple as a bitstring segment in a pattern, which may hold
# only variables, literals, bitstrings and pins.
defmodule ExpanderReject do
  def f(<<{a, b}>>), do: {a, b}
end
