# Rejected: a struct the file defines built without a key it enforces.
defmodule ExpanderReject.Entry do
  @enforce_keys [:name, :size]
  defstruct [:name, :size, count: 0]
end

defmodule ExpanderReject do
  def f, do: %ExpanderReject.Entry{size: 1}
end
