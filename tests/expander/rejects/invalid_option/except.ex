# Rejected: :except given something other than a keyword list.
defmodule ExpanderReject do
  import Bitwise, except: :band
  def f, do: :ok
end
