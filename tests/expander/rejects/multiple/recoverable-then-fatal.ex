# Rejected twice: an undefined variable, which Elixir logs, then a try with
# only do, which stops the file.
defmodule ExpanderReject do
  def f, do: x

  def g(y) do
    try do
      y
    end
  end
end
