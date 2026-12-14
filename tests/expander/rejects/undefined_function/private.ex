# Rejected: undefined local calls in private functions, one that a public
# function reaches and one that nothing calls.
defmodule ExpanderRejectUndefinedPrivate do
  def run(x), do: helper(x)
  defp helper(x), do: not_here(x)
  defp unused(x), do: never_reached(x)
end
