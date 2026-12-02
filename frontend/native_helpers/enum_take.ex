defmodule ExNative.Native.EnumTake do
  @moduledoc false

  def take(_enumerable, 0), do: []

  def take(enumerable, amount) when :erlang.andalso(is_integer(amount), amount > 0) do
    {_status, {_remaining, items}} =
      Enumerable.reduce(enumerable, {:cont, {amount, []}}, &take_item/2)

    :lists.reverse(items)
  end

  def take(enumerable, amount) when :erlang.andalso(is_integer(amount), amount < 0) do
    {_status, items} =
      Enumerable.reduce(enumerable, {:cont, []}, fn item, items -> {:cont, [item | items]} end)

    take_tail(items, -amount, [])
  end

  defp take_item(item, {1, items}), do: {:halt, {0, [item | items]}}
  defp take_item(item, {remaining, items}), do: {:cont, {remaining - 1, [item | items]}}

  defp take_tail(_input, 0, output), do: output
  defp take_tail([], _remaining, output), do: output
  defp take_tail([item | rest], remaining, output), do: take_tail(rest, remaining - 1, [item | output])
end
