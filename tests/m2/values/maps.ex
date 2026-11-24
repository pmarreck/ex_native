defmodule TypedMaps do
  def main do
    numeric(%{1 => :integer, 1.0 => :float, 0.0 => :positive_zero, -0.0 => :negative_zero})
    dynamic(Enum.join(System.argv(), ""))
    IO.puts(Map.get(%{}, :missing, "empty"))
    IO.puts(Map.has_key?(%{}, :missing))
    IO.puts(Map.get(%{marker("duplicate") => 1, marker("duplicate") => 2}, "duplicate"))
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
