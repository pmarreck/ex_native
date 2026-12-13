# Rejected twice: two function heads no clause follows, each logged, in
# the order of their names, and the module fails at its end.
defmodule ExpanderReject do
  def g(x)
  def f(y)
  def h(z), do: z
end
