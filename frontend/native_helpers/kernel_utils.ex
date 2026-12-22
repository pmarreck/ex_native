defmodule ExNative.Std.Kernel.Utils do
  @moduledoc false

  # Only the requested prefix matters. Fill missing slots without
  # traversing an unused tail or allocating an intermediate padded list.
  def destructure(nil, count) when is_integer(count) and count >= 0, do: prefix([], count, [])
  def destructure(list, count) when is_list(list) and is_integer(count) and count >= 0,
    do: prefix(list, count, [])

  defp prefix(_, 0, items), do: :lists.reverse(items)
  defp prefix([], count, items), do: prefix([], count - 1, [nil | items])
  defp prefix([value | rest], count, items), do: prefix(rest, count - 1, [value | items])
end
