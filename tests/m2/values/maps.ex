defmodule TypedMaps do
  def main do
    numeric(%{1 => :integer, 1.0 => :float, 0.0 => :positive_zero, -0.0 => :negative_zero})
    dynamic(Enum.join(System.argv(), ""))
    IO.puts(Map.get(%{}, :missing, "empty"))
    IO.puts(Map.has_key?(%{}, :missing))
    IO.puts(Map.get(%{marker("duplicate") => 1, marker("duplicate") => 2}, "duplicate"))
    tuple_keys(List.first(System.argv(), "fresh key"))
    fetch_values()
    insert_values(List.first(System.argv(), "fresh key"))
    bitstring_keys(List.first(System.argv(), "fresh key"))
    visit_cell(List.first(System.argv(), "fresh key"))
    scan_small_maps()
  end

  defp scan_small_maps do
    small = %{{:cell, 0, 1} => :west, {:cell, 1, 0} => :east}
    large = small |> Map.put({:cell, 0, 2}, :north) |> Map.put({:cell, 2, 0}, :south)
    IO.puts(Map.get(small, {:cell, 0, 1}))
    IO.puts(Map.get(small, {:cell, 2, 0}, :absent))
    IO.puts(Map.get(large, {:cell, 2, 0}))
    IO.puts(Map.get(large, {:cell, 0, 0}, :absent))
  end

  defp visit_cell(column) do
    key = {:vis, column, 2}
    original = %{key => true, {:vis, column, 1} => true}
    visited = %{observed_map(original) | traced("update key", key) => traced("update value", false)}

    IO.puts(original[key])
    IO.puts(visited[key])
    IO.puts(visited[{:vis, column, 1}])
    IO.puts(visited[{:vis, column, 0}] === nil)
    IO.puts(Access.get(visited, {:vis, column, 1}, traced("access default", :fallback)))
    IO.puts(Map.get(observed_map(visited), {:vis, traced("lookup key", column), 1}, traced("lookup default", false)))
    IO.puts(map_size(visited))

    changed = %{visited | key => "visited"}
    IO.puts(changed[key])
    IO.puts(changed[{:vis, column, 1}])
  end

  def missing do
    key = if System.argv() === [], do: 1.0, else: 1
    table = observed_map(%{1 => :original})
    updated = %{table | traced("update key", key) => traced("update value", :changed)}
    IO.puts(updated[1])
  end

  def empty_update do
    table = observed_map(%{})
    %{table | traced("update key", {:vis, 1, 2}) => traced("update value", false)}
  end

  defp fetch_values do
    table = %{"present" => nil, "ready" => "value"}

    with {:ok, found} <- Map.fetch(observed_map(table), marker("present")),
         true <- found === nil do
      IO.puts("present nil")
    end

    IO.puts(Map.fetch(table, "absent") === :error)
    IO.puts(Map.fetch(%{}, 1) === :error)
    IO.puts(:maps.find(marker("ready"), observed_map(table)) === {:ok, "value"})
  end

  defp observed_map(map) do
    IO.puts("map evaluated")
    map
  end

  defp insert_values(word) do
    original = Map.put(%{}, 1, :original)
    changed = Map.put(observed_map(original), traced("integer key", 1), traced("atom value", :updated))
    IO.puts(Map.get(original, 1) === :original)

    widened = :maps.put(traced("float key", 1.0), traced("binary value", "floating"), observed_map(changed))
    key = {:tag, word}
    keyed = Map.put(widened, key, :tuple)
    case keyed do
      %{^key => :tuple, 1 => :updated, 1.0 => "floating"} -> IO.puts("matched updated map")
      _ -> IO.puts("unexpected")
    end
    IO.puts(map_size(widened))
    IO.puts(map_size(keyed))
  end

  defp traced(label, value) do
    IO.puts(label)
    value
  end

  defp bitstring_keys(word) do
    <<_::1, slice::bitstring-size(10), _::1>> = <<0::1, 217, 1::2, 1::1>>
    width = if word === "fixed", do: 8, else: 10
    <<_::1, selected::bitstring-size(^width), _::bitstring>> = <<0::1, 217, 1::2, 1::1>>

    keys = %{
      <<217>> => "byte",
      <<217, 1::2>> => "bits",
      <<217, 1::2, 0::1>> => "longer",
      {:bits, <<217, 1::2>>} => "tuple"
    }

    IO.puts(Map.fetch(keys, slice) === {:ok, "bits"})
    case keys do
      %{<<217, 1::2>> => "bits", {:bits, ^slice} => "tuple", ^selected => found} -> IO.puts(found)
      _ -> IO.puts("unexpected")
    end
    IO.puts(Map.get(keys, <<217, 1::2, 1::1>>, :missing))
    IO.puts(key_guard(keys, selected))
    IO.puts(key_guard(keys, <<217, 1::2, 1::1>>))
    IO.puts(is_map_key(observed_map(keys), traced("elixir key", selected)))
    IO.puts(:erlang.is_map_key(traced("erlang key", slice), observed_map(keys)))

    updated = Map.put(keys, slice, "replaced")
    IO.puts(map_size(updated) === map_size(keys))
    IO.puts(Map.get(keys, slice))
    IO.puts(Map.get(updated, slice))

    case %{<<0>> => :truncated} do
      %{<<256::8>> => result} -> IO.puts(result)
      _ -> IO.puts("unexpected key width")
    end
  end

  defp key_guard(map, key) when is_map_key(map, key), do: :guard_matched
  defp key_guard(_, _), do: :guard_missed

  defp tuple_keys(word) do
    keys = %{{word, {:kind, 1}} => "nested integer", {word, {:kind, 1.0}} => "nested float"}
    selected = if word === "fixed", do: {word, {:kind, 1.0}}, else: {word, {:kind, 1}}
    IO.puts(Map.get(keys, selected))
    IO.puts(Map.has_key?(keys, {word, {:kind, 2.0}}))
    IO.puts(Map.get(keys, {word, :other}, "no match"))

    case keys do
      %{{^word, {:kind, 1.0}} => "nested float", ^selected => found} -> IO.puts(found)
      _ -> IO.puts("unexpected")
    end

    rebuilt = for {key, value} <- keys, into: %{}, do: {key, value}
    IO.puts(rebuilt === keys)
  end

  defp numeric(map) do
    IO.puts(map_size(map))
    IO.puts(Map.get(map, 1))
    IO.puts(Map.get(map, 1.0))
    IO.puts(Map.get(map, 0.0))
    IO.puts(Map.get(map, -0.0))
    IO.puts(Map.has_key?(map, 0))
    IO.puts(Map.get(map, "wrong key type", :different))
  end

  defp dynamic(key) do
    look_up(%{marker(key) => mark_nil(), "fixed" => "present"}, key)
  end

  defp look_up(map, key) do
    IO.puts(Map.get(map, key, mark_default()))
    IO.puts(Map.get(map, key) === nil)
    IO.puts(Map.get(map, key) == Map.get(map, key))
    IO.puts(Map.has_key?(map, key))
    IO.puts(Map.get(map, "missing", 42))
    IO.puts(Map.has_key?(map, "missing"))
    IO.puts(map_size(map))
  end

  defp marker(key) do
    IO.puts(key)
    key
  end

  defp mark_nil do
    IO.puts("value")
    nil
  end

  defp mark_default do
    IO.puts("default")
    7
  end
end
