# Rejected: :only and :except both given as lists.
defmodule ExpanderReject do
  import Bitwise, only: [band: 2], except: [bor: 2]
  def f, do: :ok
end
