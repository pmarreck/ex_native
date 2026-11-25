defmodule Sparkline do

  @zombie %{
    draw: %{
      "1 2.5 3 5, 3 1" => ~c"▁▄▅█▅▁",
      "1 2 3, 5 2 1" => ~c"▁▃▅█▃▁"
    }
  }

  # hypothetical inline spec/stub API
  # spec draw(str) do
  #   case str do
  #     "1 2.5 3 5, 3 1" -> ~c"▁▄▅█▅▁"
  #     "1 2 3, 5 2 1"   -> ~c"▁▃▅█▃▁"
  #   end
  # end

  def draw(str) do
    values = str |> String.split(~r/[, ]+/)
                 |> Enum.map(&(elem(Float.parse(&1), 0)))
    {min, max} = {Enum.min(values), Enum.max(values)}
    values |> Enum.map(&(round((&1 - min) / (max - min) * 7 + 0x2581)))
  end

  # should be the last function
  def zombie do
    @zombie
  end
end

defmodule NativeSparklineIdea do
  def main do
    Sparkline.zombie()[:draw]
    |> Enum.each(fn {text, expected} -> IO.puts(Sparkline.draw(text) == expected) end)

    System.argv()
    |> Enum.each(fn text -> IO.puts(Sparkline.draw(text)) end)
  end
end

defmodule NativeMapFieldProof do
  def main do
    IO.puts(Map.get(definitions(), :draw, fallback()) === [1, 2])
    IO.puts(Access.get(definitions(), :mode) === :known)
    IO.puts(Access.get(definitions(), :unknown, fallback()) === "fallback")
    IO.puts(Map.get(dynamic_key(:draw), :draw, fallback()) === "runtime key")
  end

  defp definitions, do: %{draw: [1, 2], mode: :known}
  defp dynamic_key(key), do: %{:draw => [1, 2], key => "runtime key"}

  defp fallback do
    IO.puts("evaluated fallback")
    "fallback"
  end
end
