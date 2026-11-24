defmodule NativePatternAliases do
  def main do
    input = List.first(System.argv(), "AB")
    case {:ok, input} do
      pair = {:ok, value} = {:ok, ^input} ->
        IO.puts(elem(pair, 1) === value)
    end

    parts([1, 2, 3])
    field(%{name: "Ada", code: 7})

    case input do
      whole = <<first, rest::binary>> ->
        IO.puts(whole === input)
        IO.puts(first)
        IO.puts(rest)
      _ ->
        IO.puts("empty")
    end
  end

  defp parts(values = [head | tail]) do
    IO.puts(length(values))
    IO.puts(List.first(tail) === head)
  end

  defp field(%{name: name} = fields) do
    IO.puts(Map.get(fields, :name) === name)
  end
end
