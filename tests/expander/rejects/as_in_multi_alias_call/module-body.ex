# Rejected: a multi-alias given :as.
defmodule ExpanderReject do
  alias ExpanderRejectBase.{One, Two}, as: Both
  def f, do: :ok
end
