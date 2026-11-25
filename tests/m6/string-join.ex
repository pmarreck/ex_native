defmodule NativeJoinedWord do
  defstruct [:word]
end

defimpl String.Chars, for: NativeJoinedWord do
  def to_string(%NativeJoinedWord{word: word}) do
    IO.puts("stringify")
    word
  end
end

defmodule NativeStringJoin do
  def main do
    case System.argv() do
      ["scalar", value] ->
        IO.puts(Enum.join([:ok, nil, "binary", String.to_integer(value), 1.5, ~c"café"], "|"))
      ["effects"] ->
        IO.puts(Enum.map(["a", "b"], fn word ->
          IO.puts("map " <> word)
          %NativeJoinedWord{word: word}
        end) |> Enum.join())
        IO.puts(Enum.join([3, :ready], separator()))
      ["map-join", mode] ->
        IO.puts(Enum.map_join(elements(mode), separator(), mapper()))
      args ->
        list = if args === ["mixed"], do: [:ok, 2], else: args
        IO.puts(Enum.join(list, "|"))
    end
  end

  defp elements(mode) do
    IO.puts("enumerable")
    if mode == "empty", do: [], else: ["a", "b"]
  end

  defp mapper do
    IO.puts("mapper")
    fn word ->
      IO.puts("map " <> word)
      %NativeJoinedWord{word: word}
    end
  end

  defp separator do
    IO.puts("separator")
    "-"
  end
end
