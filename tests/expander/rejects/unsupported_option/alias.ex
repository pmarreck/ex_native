# Rejected: an alias given an option it does not take.
defmodule ExpanderReject do
  alias ExpanderRejectTarget, only: [f: 0]
  def f, do: :ok
end
