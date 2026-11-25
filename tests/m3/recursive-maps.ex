defmodule NativeRecursiveMaps do
  def main do
    [mode, text] = System.argv()
    count = String.to_integer(text)

    case mode do
      "inferred" ->
        previous = entries(count)
        IO.puts(Map.fetch(previous, "base") === {:ok, {:seen, [0]}})
        IO.puts(Map.get(previous, text, {:seen, [0]}) === {:seen, [count]})
        IO.puts(map_size(previous))

      "declared" ->
        {previous, label} = frames(count, "base")
        IO.puts(label)
        IO.puts(Map.get(previous, label, -1))
        IO.puts(Map.get(previous, text, 0))
        IO.puts(map_size(previous))
    end
  end

  defp entries(index) when index > 0 do
    Map.put(entries(index - 1), Integer.to_string(index), {:seen, [index]})
  end

  defp entries(0) do
    {key, values} = {"base", [0]}
    %{key => {:seen, values}}
  end

  @spec frames(integer(), binary()) :: {%{optional(binary()) => integer()}, binary()}
  defp frames(index, label) when index > 0 do
    {previous, label} = frames(index - 1, label)
    {Map.put(previous, Integer.to_string(index), index), label}
  end

  defp frames(0, label), do: {%{label => 0}, label}
end
