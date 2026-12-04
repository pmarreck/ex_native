defmodule ExNative.Std.Erlang.Maps do
  @moduledoc false

  def iterator(map) when is_map(map), do: iterator(map, :undefined)
  def iterator(other), do: :erlang.error({:badmap, other}, [other])

  def iterator(map, :undefined) when is_map(map), do: [:maps.keys(map) | map]

  def iterator(map, :ordered) when is_map(map) do
    [:lists.sort(&ascending/2, :maps.keys(map)) | map]
  end

  def iterator(map, :reversed) when is_map(map) do
    [:lists.sort(&descending/2, :maps.keys(map)) | map]
  end

  def iterator(map, sorter) when :erlang.andalso(is_map(map), is_function(sorter, 2)) do
    [:lists.sort(sorter, :maps.keys(map)) | map]
  end

  def iterator(_map, _order), do: :erlang.error(:badarg)

  def next([[key | remaining] | map]) when is_map(map) do
    case :maps.find(key, map) do
      {:ok, value} -> {key, value, [remaining | map]}
      :error -> :erlang.error(:badarg)
    end
  end

  def next([[] | map]) when is_map(map), do: :none
  def next({_, _, _} = entry), do: entry
  def next(:none), do: :none
  def next(_other), do: :erlang.error(:badarg)

  def list_from_input(map) when is_map(map), do: :maps.to_list(map)

  def list_from_input(iterator) do
    reversed = fold_entries(fn key, value, acc -> [{key, value} | acc] end, [], iterator, iterator)
    :lists.reverse(reversed)
  end

  def get_default(key, map, default) when is_map(map), do: Map.get(map, key, default)
  def get_default(key, other, default), do: :erlang.error({:badmap, other}, [key, other, default])

  def map(function, input) when is_function(function, 2) do
    fold(fn key, value, acc -> :maps.put(key, function.(key, value), acc) end, %{}, input)
  end

  def map(_function, _input), do: :erlang.error(:badarg)

  def filter(predicate, input) when is_function(predicate, 2) do
    fold(fn key, value, acc ->
      case predicate.(key, value) do
        true -> :maps.put(key, value, acc)
        false -> acc
      end
    end, %{}, input)
  end

  def filter(_predicate, _input), do: :erlang.error(:badarg)

  def filtermap(function, input) when is_function(function, 2) do
    fold(fn key, value, acc ->
      case function.(key, value) do
        true -> :maps.put(key, value, acc)
        {true, replacement} -> :maps.put(key, replacement, acc)
        false -> acc
      end
    end, %{}, input)
  end

  def filtermap(_function, _input), do: :erlang.error(:badarg)

  def fold(function, initial, map) when :erlang.andalso(is_function(function, 3), is_map(map)) do
    Enum.reduce(map, initial, fn {key, value}, acc -> function.(key, value, acc) end)
  end

  def fold(function, initial, iterator) when is_function(function, 3) do
    fold_entries(function, initial, iterator, iterator)
  end

  def fold(_function, _initial, _input), do: :erlang.error(:badarg)

  def foreach(function, map) when :erlang.andalso(is_function(function, 2), is_map(map)) do
    Enum.each(map, fn {key, value} -> function.(key, value) end)
  end

  def foreach(function, iterator) when is_function(function, 2) do
    visit = fn key, value, :ok ->
      function.(key, value)
      :ok
    end
    fold_entries(visit, :ok, iterator, iterator)
  end

  def foreach(_function, _input), do: :erlang.error(:badarg)

  defp fold_entries(function, acc, iterator, original) do
    case checked_next(iterator) do
      {:ok, {key, value, remaining}} -> fold_entries(function, function.(key, value, acc), remaining, original)
      {:ok, :none} -> acc
      :invalid -> :erlang.error({:badmap, original}, [original])
    end
  end

  defp checked_next(iterator) do
    {:ok, next(iterator)}
  catch
    :error, :badarg -> :invalid
  end

  defp ascending(left, right), do: :erts_internal.cmp_term(left, right) <= 0
  defp descending(left, right), do: :erts_internal.cmp_term(left, right) >= 0
end
