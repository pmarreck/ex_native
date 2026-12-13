# Rejected: an alias of an Erlang module, whose alias Elixir cannot infer.
defmodule ExpanderReject do
  alias :lists
  def f, do: :ok
end
