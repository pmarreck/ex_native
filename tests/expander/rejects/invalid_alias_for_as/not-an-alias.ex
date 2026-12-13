# Rejected: :as given an atom that is no alias.
defmodule ExpanderReject do
  alias ExpanderRejectTarget, as: :target
  def f, do: :ok
end
