defmodule NativeRandomFixture do
  def main do
    case System.argv() do
      ["unseeded"] ->
        print_shuffle()

      ["extrema"] ->
        IO.puts(max(1, 1.0) === 1)
        IO.puts(min(1.0, 1) === 1.0)
        IO.puts(min(-0.0, 0.0) === -0.0)
        IO.puts(max(:atom, 99) === :atom)
        IO.puts(min("a", "b") === "a")

      arguments ->
        [first, second, third, upper] = Enum.map(arguments, &String.to_integer/1)
        seed = {first, second, third}
        print_seed(:random.seed(seed))
        Enum.each(1..5, fn _ -> IO.puts(:random.uniform(upper)) end)
        print_seed(:random.seed(seed))
        :rand.seed(:exs64, seed)
        print_shuffle()
        print_shuffle()
        :rand.seed(:exsss, seed)
        print_shuffle()
        print_shuffle()
    end
  end

  def returned_state, do: :rand.seed(:exs64, {1, 2, 3})

  defp print_seed(:undefined), do: IO.puts("undefined")
  defp print_seed({first, second, third}), do: IO.puts(Enum.join([first, second, third], ","))

  defp print_shuffle, do: IO.puts(Enum.join(Enum.shuffle([0, 1, 2, 3, 4, 5, 6, 7]), ","))
end
