# Private functions whose defaults calls leave unused: all of them, the
# last one, the last two, and one called with none, which is unused.
defmodule ExpanderCase.WarningsUnusedDefaults do
  defp all(a, b \\ 1), do: {a, b}
  defp last(a \\ 1, b \\ 2), do: {a, b}
  defp last_two(a \\ 1, b \\ 2, c \\ 3), do: {a, b, c}
  defp never(a \\ 1), do: a

  def run, do: {all(1, 2), last(1), last_two(1)}
end
