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
