# Rejected: undefined local calls in several functions, a call repeated,
# a capture, and a function defined after one it calls, reported in the
# order Elixir's type checker visits them.
defmodule ExpanderRejectUndefinedOrder do
  def b(x), do: {gone(x), gone(x), a()}
  def a, do: absent(1, 2)
  def capture, do: &missing_capture/2
  def nested(x), do: if_not_defined(also_gone(x))
end
