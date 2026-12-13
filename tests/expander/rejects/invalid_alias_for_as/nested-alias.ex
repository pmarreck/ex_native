# Rejected: :as given an alias of more than one part.
defmodule ExpanderReject do
  alias ExpanderRejectTarget, as: Nested.Name
  def f, do: :ok
end
