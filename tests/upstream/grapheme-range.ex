defmodule NativeGraphemeRange do
  def main do
    [index, width] = Enum.map(System.argv(), &String.to_integer/1)
    text = "Ā̀\r\n👩‍🔬z"
    {prefix, suffix} = String.split_at(text, index)
    IO.puts(inspect(prefix))
    IO.puts(inspect(suffix))

    case String.at(text, index) do
      nil -> IO.puts("outside")
      grapheme when is_binary(grapheme) -> IO.puts(inspect(grapheme))
    end

    try do
      IO.puts(inspect(String.slice(text, index, width)))
    rescue
      FunctionClauseError -> IO.puts("invalid width")
    end

    IO.puts(inspect(String.slice(mark("text"), mark("index"), 0)))
  end

  defp mark(label) do
    IO.puts(label)
    :invalid
  end
end

defmodule NativeUtf8Traversal do
  def reverse do
    for text <- texts(), do: IO.puts(inspect(String.reverse(text)))
  end

  def codepoints do
    for text <- texts() do
      pieces = String.codepoints(text)
      IO.puts(Enum.join(Enum.map(pieces, &inspect/1), "|"))

      case String.next_codepoint(text) do
        nil ->
          IO.puts("empty")

        {point, rest} ->
          IO.puts(inspect(point))
          IO.puts(inspect(rest))
      end
    end
  end

  defp texts do
    [
      "",
      "\u0300e",
      "🇨🇦🇺👩‍🔬\r\nxy",
      <<"ab", 0xE1, 0x80, "cd", 0xFF, "ef">>,
      <<0xF4, 0x90, 0x80, 0x80, "é", 0xED, 0xA0, 0x80, "z">>,
      <<0xC0, 0xAF, "a", 0xF0, 0x9F, 0xA7>>
    ]
  end
end
