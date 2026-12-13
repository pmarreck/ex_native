# Rejected once: the try stops the file before the next function expands,
# so its undefined variable is never reported.
defmodule ExpanderReject do
  def f(y) do
    try do
      y
    end
  end

  def g, do: x
end
