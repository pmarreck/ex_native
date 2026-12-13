# Rejected: :only given an atom import does not take.
defmodule ExpanderReject do
  import Bitwise, only: :everything
  def f, do: :ok
end
