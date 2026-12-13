# Rejected once: the first module fails at its end, which stops the file
# before the second module, whose undefined variable is never reported.
defmodule ExpanderReject do
  def f, do: x
end

defmodule ExpanderRejectToo do
  def g, do: y
end
