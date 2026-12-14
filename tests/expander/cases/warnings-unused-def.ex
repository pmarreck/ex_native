# Private functions no public function reaches, which Elixir's type
# checker warns of as each module's expansion ends, after the warnings
# of its expansion, the last name first: one that only an unused
# function calls is unused too.
defmodule ExpanderCase.WarningsUnusedDef do
  def run(x), do: used(x)

  defp used(x), do: x
  defp zeta(x), do: alpha(x)
  defp alpha(x), do: x
  defp beta(x, y), do: {x, y}
  defp beta(x), do: x
  defp delta(x, ignored), do: x
end

defmodule ExpanderCase.WarningsUnusedDefSecond do
  def run(x), do: x

  defp gamma(x), do: x
end
