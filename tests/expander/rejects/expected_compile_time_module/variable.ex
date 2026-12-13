# Rejected: an alias of a variable, which is no module at compile time.
defmodule ExpanderReject do
  def f(module) do
    alias module
    :ok
  end
end
