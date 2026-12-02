defmodule ExNative.Std.Enumerable do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def count(list) when is_list(list), do: {:ok, length(list)}

  def count(map) when is_map(map),
    do: :exnative_bif.enumerable_count(map, &count_map/1, &count_range/1)

  def count(fun) when is_function(fun), do: {:error, Enumerable.Function}

  defp count_map(map), do: {:ok, map_size(map)}

  defp count_range(%Range{first: first, last: last, step: step}),
    do: {:ok, size(first, last, step)}

  def member?(list, value) when is_list(list), do: {:ok, :lists.member(value, list)}

  def member?(map, value) when is_map(map),
    do: :exnative_bif.enumerable_member(map, value, &member_in_map?/2, &member_in_range?/2)

  def member?(fun, _value) when is_function(fun), do: {:error, Enumerable.Function}

  defp member_in_range?(%Range{first: first, last: last, step: step}, value)
       when is_integer(value) do
    {:ok, inside?(value, first, last, step) and rem(value - first, step) == 0}
  end

  defp member_in_range?(%Range{}, _value), do: {:ok, false}

  defp member_in_map?(map, {key, value}) do
    case :maps.find(key, map) do
      {:ok, ^value} -> {:ok, true}
      _ -> {:ok, false}
    end
  end

  defp member_in_map?(_map, _value), do: {:ok, false}

  def slice([]), do: {:ok, 0, fn _offset, _amount, _stride -> [] end}
  def slice(list) when is_list(list), do: {:error, Enumerable.List}

  def slice(map) when is_map(map),
    do: :exnative_bif.enumerable_slice(map, &slice_map/1, &slice_range/1)

  def slice(fun) when is_function(fun), do: {:error, Enumerable.Function}

  defp slice_map(map), do: {:ok, map_size(map), &:maps.to_list/1}

  defp slice_range(%Range{first: first, last: last, step: step}) do
    {:ok, size(first, last, step),
     fn offset, amount, stride when amount > 0 ->
       slice_from(first + offset * step, amount, step * stride, [])
     end}
  end

  def reduce(list, command, reducer) when is_list(list),
    do: reduce_items(list, command, reducer)

  def reduce(map, command, reducer) when is_map(map),
    do: :exnative_bif.enumerable_reduce(map, command, reducer, &reduce_map/3, &reduce_range/3)

  def reduce(fun, command, reducer) when is_function(fun, 2),
    do: fun.(command, reducer)

  defp reduce_map(map, command, reducer), do: reduce_items(:maps.to_list(map), command, reducer)

  defp reduce_range(%Range{first: first, last: last, step: step}, command, reducer),
    do: reduce_from(first, last, step, command, reducer)

  defp reduce_items(_list, {:halt, acc}, _reducer), do: {:halted, acc}

  defp reduce_items(list, {:suspend, acc}, reducer),
    do: {:suspended, acc, fn command -> reduce_items(list, command, reducer) end}

  defp reduce_items([], {:cont, acc}, _reducer), do: {:done, acc}

  defp reduce_items([item | rest], {:cont, acc}, reducer),
    do: reduce_items(rest, reducer.(item, acc), reducer)

  defp reduce_from(_item, _last, _step, {:halt, acc}, _reducer), do: {:halted, acc}

  defp reduce_from(item, last, step, {:suspend, acc}, reducer),
    do: {:suspended, acc, fn command -> reduce_from(item, last, step, command, reducer) end}

  defp reduce_from(item, last, step, {:cont, acc}, reducer) do
    if inside?(item, item, last, step) do
      reduce_from(item + step, last, step, reducer.(item, acc), reducer)
    else
      {:done, acc}
    end
  end

  defp inside?(value, first, last, step) when step > 0, do: first <= value and value <= last
  defp inside?(value, first, last, _step), do: first >= value and value >= last

  defp size(first, last, step) do
    if inside?(first, first, last, step), do: div(last - first, step) + 1, else: 0
  end

  defp slice_from(_value, 0, _step, values), do: Enum.reverse(values)

  defp slice_from(value, amount, step, values),
    do: slice_from(value + step, amount - 1, step, [value | values])
end
