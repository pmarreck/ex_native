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
