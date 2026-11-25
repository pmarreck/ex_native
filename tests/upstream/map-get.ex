defmodule NativeMapGetRecord do
  defstruct [:text, status: :ready]
end

defmodule NativeMapGet do
  def main do
    [mode, key, word] = System.argv()
    term = input(mode, word)
    selected = key(key)
    try do
      IO.puts(inspect(Map.get(term, selected, fallback(word))))
      IO.puts(inspect(Map.get(term, selected)))
    rescue
      error in BadMapError ->
        IO.puts(inspect(error))
        IO.puts(Exception.message(error))
    end
  end

  defp input("map", word), do: %{text: word, status: :ready}
  defp input("struct", word), do: %NativeMapGetRecord{text: word}
  defp input("invalid", word), do: {:invalid, word}

  defp key("text"), do: :text
  defp key("status"), do: :status
  defp key("tag"), do: :__struct__
  defp key("missing"), do: :missing
  defp key("binary"), do: "text"

  defp fallback(word) do
    IO.puts("default evaluated")
    word <> "-default"
  end
end
