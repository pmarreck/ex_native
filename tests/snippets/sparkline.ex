# Sparkline from elixir-snippets at a46cd23.
defmodule Sparkline do

  def draw(str) do
    values = str |> String.split(~r/[, ]+/)
                 |> Enum.map(&(elem(Float.parse(&1), 0)))
    {min, max} = {Enum.min(values), Enum.max(values)}
    values |> Enum.map(&(round((&1 - min) / (max - min) * 7 + 0x2581)))
  end

end

defmodule NativeFloatParse do
  def main do
    case System.argv() do
      ["sparkline" | text] -> Enum.each(text, fn input -> IO.puts(Sparkline.draw(input)) end)
      ["parse" | text] -> Enum.each(text, &show/1)
      ["raw"] -> show(<<49, 0, 255>>)
      ["round" | text] -> Enum.each(text, fn input -> IO.puts(round(elem(Float.parse(input), 0))) end)
      ["max"] ->
        IO.puts(Enum.max([1.0, 1]))
        IO.puts(Enum.max([1, 1.0]))
      ["empty"] -> IO.puts(Enum.max([]))
    end
  end

  defp show(input) do
    case Float.parse(input) do
      {number, rest} ->
        IO.puts(number)
        IO.puts(inspect(rest))
      :error -> IO.puts("error")
    end
  end
end
