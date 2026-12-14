# Rejected: undefined local calls in public functions, in a private one a
# public function reaches, and in two that nothing calls, which tell the
# order Elixir's type checker visits definitions in.
defmodule ExpanderRejectUndefinedReach do
  def a, do: first_missing()
  def c(x), do: b_helper(x)
  def d, do: last_missing()
  defp b_helper(x), do: helper_missing(x)
  defp aa_unused, do: unused_missing()
  defp zz_unused, do: other_unused_missing()
end
