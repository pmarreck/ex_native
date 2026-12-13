# Private functions: those a public function reaches, directly or through
# other private ones, and those nothing reaches, which Elixir lists as
# unreachable.
defmodule ExpanderCase.Reachability do
  def run(x), do: step(x)

  defp step(x), do: finish(x + 1)
  defp finish(x), do: x * 2
  defp unused(x), do: only_from_unused(x)
  defp only_from_unused(x), do: x
end
