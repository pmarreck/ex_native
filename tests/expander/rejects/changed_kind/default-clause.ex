defmodule ChangeKind do
  defp flag(0), do: :zero
  def flag(x, limit \\ 10), do: x < limit
end
