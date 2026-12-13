# Rejected: rescue of an integer, which is no exception.
defmodule ExpanderReject do
  def f(x) do
    try do
      x
    rescue
      1 -> :one
    end
  end
end
