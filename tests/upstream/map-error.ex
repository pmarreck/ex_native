defmodule NativeMapUpdateError do
  def main do
    [mode] = System.argv()
    input = if mode == "map", do: %{key: "first"}, else: mode

    try do
      result = Map.update(input, :key, "default", fn value -> value <> " updated" end)
      IO.puts(Map.get(result, :key))
    rescue
      error in BadMapError ->
        IO.puts(inspect(error))
        IO.puts(Exception.message(error))
    end
  end
end
