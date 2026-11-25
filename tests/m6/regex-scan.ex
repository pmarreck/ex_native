defmodule NativeRegexScan do
  def main do
    case System.argv() do
      ["indices", pattern, subject, offset] ->
        regex = Regex.compile!(pattern, "u")
        rows = Regex.scan(regex, subject, return: :index, offset: String.to_integer(offset))
        IO.puts(length(rows))
        for row <- rows, {start, size} <- row do
          IO.puts(start)
          IO.puts(size)
        end
      [mode, pattern, subject] ->
        regex = Regex.compile!(pattern)
        rows =
          case mode do
            "groups" -> Regex.scan(regex, subject, capture: :all_but_first)
            "all-names" -> Regex.scan(regex, subject, capture: :all_names)
            "selected" -> Regex.scan(regex, subject, capture: [:missing, "word"])
            "none" -> Regex.scan(regex, subject, capture: :none)
            _ -> Regex.scan(regex, subject)
          end
        IO.puts(length(rows))
        for row <- rows do
          IO.puts("row")
          for capture <- row, do: IO.puts(inspect(capture))
        end
    end
  end
end

defmodule NativeMapBuild do
  def main do
    case System.argv() do
      ["list" | words] ->
        map = Map.new(words, callback())
        IO.puts(map_size(map))
        IO.puts(map["x"])
      ["empty"] -> IO.puts(Map.new([], callback()) === %{})
      ["range"] ->
        map = Map.new(1..4, fn number -> {rem(number, 2), number} end)
        IO.puts(map[0])
        IO.puts(map[1])
      ["exact"] ->
        map = Map.new([1, 1.0], fn key -> {key, if(is_integer(key), do: "integer", else: "float")} end)
        IO.puts(map[1])
        IO.puts(map[1.0])
      ["attributes", text] ->
        map =
          ~r/([\w:.-]+)\s*=\s*"([^"]*)"/u
          |> Regex.scan(text, capture: :all_but_first)
          |> Map.new(fn [key, value] -> {key, value} end)
        IO.puts(map_size(map))
        IO.puts(map["id"])
        IO.puts(map["label"])
    end
  end

  defp callback do
    IO.puts("callback")
    fn word ->
      IO.puts(word)
      {"x", word}
    end
  end
end
