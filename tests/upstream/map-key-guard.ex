defmodule NativeMapKeyGuard do
  def main do
    [mode] = System.argv()
    value = choose(mode)
    IO.puts(in_guard(value))

    try do
      IO.puts(is_map_key(value, :key))
      IO.puts(is_map_key(value, :__struct__))
    rescue
      error in BadMapError ->
        IO.puts(inspect(error))
        IO.puts(Exception.message(error))
    end
  end

  def new_map do
    [value] = System.argv()
    IO.puts(Map.new([{:key, "first"}, {:key, value}]) === %{key: value})
    IO.puts(Map.new(%{key: value}) === %{key: value})
  end

  defp choose("map"), do: %{key: 1}
  defp choose("empty"), do: %{}
  defp choose("struct"), do: 1..3
  defp choose(value), do: value

  defp in_guard(value) when is_map_key(value, :key), do: :present
  defp in_guard(_), do: :absent
end
