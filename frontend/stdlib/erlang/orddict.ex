defmodule ExNative.Std.Erlang.Orddict do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :argument_error, 1}}

  def new, do: []
  def to_list(dictionary), do: dictionary
  def size(dictionary), do: length(dictionary)
  def is_empty([]), do: true
  def is_empty([_ | _]), do: false

  def from_list(pairs), do: collapse(:lists.keysort(1, pairs), [])

  # Sorting preserves the input order of equal keys. Keep the last pair of
  # each group, including the key's exact representation.
  defp collapse([{key, _}, {next, _} | _] = pairs, acc) when key == next,
    do: collapse(tl(pairs), acc)
  defp collapse([pair | rest], acc), do: collapse(rest, [pair | acc])
  defp collapse([], acc), do: :lists.reverse(acc)

  def fetch(key, [{found, value} | _]) when found == key, do: value
  def fetch(key, [{found, _} | rest]) when found < key, do: fetch(key, rest)

  def find(key, [{found, value} | _]) when found == key, do: {:ok, value}
  def find(key, [{found, _} | rest]) when found < key, do: find(key, rest)
  def find(_key, [{_, _} | _]), do: :error
  def find(_key, []), do: :error

  def is_key(key, dictionary) do
    case find(key, dictionary) do
      {:ok, _} -> true
      :error -> false
    end
  end

  def fetch_keys(dictionary), do: :lists.map(fn {key, _} -> key end, dictionary)

  def take(key, dictionary), do: take_entry(key, dictionary, [])

  defp take_entry(key, [{found, _} = pair | rest], prefix) when found < key,
    do: take_entry(key, rest, [pair | prefix])
  defp take_entry(key, [{found, value} | rest], prefix) when found == key,
    do: {value, :lists.reverse(prefix, rest)}
  defp take_entry(_key, [{_, _} | _], _prefix), do: :error
  defp take_entry(_key, [], _prefix), do: :error

  def erase(key, dictionary) do
    case take(key, dictionary) do
      {_value, remainder} -> remainder
      :error -> dictionary
    end
  end

  def store(key, value, dictionary),
    do: upsert(key, value, fn _old -> value end, dictionary, [])

  def update(key, fun, [{found, value} | rest]) when found == key,
    do: [{key, fun.(value)} | rest]
  def update(key, fun, [{found, _} = pair | rest]) when found < key,
    do: [pair | update(key, fun, rest)]

  def update(key, fun, initial, dictionary),
    do: upsert(key, initial, fun, dictionary, [])

  def append(key, value, dictionary), do: append_list(key, [value], dictionary)

  def append_list(key, values, dictionary),
    do: upsert(key, values, fn previous -> append_values(previous, values, []) end, dictionary, [])

  defp append_values([], suffix, prefix), do: :lists.reverse(prefix, suffix)
  defp append_values([head | rest], suffix, prefix),
    do: append_values(rest, suffix, [head | prefix])
  defp append_values(_non_list, _suffix, _prefix), do: :exnative_bif.argument_error("")

  def update_counter(key, increment, dictionary),
    do: upsert(key, increment, fn previous -> previous + increment end, dictionary, [])

  defp upsert(key, initial, fun, [{found, _} = pair | rest], prefix) when found < key,
    do: upsert(key, initial, fun, rest, [pair | prefix])
  defp upsert(key, _initial, fun, [{found, value} | rest], prefix) when found == key,
    do: :lists.reverse(prefix, [{key, fun.(value)} | rest])
  defp upsert(key, initial, _fun, [{_, _} | _] = suffix, prefix),
    do: :lists.reverse(prefix, [{key, initial} | suffix])
  defp upsert(key, initial, _fun, [], prefix),
    do: :lists.reverse(prefix, [{key, initial}])

  def fold(fun, acc, [{key, value} | rest]), do: fold(fun, fun.(key, value, acc), rest)
  def fold(fun, acc, []) when is_function(fun, 3), do: acc

  def map(fun, dictionary), do: map_entries(fun, dictionary, [])

  defp map_entries(fun, [{key, value} | rest], acc),
    do: map_entries(fun, rest, [{key, fun.(key, value)} | acc])
  defp map_entries(fun, [], acc) when is_function(fun, 2), do: :lists.reverse(acc)

  def filter(fun, dictionary), do: filter_entries(fun, dictionary, [])

  defp filter_entries(fun, [{key, value} = pair | rest], acc) do
    case fun.(key, value) do
      true -> filter_entries(fun, rest, [pair | acc])
      false -> filter_entries(fun, rest, acc)
    end
  end
  defp filter_entries(fun, [], acc) when is_function(fun, 2), do: :lists.reverse(acc)

  def merge(fun, left, right), do: merge_entries(fun, left, right, [])

  defp merge_entries(fun, [{a, _} = pair | rest], [{b, _} | _] = right, acc) when a < b,
    do: merge_entries(fun, rest, right, [pair | acc])
  defp merge_entries(fun, [{a, _} | _] = left, [{b, _} = pair | rest], acc) when b < a,
    do: merge_entries(fun, left, rest, [pair | acc])
  defp merge_entries(fun, [{key, first} | left], [{_, second} | right], acc),
    do: merge_entries(fun, left, right, [{key, fun.(key, first, second)} | acc])
  defp merge_entries(fun, [], right, acc) when is_function(fun, 3),
    do: :lists.reverse(acc, right)
  defp merge_entries(fun, left, [], acc) when is_function(fun, 3),
    do: :lists.reverse(acc, left)
end
