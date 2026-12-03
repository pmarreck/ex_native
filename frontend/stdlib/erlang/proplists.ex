Code.require_file("../../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Proplists do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false

  def property({key, true}) when is_atom(key), do: key
  def property(value), do: value

  def property(key, true) when is_atom(key), do: key
  def property(key, value), do: {key, value}

  def unfold(properties), do: :lists.map(&explicit/1, properties)
  def compact(properties), do: :lists.map(&property/1, properties)

  defp explicit(entry) when is_atom(entry), do: {entry, true}
  defp explicit(entry), do: entry

  defp entry_key(entry) when is_atom(entry), do: {:key, entry}
  defp entry_key(entry) when is_tuple(entry) and tuple_size(entry) > 0,
    do: {:key, :erlang.element(1, entry)}
  defp entry_key(_entry), do: :none

  def lookup(_key, []), do: :none
  def lookup(key, [entry | rest]) do
    case entry_key(entry) do
      {:key, ^key} -> explicit(entry)
      _ -> lookup(key, rest)
    end
  end

  def lookup_all(key, properties) do
    :lists.filtermap(fn entry ->
      case entry_key(entry) do
        {:key, ^key} -> {true, explicit(entry)}
        _ -> false
      end
    end, properties)
  end

  def is_defined(key, properties), do: lookup(key, properties) !== :none

  def get_value(key, properties), do: get_value(key, properties, :undefined)

  def get_value(key, properties, default) do
    case lookup(key, properties) do
      {_, value} -> value
      _ -> default
    end
  end

  def get_bool(key, properties) do
    case lookup(key, properties) do
      {_, true} -> true
      _ -> false
    end
  end

  def get_all_values(key, properties) do
    :lists.filtermap(fn entry ->
      case explicit(entry) do
        {^key, value} -> {true, value}
        _ -> false
      end
    end, properties)
  end

  def append_values(key, properties), do: :lists.flatmap(&list_value/1, get_all_values(key, properties))

  defp list_value(value) when is_list(value), do: value
  defp list_value(value), do: [value]

  def delete(key, properties) do
    :lists.filter(fn entry -> entry_key(entry) !== {:key, key} end, properties)
  end

  def get_keys(properties) do
    keys = :lists.foldl(fn entry, keys ->
      case entry_key(entry) do
        {:key, key} -> :maps.put(key, true, keys)
        :none -> keys
      end
    end, %{}, properties)
    :maps.keys(keys)
  end

  def to_map(properties), do: :lists.foldr(&insert_map_property/2, %{}, properties)
  def to_map(properties, stages), do: to_map(normalize(properties, stages))
  def from_map(map), do: :maps.to_list(map)

  # An earlier property with a key can hide a later value even when the
  # earlier property itself has no single value to put in the map.
  defp insert_map_property(entry, map) when is_atom(entry), do: :maps.put(entry, true, map)
  defp insert_map_property({key, value}, map), do: :maps.put(key, value, map)
  defp insert_map_property(entry, map) do
    case entry_key(entry) do
      {:key, key} -> :maps.remove(key, map)
      :none -> map
    end
  end

  def split(properties, keys) do
    empty_buckets = :lists.foldl(fn key, acc -> :maps.put(key, [], acc) end, %{}, keys)
    {buckets, rest} = collect_groups(properties, empty_buckets, [])
    lists = :lists.map(fn key ->
      {:ok, bucket} = :maps.find(key, buckets)
      :lists.reverse(bucket)
    end, keys)
    {lists, :lists.reverse(rest)}
  end

  defp collect_groups([], buckets, rest), do: {buckets, rest}
  defp collect_groups([entry | remaining], buckets, rest) do
    case entry_key(entry) do
      {:key, key} ->
        case :maps.find(key, buckets) do
          {:ok, values} ->
            collect_groups(remaining, :maps.put(key, [entry | values], buckets), rest)
          :error ->
            collect_groups(remaining, buckets, [entry | rest])
        end
      :none ->
        collect_groups(remaining, buckets, [entry | rest])
    end
  end

  def substitute_aliases(aliases, properties) do
    :lists.map(fn entry -> rename(entry, aliases) end, properties)
  end

  defp rename(entry, aliases) do
    case replacement(entry, aliases) do
      {:key, key} when is_atom(entry) -> property(key, true)
      {:key, key} when is_tuple(entry) -> rename_tuple(entry, key)
      _ -> entry
    end
  end

  defp rename_tuple({_}, key), do: {key}
  defp rename_tuple({_, value}, key), do: property(key, value)
  defp rename_tuple({_, value, extra}, key), do: {key, value, extra}
  defp rename_tuple(entry, key) when tuple_size(entry) > 3, do: :erlang.setelement(1, entry, key)

  def substitute_negations(negations, properties) do
    :lists.map(fn entry -> negate(entry, negations) end, properties)
  end

  defp negate(entry, negations) do
    case replacement(entry, negations) do
      {:key, replacement} ->
        case explicit(entry) do
          {_, true} -> property(replacement, false)
          _ -> property(replacement, true)
        end
      _ -> entry
    end
  end

  defp replacement(entry, pairs) do
    case entry_key(entry) do
      {:key, key} -> replacement_key(key, pairs)
      :none -> :none
    end
  end

  defp replacement_key(_key, []), do: :none
  defp replacement_key(key, [{key, replacement} | _]), do: {:key, replacement}
  defp replacement_key(key, [_ | rest]), do: replacement_key(key, rest)

  def normalize(properties, stages), do: apply_stages(stages, properties)

  defp apply_stages([], properties), do: compact(properties)
  defp apply_stages([{:aliases, aliases} | rest], properties),
    do: apply_stages(rest, substitute_aliases(aliases, properties))
  defp apply_stages([{:negations, negations} | rest], properties),
    do: apply_stages(rest, substitute_negations(negations, properties))
  defp apply_stages([{:expand, expansions} | rest], properties),
    do: apply_stages(rest, expand(expansions, properties))

  def expand(expansions, properties), do: expand_entries(properties, expansions, %{}, [])

  defp expand_entries([], _rules, _seen, reversed), do: :lists.reverse(reversed)
  defp expand_entries([entry | rest], rules, seen, reversed) do
    case entry_key(entry) do
      {:key, key} ->
        case :maps.find(key, seen) do
          {:ok, :expanded} -> expand_entries(rest, rules, seen, reversed)
          {:ok, :kept} -> expand_entries(rest, rules, seen, [entry | reversed])
          :error -> expand_first(key, entry, rest, rules, seen, reversed)
        end
      :none -> expand_entries(rest, rules, seen, unassociated(entry, reversed))
    end
  end

  defp unassociated(entry, reversed) when is_list(entry), do: :lists.reverse(entry, reversed)
  defp unassociated(entry, reversed), do: [entry | reversed]

  defp expand_first(key, entry, rest, rules, seen, reversed) do
    case expansion_for(property(entry), rules) do
      {:expansion, more} ->
        expand_entries(rest, rules, :maps.put(key, :expanded, seen), unassociated(more, reversed))
      :none ->
        expand_entries(rest, rules, :maps.put(key, :kept, seen), [entry | reversed])
    end
  end

  defp expansion_for(_entry, []), do: :none
  defp expansion_for(entry, [{pattern, expansion} | rest]) do
    case property(pattern) do
      ^entry -> {:expansion, expansion}
      _ -> expansion_for(entry, rest)
    end
  end
  defp expansion_for(entry, [_ | rest]), do: expansion_for(entry, rest)
end
